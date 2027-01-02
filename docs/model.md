# Design model structure and file formats

This document describes what structures hold the design-data model and how it is laid out in files.

## 1. Summary

- **The model is split into four layers.** File layer → Design (as written) → Resolved (resolved, in SI, with provenance) → Derived (computed results).
  Edits are made against Design, and analyses read Resolved. Derived is not saved to files as a rule (§9).
- **Analyses do not know the model.** The analysis library defines an input type for each analysis, and fune-projection projects Resolved onto that type and passes it in
  ([architecture.md](architecture.md) §6.3). Missing inputs are reported by name, such as "this analysis needs RW_X.max_momentum".
- **The product tree is expressed with directories.** The top level is usually a directory named by a subsystem ID (such as `aocs`), and assemblies can be nested below it. Parts directly under `parts/` and other top-level folders (such as `mechanism/`) are also allowed (see §6.2 on the two sets).
  A physical assembly that has its own mass or mounting target is expressed as "a part file plus a directory of the same name" (§6).
- **Placement principle** (§7):
  Information that is complete within a single part goes in the part file. Things that span several parts and have their own names or attributes (modes, nets, harnesses) get their own directories.
  Membership is expressed by the child pointing to the parent (a part's port points to a net).
- **What the system lead decides (allocations and margin policy) is gathered in `budget/`** (§8). It is not placed in subsystem directories.
- **The file format is TOML, and output is kept within TOML 1.0** (§10). Tabular data is CSV, and machine-oriented exchange uses JSON.
- **Formats are confined to the codec layer.** The model does not know TOML; only the store (its `codec`, `read`, `write` and `format` modules) does. Changing the format in the future does not ripple into the model or the analyses.

### 1.1 Conditions and analysis categories

Conditions are placed in `conditions/orbit.toml`, `conditions/launch.toml` and `conditions/ground/<ID>.toml`.
The settings category is `SettingScope::Conditions` (spelled `conditions`; the display name is "前提条件" / "Conditions").
The keys are `conditions.orbit.altitude`, `conditions.launch.<field>` and `conditions.ground.<ID>.<field>`.
`conditions/launch.toml` also selects the launch vehicle, dispenser and launch configuration (`launcher`, `dispenser`, `configuration`; §5.6).
`mission/` is a reserved directory for the mission and its success criteria (#9), and is currently skipped. Phases are in `phases/` (§7.10); a phase can override the orbit and select a configuration for the cases that name it.

A ground station file (`label`, `latitude`, `longitude`, `altitude`, `min_elevation`, and per-band `[link.<band>]`) is edited as follows (all of it goes through Ops, so no file needs to be written by hand):

- `fune ground add <ID> [--label …] [--latitude "35.7 deg"] [--longitude "139.7 deg"] [--altitude "40 m"] [--min-elevation "10 deg"]` (Op `create_ground_station`; the GUI sends the typed text to `POST /ops/from_command` as `{ "command": "ground_add", … }`)
  creates `conditions/ground/<ID>.toml` in canonical form. Renaming a station rewrites the `verify.check` of requirements that name it (for example `margin:<link>@<ID>`, `link_closes:<ID>`); removing it is refused while a requirement's `verify.check` names it (update or remove those requirements first). The ID follows the ID rules and must not collide with an existing station (a difference only in letter case collides); the units are checked by `fune check`.
- A value of an existing station is changed with `fune set conditions.ground.<ID>.<field> …` (`SetSetting`; it does not create a station: an unknown `<ID>` is refused, so add it with `fune ground add` first), including a band: `fune set conditions.ground.<ID>.link.<band>.antenna_gain "14 dBi"`. `fune unset conditions.ground.<ID>.link.<band>` removes a band.
- `fune ground rename <ID> <NEW>` (Op `rename_ground_station`) moves the file and rewrites the station list `stations` of `analysis/comm.toml`.
- `fune ground rm <ID>` (Op `remove_ground_station`) removes the file. It is **refused while `analysis.comm.stations` lists the station** (an empty `stations` means every station is used, so nothing refers to a particular one);
  take the station out of that list first. This is the same style as removing a referenced catalog item or shared catalog.
  The API returns the stations as `DesignView.stations` (`id`, `label`, `file`, `group`, `in_use`).
Orbits and other items in the old layout are not read, and a missing orbit is reported as an existing missing input. There is no migration and no compatibility with old keys.

The analysis category is `sat_analysis::spec::AnalysisArea`. It has `System(System)` and `Condition(ConditionTopic)`,
and the first topic is `Orbit` (spelled `orbit`; display name "軌道" / "Orbit"). The analyses of the subsystems stay in the subsystem category,
and the IDs of all analyses are `<category key>.<analysis name>` (`fune analyze ls` lists them with their area). Topic keys and subsystem keys do not overlap. Parts, budgets, colors and `parts/<subsystem>/` are still handled by subsystem.
The API's `AnalysisInfo.area` is `{ "kind": "system", "value": "power" }` or
`{ "kind": "condition", "value": "orbit" }`. KPIs are arranged by subsystem or by topic according to the analysis category.

The settings of a topic's analyses are placed in a table within that condition's file (for example, `[eclipse_season]` in `conditions/orbit.toml`;
the setting key is `conditions.orbit.eclipse_season.<field>`). `analysis/orbit.toml` is not created.
A topic's settings location is looked up with `ConditionTopic::setting_path()`. Typed settings do not accept unknown tables or keys.

`central` in `conditions/orbit.toml` is the central body of the orbit (`earth`, `moon`, `sun`, `mercury`, `venus`, `mars`, `jupiter`, `saturn`,
`uranus`, `neptune`; Earth if omitted; the display name is `central_body` in labels.toml). Altitude is counted from this body's equatorial radius, and μ, radius, J2 and the ephemeris are held by
`sat_astro::ephem::CentralBody` (projection's `context::central_body` maps them). Sun-synchronous (`sun_synchronous`) applies to Earth only;
writing it for any other body is a `check` error (`setting.central`).

For an Earth orbit written as elements, `ltdn` sets the local time of the descending node in `HH:MM` when `raan` is omitted.
For an element orbit about any other body, `fune check` warns with `setting.not_applied` and analyses use the written `raan`, defaulting to 0°.
This also applies to a phase's `[orbit]`.

`source` is where the orbit comes from (`elements`, `transfer`, `state`, `libration` or `table`; `elements` if omitted and then **never written to the file**, so existing files are unchanged; the display name is `orbit_source` in labels.toml).
It is valid in `conditions/orbit.toml` and in a phase's `[orbit]` (§7.10), and it is edited with the existing ops only (`fune set conditions.orbit.source transfer`, `fune phase set-field <ID> orbit.source transfer`; there is no orbit field on the phase itself).
Analyses read an orbit through `fune_projection::Context::trajectory` (state at a time, central body, epoch and the length of one cycle); only analyses that really need Kepler elements read `Context::orbit`.

```toml
# phases/CRUISE.toml (or conditions/orbit.toml)
[orbit]
source   = "transfer"
maneuver = "MARS_TRANSFER"    # a maneuver with a dated [transfer] (§7.7)
```

- `source = "transfer"` takes the cruise leg of a dated transfer. The orbit is the Lambert arc (`sat_astro::transfer::lambert_arc`, the same solution `propulsion.maneuvers` uses for its burns) written as osculating Kepler elements
  about the common parent of the two bodies (the Sun for planet ⇄ planet) and propagated as two bodies (`sat_astro::transfer::cruise_orbit`; it passes through the departure body's position on the departure date and the arrival body's on the arrival date).
  **The leg runs from the departure body's sphere of influence to the arrival body's; the hyperbolic legs inside the spheres are not analysed** (patched conics: the heliocentric arc holds only outside them, and phases cannot hold a hyperbola).
  `sat_astro::transfer::cruise_leg` finds the time the arc first leaves the departure body's sphere of influence (`CentralBody::soi_radius_m`, distance to the body from the ephemeris, bisection to 1 ms) and the last time before arrival that it is outside the arrival body's;
  the trajectory's epoch is the first time (the same ellipse, advanced through its state), its span (`Cycle::OneOff`) is the interval between them, so the Earth range starts at about the Earth's sphere of influence (not at its centre).
  The dates are read by the one reader of `[transfer]` (`fune_projection::maneuver_dates`); the departure body is the central body before the maneuver (`maneuver_dates::central_before`).
  A hyperbolic arc (a short flight time), a body without a sphere of influence, or an arc that does not leave the departure sphere / stay outside the arrival one is a missing input with the reason.
  **With flybys** (`[[transfer.flybys]]`, §7.7) the cruise is a **chain of arcs** (`Trajectory::Arcs`, `sat_astro::transfer::cruise_trajectory`): one Kepler arc per Lambert leg, broken at the flyby dates.
  Each arc is valid on its own interval; consecutive arcs meet at the flyby date, where **position is continuous** (both arcs pass through the flyby body's position that day) and **velocity jumps** (by the change of the heliocentric velocity of the flyby; it is the difference of the two legs' Lambert velocities, and equals the difference of the excess velocities in and out).
  Only the first arc's start (the departure sphere of influence) and the last arc's end (the arrival sphere of influence) are clipped as above; the flyby side of each arc is the whole leg.
  **The flyby is instantaneous: the time inside the flyby body's sphere of influence and the hyperbolic arc are not modelled** (the heliocentric arcs are extended to the flyby body's centre, with no analysed gap), and this is said in the span note of the analyses that read the chain.
  A chain is built only if its arcs meet (`ArcChain::new`: central bodies equal, the start of each arc within 1 ms of the end of the previous one, positions within **1 m** at each break; Lambert legs agree to well under a millimetre, so a larger miss means the arcs do not actually meet and is refused).
  A transfer with one leg is **the one-arc case**: `Trajectory::chain` returns the single arc unchanged (the same `Spanned` orbit, numbers and JSON as before).
  How the entry points behave across a break (breakpoints at the flyby dates, `Trajectory::breakpoints_s`):
  - `state_at` / `states_at`: each time is evaluated on the arc that contains it; a time exactly at a break uses the **outgoing** arc (the velocity after the flyby); times before the first arc or after the last extend the first / last arc, as for a single arc.
  - `track` (the table behind interpolation, used by the thermal solver, the timeline evaluator and extremum refinement): one table per arc, so interpolation never straddles a break and the velocity jump is kept.
  - `cycle()` is `OneOff` over the whole flight and `central()` is the common parent; `elements()` is `None` for more than one arc (Kepler-only analyses answer "Not applicable" as for `state`), and `altitude_m()` is `None`.
  - A case `epoch` inside any arc starts there: the remaining part of that arc followed by the later arcs (a break exactly at the epoch starts the outgoing arc); an epoch outside the whole flight is a missing input, as for one arc.
  - Extremum refinement (`orbit.geometry`, the Earth range and solar conjunction of `comm.link_budget`, and the Sun-distance extremes behind `fune case from-sun-distance`) splits its search window at a break and takes the break itself as a candidate (`extremes_by_split`), so an extreme at the flyby (where distances are continuous but their slope is not) is found exactly and a window never mixes two arcs.
  - The time-series analyses sample the whole flight on the usual one-off grid; the sampled position is continuous across the flyby, and tables and eclipse searches work arc by arc (there is no eclipse about the Sun).
  JSON: a single arc is written exactly as before (`OrbitSpec` fields plus `span_s`); two or more arcs are written `{ "source": "arcs", "arcs": [ <orbit with span_s>, … ] }` (`ArcsRepr`, only Kepler arcs).
- `source = "state"` takes the orbit from a state vector that is propagated numerically (`sat_astro::orbit::StateSpec`; the existing N-body propagation `propagate_states`, nothing new):

  ```toml
  # phases/CRUISE.toml (or conditions/orbit.toml): a heliocentric circular orbit at 1 au
  [orbit]
  source   = "state"
  epoch    = "2030-01-01T00:00:00Z"
  central  = "sun"
  position = { x = 149597870.7, y = 0.0, z = 0.0, unit = "km" }
  velocity = { x = 0.0, y = 29.78, z = 0.0, unit = "km/s" }
  span     = { value = 365.0, unit = "d" }
  ```

  `epoch`, `central` (the origin body, Earth if omitted), `position`, `velocity` (`{ x, y, z, unit }`) and `span` (a duration from the epoch: the range the analyses evaluate) are all needed; a missing one is a missing input on its own key (`conditions.orbit.position`, `phases.<ID>.orbit.span`, ...), with `fune set` as the fix (the example shown for a vector is `1 0 0 km`).
  **The frame is one fixed inertial frame**: the same ECI as every orbit state in the model, the J2000 mean-equator frame (not the ecliptic), with the origin at the centre of `central`. There is no `frame` key (writing `frame` inside `position` or `velocity` is the error `orbit.state_frame`); a vocabulary of frames is added only when a second one is needed.
  The orbit is **one-off** (`Cycle::OneOff { span }`): analyses sample the span, "per orbit" quantities are over the span, and it has no Kepler elements or altitude.
  Forces are not written; they are a conventional default decided in one place from the origin body (`ForceConfig::deep_space_defaults`): about the **Sun**, the Sun's point mass plus the planets Mercury to Neptune as point-mass third bodies and the Earth as a third body with the Earth's GM only (no Moon);
  about the **Earth**, the Earth's gravity with J2 plus the Sun and the Moon as point masses; about the **Moon or another planet**, that body's gravity with J2 plus the Sun, and the Earth as a third body (the automatic one) unless that body is the Earth. No drag, solar radiation pressure, EGM96 harmonics, tides or relativity.
  The integrator is the adaptive DOP853 of the numerical propagator (relative tolerance 1e-11) with a step limit of one day about the Sun and 600 s about any other body. One propagation with dense output serves all requested times; where a table is needed for repeated evaluations
  (thermal and power integrals, the refinement of extremes) it is built once at a step of a hundredth of the circular period at the osculating periapsis and interpolated by cubic Hermite (relative error about 4e-8 for a circular orbit at that step).
  A table requiring more than one million samples is rejected before allocation. This can occur when the initial state has very little angular momentum.
  The ephemeris of the bodies is DE440 inside its range and the analytic one outside (as for `transfer`; `orbit.geometry` reports which was used).
- `source = "libration"` takes a libration point of two bodies, or a halo orbit around it, as the orbit (`sat_astro::orbit::SynodicSpec`, `Trajectory::Synodic`):

  ```toml
  # conditions/orbit.toml (or a phase's [orbit]): a halo orbit about the Sun-Earth L2
  [orbit]
  source      = "libration"
  epoch       = "2030-01-01T00:00:00Z"
  primary     = "sun"
  secondary   = "earth"
  point       = "l2"                                   # l1 .. l5; display name `libration_point`
  amplitude_z = { value = 120000.0, unit = "km" }      # omit for the point itself
  branch      = "north"                                # north (default) or south; display name `halo_branch`
  ```

  **This is a circular-restricted-three-body (CR3BP) orbit carried on the ephemeris, not a force-model propagation.** A halo orbit is a periodic orbit of the CR3BP (`sat_astro::orbit::cr3bp`: the third-order Richardson approximation as the first guess, then a differential correction with the state transition matrix) tabulated for one period.
  Each time, the two bodies' actual state about the primary (`CentralBody::state_about_parent`: DE440 inside its range, the analytic ephemeris outside) fixes the instantaneous distance (the length unit), the instantaneous angular rate and the rotating axes (the pulsating frame, `Cr3bp::rotating_to_inertial`), and the rotating-frame state is mapped to the inertial one.
  So the orbit follows the Earth's eccentricity (the distance scales with the instantaneous separation) and orbit plane, but third-body perturbations, solar radiation pressure and the eccentricity's effect on the dynamics are not in it. **Station keeping is not estimated**: write it as a ΔV allowance in a maneuver.
  - `primary` must be what `secondary` orbits in the ephemeris (a planet about the Sun, or the Moon about the Earth; `CentralBodyKind::parent`, the check `orbit.libration_pair`). The mass ratio uses GM of the primary and of the secondary; for an Earth secondary the Moon's GM is added (the usual Sun–Earth value, and the ephemeris Earth is close to the Earth–Moon barycentre).
  - `amplitude_z` is the maximum |z| of the CR3BP halo (the larger of its two xz-plane crossings; the usual `Az`), divided by the secondary's mean distance `a` to become normalised; at another instantaneous distance the real extent scales with it. A halo needs `l1` or `l2` (`orbit.libration_halo_point`; the approximation exists only there), a positive amplitude (`setting.range`), and the corrector must converge (otherwise a missing input names the reason).
    The corrected period must be within 25% of the Richardson estimate.
    `branch` without `amplitude_z` has no effect (the warning `orbit.libration_branch`). North is the side with z > 0 at the epoch, along the secondary's orbit normal; south is its mirror image.
  - The epoch is the start of the table: the halo is at its xz-plane crossing there only for the original orbit epoch; with a changed case `epoch` it generally does not cross there. The table's phase is the angle the secondary has swept about the primary, measured in the secondary's orbital plane at the original orbit epoch. Changing the case `epoch` retains that reference plane and evaluates the same trajectory at a new time. Rebased analysis JSON carries the optional `phase_reference_epoch`.
  - **Origin, repetition, shadow**: the origin body (`central()`, used for the sub-point, shadow and occultation) is the secondary; `central` is not written for this source. The cycle is `Periodic` with the halo's corrected period (about 180 days for a 120 000 km Sun–Earth L2 halo, 177.9 days at L1) or, for a point, the sidereal period of the two bodies (the Sun geometry repeats with it).
    A body other than the secondary can also cast the shadow (`Trajectory::extra_shadow_caster`: the primary unless it is the Sun, so the Earth shadows the Earth–Moon L1/L2; the sunlit fraction is the smaller of the two bodies' factors, and an orbit without one is unchanged). At Sun–Earth L2 the Earth's penumbra and umbra are the secondary's shadow as usual.
  - **Compatibility of the analysis JSON** (the `Trajectory` representation of analysis inputs and outputs, not a design file: `conditions/orbit.toml` has no `span_s` key, and adding one there is refused as an unknown key by every version): an older version reads a `source = "libration"` JSON but ignores its `span_s`, so a run there takes the phase or one-period span instead, and a result saved there drops the span.
  - Kepler-only analyses answer "Not applicable" as for `transfer` and `state`; the time-series analyses and `orbit.geometry` run. At the Sun–Earth L2 the Sun–probe–Earth angle is 0° and the Sun–Earth–probe angle 180° (Sun and Earth are on the same side of the probe), at L1 the reverse.
    Every analysis result carries an `orbit_model` note (the check key; verdict ok) saying that the orbit is a CR3BP orbit carried on the ephemeris and that station keeping is not estimated.
- `source = "table"` takes the orbit from a table of states in `tables/` (§7.13; `sat_astro::orbit::TableSpec`, `Trajectory::Table`): a trajectory designed elsewhere, or an external ephemeris.

  ```toml
  [orbit]
  source = "table"
  table  = "CRUISE"          # tables/CRUISE.toml and tables/CRUISE.csv
  ```

  - The epoch, the origin body and the span come from the table, so `epoch`, `central` and `span` are not written here. Nothing is propagated: between the rows the state is interpolated (§7.13).
  - The orbit is **one-off** and covers only the time range of the rows. **A time outside the rows is an error, never an extension**: a case whose `epoch` is outside them does not run. A phase's `duration` does not lengthen the orbit either (as for `state`); the analyses then look at the table's span.
  - Kepler-only analyses answer "Not applicable" as for `transfer` and `state`; the time-series analyses and `orbit.geometry` run.
  - A missing `table`, or one that cannot be used, is a missing input at `conditions.orbit.table` with the reason; the choices are the tables of the design.
  - The table's `central` is also the departure body of the maneuvers that no earlier maneuver has moved to another body. While the design orbit's table is not chosen or cannot be read, that body is unknown: a `transfer` orbit that departs from it reports the same missing input, and `fune check` does not check the pair of bodies.
- The settings tables (the orbit page and a phase's override dialog) list, for a source, the keys it uses even when they are not written (`OrbitSource::offered_keys`): `state` lists `epoch`, `central`, `position`, `velocity` and `span` and none of the Kepler elements; `libration` lists `epoch`, `primary`, `secondary`, `point`, `amplitude_z` and `branch`; `table` lists `table`. A cell typed there is sent as text and read by the service (`orbit_field_type` / `/ops/from_text`; a vector is `1 0 0 km`); an unreadable value is shown under the cell.
- Keys beside a source that it does not use get the warning `setting.not_applied`: for `transfer`, the Kepler elements, `epoch`, `central`, `propagator`, `[eclipse_season]`, `[decay]` and the state keys; for `state`, the Kepler-element keys (everything of `elements` except `epoch` and `central`), `propagator`, `[eclipse_season]`, `[decay]` and `maneuver`; for `libration`, the Kepler-element keys, `central`, the state keys and `maneuver` (the libration keys beside any other source too); for `table`, every other orbit key (and `table` beside any other source);
  for `elements`, `maneuver` and the state keys (`position`, `velocity`, `span`). `span` must be positive and the components finite (`setting.range`), and the units must have the dimensions Length, Velocity and Time.
  `table` must name an existing table whenever it is written (`ref.table`).
  `maneuver` must name an existing maneuver whenever it is written (`ref.maneuver`) and, for `transfer`, that maneuver must have a `[transfer]` (`orbit.maneuver_transfer`). A missing `maneuver` is not a check error but a missing input (`conditions.orbit.maneuver`),
  which offers the maneuvers with a dated transfer (`Fix::PickRef`).
- `maneuver` is a reference to a maneuver (`RefSite::OrbitManeuver` for the design orbit, `RefSite::PhaseOrbitManeuver` for a phase orbit): renaming the maneuver rewrites both, and removing a maneuver they name is rejected by the check (`ref.maneuver`).
- **Analyses that need Kepler elements** (`orbit.eclipse_season`, `orbit.decay`, `power.sizing`'s season, the element-editing maneuvers and `propulsion.orbit_history`'s starting orbit) are **not applicable** to an orbit whose source is not `elements`:
  projection answers with a missing input on `<orbit>.source` (for a phase orbit `phases.<ID>.orbit.source`) whose reason starts with "Not applicable", with no fix candidate. A case's `beta` and `sun_distance`, and a thermal condition's `beta`, are overrides of Kepler elements
  and become missing inputs on their own keys for such an orbit. The analyses' own rejections of an orbit about the Sun (`orbit.eclipse_season`) or off Earth (`orbit.decay`) stay in the analyses.
- **One-off orbits.** A trajectory with a span has `Cycle::OneOff`: the time-series analyses sample the span itself (the `orbits` count is ignored; step `max(30 s, span / 200)`; a thermal `time_step` is not made finer than that step),
  "per orbit" quantities (orbit averages, energy per orbit, per-orbit unloading) are computed over the whole span, the Earth distance of `comm.link_budget` is evaluated over the span, and the output's `span_fallback` is `one_off_span`
  (shown as an `ok` check "Analysis span"; it is never present for a periodic orbit). The number of orbits is still used for Kepler-element orbits, including the one-orbit default about the Sun.

`propagator` is the orbit propagation (`kepler`, `j2`, `numerical`; `j2` if omitted). Projection maps `kepler` and `j2` directly onto `sat_astro::orbit::Propagator`.
`numerical` applies to the **time-series analyses** of an orbit written as elements: they sample a trajectory integrated numerically from the elements, read as $J_2$ mean elements and converted to the osculating state at the epoch,
with the forces of an element orbit: J2 gravity, the Sun and the Moon as third bodies, and atmospheric drag and solar radiation pressure from the spacecraft values of the design (the mass and drag area of `orbit.decay`, `analysis.aocs.drag_coefficient` or 2.2, `analysis.aocs.srp_coefficient` or 1.3, and `analysis.aocs.srp_area` or the drag area). A force whose values are missing is left out alone, which the `orbit_propagation` check and an information of `fune check` (`propagation.force_left_out`) state. Quantities read from the elements (beta, period, altitude, season),
`orbit.eclipse_season`, `orbit.decay`, `orbit.sun_distance`, `orbit.geometry` and the propulsion analyses stay analytic (J2 secular terms). Each result says which propagation it used in its `orbit_propagation` check (names the propagator, the forces used and the forces left out; the analytic analyses say so in one sentence).
An orbit that the conversion rejects (near the equatorial plane, near the critical inclination, eccentricity of 0.5 or more) falls back to `j2` with a `check` warning (`setting.not_applied`) that gives the reason; no analysis fails because of it.
Writing `numerical` for an orbit that is applied produces no diagnostic, except the information `propagation.force_left_out` when a force is left out for a missing value. A case `epoch` moves the mean elements with the J2 secular terms only, so the altitude lost to drag before it is not carried. The default stays `j2`, and a design that does not write `numerical` gives the same numbers as before. See [orbit conventions](analyses/orbit.md#common-ground).

The **mission duration is held by a requirement** (§7.9), not by `conditions/orbit.toml`: the requirement `input = "mission_duration"` ("the mission shall last at least 1 year") gives
its `at_least` value to the analyses that need the span (`Design::mission_duration`). The old key `conditions.orbit.duration` is no longer read (see "Moved settings" in §7.9).
Without such a requirement the season analysis reports a missing input (`requirement[input/mission_duration]`).
The optional `step` of `[eclipse_season]` is a time quantity (key `conditions.orbit.eclipse_season.step`).
Reading and writing go through the existing path for condition files, and dimension checking and projection use the common table in `setting_dims`.
An unset step is also shown in the settings table.

```toml
# conditions/orbit.toml (the same file as the other orbital elements)
[eclipse_season]
step = { value = 1, unit = "day" }
```

`orbit.eclipse_season` is `AnalysisArea::Condition(ConditionTopic::Orbit)`.
Its inputs are `OrbitSpec`, `duration` and an optional `step`. The default step of 1 day is held by sat-analysis, and projection does not fill it in.
For each sample including the start and end of the period, it finds β with the existing `beta_angle_rad`, taking the J2 RAAN precession and the Sun direction into account.
Within one orbit of each sample the Sun position is fixed, and the existing orbit propagation and conical shadow are sampled at 5-second intervals.
The durations of umbra (light fraction 0) and of penumbra not including umbra (greater than 0 and less than 1) are aggregated with the existing trapezoidal rule for time fractions.
The time accuracy of the boundaries is about the sample interval at each boundary. Short eclipses and penumbrae can hide between samples.
The shadow is cast by a sphere of the central body (radius `CentralBody::radius_m`; `shadow::central_shadow_factor`), and the Sun position is as seen from the central body.
The per-date table counts the central body's shadow only. The shadow of another body (the Earth for a Moon orbit, the Moon for an Earth orbit; `Trajectory::extra_shadow_caster`) is counted for every orbit source in the time series (the sunlit fraction is the smaller of the two bodies' factors, always, with no setting; an orbit about a planet other than the Earth and a Sun–Earth `libration` orbit have no other shadowing body) and is searched separately by the season analysis (`parent_shadow`, below). An orbit with the Sun as central body has no β or eclipse, so it is an input error
(a heliocentric cruise is analysed through the Sun-distance cases below, not through the eclipse season).

The output `points` is a list of date (UTC), β [rad], umbra [s] and penumbra [s], and `series` is the same values as series for graphs.
`longest` and `max_eclipse_duration` are the sample and duration with the largest sum of umbra and penumbra, and
`beta_min` / `beta_max` are the extrema of signed β and their samples. For equal extrema, the first date is chosen.
Extrema are chosen among the samples; the true extremum between dates is not searched for.
`eclipse_free_samples` is the number of samples with no eclipse (including a fractional end point), and
`eclipse_free_duration` is an estimate of the eclipse-free period obtained by trapezoidal integration of the no-eclipse flag over the season grid.
For an orbit about the Moon or the Earth it also outputs `parent_shadow`: the eclipses by the other of the two (the Earth's shadow on a Moon orbit, the Moon's on an Earth orbit) found by a geometric search over the whole season (so none is missed between dates), each with its start, end, continuous duration (not limited to one orbit), umbra and penumbra time, time inside that body's shadow and umbra, and the bodies that shadowed it (`shadowed_by`: `CentralBody` values such as `moon` and `earth`). `longest` and `max_eclipse_duration` keep their meaning (the central body's repeating eclipse).
It also outputs the season interval `step`, the in-orbit interval `shadow_step` and the approximation `fixed_sun_per_orbit`.
The verdict is informational only and no checks are attached. The KPIs list the longest eclipse and the lower and upper ends of the β range under the orbit topic.

`fune case from-eclipse <new ID> --at longest|beta_min [--mode <mode>]` re-analyzes the latest conditions with
the service's `case_from_eclipse_op` and builds an existing `SetCase` Op.
HTTP sends `{ "id": "season_longest", "at": "longest", "mode": null }` to `POST /ops/case_from_eclipse`
and saves the returned Op with the ordinary `POST /ops`. The GUI's orbit page uses the same entry point, so the preview and the CLI output are shared.
The case stores β (rad) and an optional mode. The sample's date is recorded in the description and not in the case's `epoch` (below).
This is a case that reuses a representative β condition; it does not change the start time of later analyses through the date in the description.
Overwriting an existing ID and unknown modes are rejected. `to_cli` returns a `fune case set` that keeps the value and the date.

**Heliocentric cruise (the Sun as central body).** The power and thermal analyses run with `central = "sun"`: the timeline gives the Sun distance `|r|` at each time (so the solar flux is `S₁ (AU/d)²`
and the generation scales the same way), there is no eclipse (the sunlit fraction is 1), and the thermal analyses take albedo and planet infrared as 0 (§5.2).
A case's `beta` is an input error there (the Sun direction has no orbit plane to measure β from), so cruise cases do not set it.
`power.sizing` is not available for a heliocentric orbit: it is sized against the longest eclipse and β season, which an orbit about the Sun does not have (the input error above).
The worst cases of a cruise are the perihelion and the aphelion, made as analysis cases with `sun_distance` (a length, key `cases.<ID>.sun_distance`, dimension checked like `beta`):

`fune case from-sun-distance <new ID> --at min|max [--mode <mode>]` finds the smallest or largest Sun distance of the orbit between the epoch and `duration`
(`sat_analysis::orbit::sun_distance_extremes`: samples at the usual step, then a golden-section refinement around the extreme; if the span is shorter than half an orbit the extreme is at the span's end)
with the service's `case_from_sun_distance_op` and builds an existing `SetCase` Op (HTTP: `POST /ops/case_from_sun_distance` with `{ "id": "perihelion", "at": "min", "mode": null }`, saved with `POST /ops`).
The distance is written in AU and the date of the extreme is recorded in the description (the day of the extreme as an `epoch` is made by `fune case from-geometry`, below). The orbit must have the Sun as central body (otherwise an error).
A case with `sun_distance` makes every analysis use a **circular orbit at that distance** instead of the orbit conditions (inclination, RAAN, epoch and propagator are kept; `Context::orbit`).
So `thermal.steady` is the steady state at that distance (the orbit average of a circular orbit is constant), and `thermal.transient`, `power.orbit_generation` and `power.energy_balance` run at that distance
(for a circular orbit about the Sun the Sun direction turns slowly, one turn per orbit, and the attitude law follows it). A `sun_distance` on an orbit whose central body is not the Sun is a missing input naming `cases.<ID>.sun_distance`.
Without such a case, the orbit conditions are used as they are: `thermal.steady` then averages over one orbit (a year-scale period) with the time mean of the inverse square of the distance (`⟨(a/r)²⟩ = 1/√(1−e²)` for an ellipse).
A time series about the Sun with no number of orbits written runs **one** orbit instead of three (`spec::DEFAULT_HELIOCENTRIC_ORBITS`; an explicit `orbits` is used as written),
and its step is the usual period/200 (a year-long orbit is sampled about every 1.6 days; a `time_step` of 30 s over a year is rejected as too many samples).
The thermal transient integrates the whole span with the same adaptive method, so its cost grows with the span (about a minute in a debug build for one year of the demo; seconds in a release build).

#### Mission geometry (`orbit.geometry`)

`orbit.geometry` is `AnalysisArea::Condition(ConditionTopic::Orbit)` and has no settings. It reports how far the spacecraft is from the Sun and the Earth, and at which angles, over each phase.
The distances and angles are computed in one place, `sat_astro::timeline::geometry`, from the orbit as a function of time (`Trajectory`), with the Sun and Earth positions from the ephemeris (DE440 if registered, otherwise the analytic one; the output says which, in `ephemeris`).

- **Legs.** One leg per phase in the phase order (`order`, then ID). The orbit of a leg is the orbit in effect for that phase (the phase's `[orbit]` if it has one, otherwise `conditions/orbit.toml`), and the leg starts at that orbit's epoch.
  A design without phases has one leg for the design orbit (`phase` is empty). A selected case does not pick a leg: all phases are reported.
- **Span.** The orbit's one-off span if it has one, otherwise the phase `duration` if written, otherwise one orbit; `span_basis` says which (`one_off`, `phase_duration`, `one_cycle`). The span is split into 720 equal samples (`sample_step`).
- **Definitions.** Distances are from the probe to the centre of the body (the Earth is the origin of the ephemeris; for an orbit about the Earth the Earth distance is the orbit radius, and for an orbit about the Sun the Sun distance is the orbit radius).
  `sep` (SEP) is the angle at the Earth's centre between the Sun and the probe (near 0° at solar conjunction, near 180° at opposition); `spe` (SPE) is the angle at the probe between the Sun and the Earth (the phase angle used for antenna and array geometry).
  For an orbit about the Earth, SEP is the geocentric Sun–satellite angle and goes around once per orbit, so it is not a conjunction angle there. The one-way light time to the Earth is the Earth distance divided by the speed of light.
- **Output per leg.** `sun_distance` and `earth_distance` each with `min` and `max` (a `value` and the `epoch` of it), `sep_min` (the closest approach to conjunction), `light_time_max`, and a `series` (time from the leg start; channels `sun_distance`, `earth_distance`, `sep`, `spe`).
  The extremes are refined between the samples around the extreme sample (golden section, one extremum assumed there); a variation faster than the sample step, such as the orbit of a low Earth satellite in SEP, is not resolved.
  The analysis judges nothing and has no notes. Later stages read `legs[].earth_distance.max` (the farthest distance and its date) and `legs[].sun_distance.max.epoch` by phase ID.

#### The time of a case (`epoch`) and the worst-day cases

A case may carry `epoch` (ISO 8601, `cases.<ID>.epoch`): **the time at which the time-series analyses run in that case start on the case's orbit** (the orbit in effect for the case's phase, any source), instead of the orbit's own epoch.
`Context::case_trajectory` is the one place that applies it (`Trajectory::starting_at`; every time-series projection in `timeline.rs` goes through it). A case without `epoch` behaves exactly as before.
To analyse a lunar eclipse of a Moon orbiter, give a case an `epoch` inside the eclipse (the start or the dates of `parent_shadow.events` from `orbit.eclipse_season`) and a span long enough for the analysis: the sunlit fraction of that time series, and so the power, thermal and attitude results and the `eclipse_entry`/`eclipse_exit` anchors of modes and sequences, include the Earth's shadow. The same way shows the Moon's shadow on an Earth orbiter.

- **Periodic orbits** (Kepler elements): the elements are advanced to the epoch (the J2 secular drift of RAAN, argument of perigee and mean anomaly for `j2`, two-body for `kepler`) and the series starts there, so the Sun geometry (season, β, Sun distance for a heliocentric orbit) is that of the date. The epoch may be before or after the orbit's epoch.
- **One-off orbits** (`transfer`, `state`, a span): the epoch must lie in `[orbit epoch, orbit epoch + span)`; the span becomes what remains (end of the span minus the epoch), so the window is clipped at the end of the orbit's span. An epoch outside the span, or exactly at its end (nothing left to analyse), is a missing input naming `cases.<ID>.epoch` with the span in the message; an unparsable epoch is also a missing input on that key.
  For a `state` orbit the state at the epoch is propagated once with the existing numerical propagation and becomes the new initial state.
- **Precedence with the other overrides.** `epoch` is applied last, to the orbit as the other overrides leave it: the case's `sun_distance` first replaces the orbit by a circle, then the series starts at the epoch on it; the case's `beta` replaces the RAAN so that β holds **at the start time** (so an explicit `beta` always wins over the geometry that the epoch alone would give).
  `beta` and `sun_distance` stay not applicable to non-`elements` orbits; `epoch` is applicable to every source. Analyses that read the orbit as Kepler elements rather than as a time series (`orbit.eclipse_season`, `orbit.decay`, `power.sizing`'s season) do not read `epoch`; the orbit averages of `thermal.steady` start at it like any time series (the same result over a whole periodic cycle, the remaining span for a one-off orbit).
- **Worst-case calculations do not read `epoch`.** The link budget keeps the farthest Earth distance over the whole span of the phase's orbit (`distance_model = earth_to_body` or `station_to_body`, with `range_max_epoch`), and the power sizing keeps the farthest Sun distance over the mission duration (below). A case is a way to choose what a time series shows, not to weaken a worst-case sizing.

`fune case from-geometry [--phase <ID>] [--prefix <name>] [--mode <mode>]` (service `cases_from_geometry_ops`; HTTP `POST /ops/cases_from_geometry` with `{ "phase": "NOMINAL_OPS", "prefix": null, "mode": null }` returns the Ops, saved with `POST /ops`)
generalises the creation of cases from a date: it reads the leg of the phase from `orbit.geometry` (one geometry for every source; the leg's span as above) and writes three cases whose `epoch` is the day of
the **maximum Sun distance** (`<prefix>_sun_far`), the **minimum Sun distance** (`<prefix>_sun_near`) and the **maximum Earth distance** (`<prefix>_earth_far`), with `phase` set to the given phase and the quantity and date in the description.
The prefix defaults to the lower-case phase ID (none for a design without phases; a design with phases requires `--phase`). The names are fixed, so running it again gives the same files; a case that already exists keeps all its other fields (its mode only changes when `--mode` is given) and gets the new `epoch`, `phase` and description.
The results are ordinary cases that can be edited (`fune case set … --epoch`; `fune case set-epoch <ID> <time>` / `unset-epoch <ID>` change only the `epoch` and keep every other field; HTTP `{ "command": "case_epoch", "case": "hot", "epoch": "2031-05-02T00:00:00Z" }` to `POST /ops/from_command`; the service reads the time like the analysis does and rejects one it cannot parse; a time outside a one-off span is only found by the analysis, as the missing input on `cases.<ID>.epoch`).
The GUI's analysis cases page has the same two operations: a pencil in the start-time column (`set-epoch`, an empty field clears it) and "Cases from the worst days" (`from-geometry`; the phase list and mode list come from the design, the Ops and the equivalent commands are previewed before saving). The days are as accurate as `orbit.geometry` (720 samples per leg, refined by golden section: about a second for a smooth extreme). An extreme at the very end of a one-off span gives an epoch with no window left (see above), which `fune case from-geometry` still writes.
`fune case from-sun-distance` remains for the steady analyses (it writes a `sun_distance` override, a circular orbit, for an orbit about the Sun with Kepler elements); `from-geometry` is the one for time series on any orbit.

#### Total ionising dose (`orbit.total_dose`)

`orbit.total_dose` is also `AnalysisArea::Condition(ConditionTopic::Orbit)` (the environment depends on the orbit). It adds up the radiation dose each part receives over the mission from an **environment table that you supply**, and compares it with the dose the part tolerates.
**Limits.** No radiation-belt, solar-particle or shielding-transport model is built: the numbers in the table are yours. The shielding of a part is one equivalent aluminium thickness (a uniform spherical shell around the part); displacement damage and single-event effects are not computed.

*The environment table.* A `curve` value (the type of `payload_mass_by_c3`, see "Capability curve") on the orbit table: dose **rate** (absorbed dose per time, e.g. `Gy/yr`) against shielding thickness (equivalent aluminium, a length). The values must be positive and the thicknesses strictly increasing. It is written in `conditions/orbit.toml`, or in a phase's `[orbit]` (the phase's orbit table replaces the design's as a whole, so a phase with its own `[orbit]` needs its own table):

```toml
dose_rate_by_shielding = { at = [0.5, 1.0, 2.0, 4.0, 8.0], at_unit = "mm", values = [400.0, 120.0, 30.0, 5.0, 0.8], unit = "Gy/yr" }
```

`fune set conditions.orbit.dose_rate_by_shielding "0.5:400 1:120 2:30 4:5 8:0.8 (mm -> Gy/yr)"`; for a phase `fune phase set-field <ID> orbit.dose_rate_by_shielding "…"`. Dose is written in `Gy` (`rad` is refused as ambiguous: 1 krad = 10 Gy). The dimension of the values is `AbsorbedDoseRate` (`L² T⁻³`).
`check` reports `curve.shape` (arguments not increasing, a non-positive value) and `unit.dimension` for the units.

*Part inputs* (optional built-in attributes of every component, section `radiation`): `shielding` (Length, equivalent aluminium thickness) and `tid_tolerance` (AbsorbedDose, the total dose the part withstands). A part is evaluated when it writes either. Design-wide, in `analysis/common.toml`:

```toml
[radiation]
default_shielding = { value = 3.0, unit = "mm" }   # for parts that write a tolerance but no shielding (if absent they are not evaluated)
design_margin     = 2.0                             # radiation design margin RDM (default 2, stated in the output)
```

*Method.* Legs are the phases in order when any phase has a `duration`, else one leg: the design orbit with the mission duration (as the RCS unloading of `propulsion.dv_budget`). For each part and leg the dose rate is read from the leg's table at the part's shielding and multiplied by the leg's duration; the part's total is the sum over the legs.
**The table is read log-linearly**: linear in thickness and logarithmic in dose rate (so midway between two points it is the geometric mean of their rates), decided once in `sat_astro::math::interpolate` and echoed as `interpolation`. **There is no extrapolation**: a part whose shielding is outside a leg's table is *not evaluated* (no total, no verdict, a warning check `dose:<part>`); the nearest end value is never used.
Margin = `tolerance / (total × RDM) − 1` (`spec::ratio_margin`); negative is a violation. A part without a tolerance gets its dose and no verdict. Example: 10 Gy/yr for 2 yr is 20 Gy; with a tolerance of 100 Gy and RDM 2 the margin is 100 / 40 − 1 = 1.5.
A leg with no duration or no environment table is listed in `legs[].status` and left out of the totals, with the warning check `phases_left_out` (the totals are then lower bounds). The output also gives, per leg, the rate and dose at a reference shielding (the thinnest evaluated part), `reference_shielding`, and the part with the least margin (`worst`).
The KPI is the minimum margin. Missing inputs: a part with `tid_tolerance` or `shielding`, an environment table (or the data of `fune data fetch radiation`, from which the trapped-particle environment of the leg's orbit is computed), and (for the mission leg) the mission duration, each with a fix.
**Environment source.** A table of the user always wins. A leg without one gets, when the radiation and SHIELDOSE-2 data are installed and the leg has a duration, the table of `orbit.trapped_dose` for that leg's orbit (the larger of solar minimum and maximum at each thickness; trapped protons and electrons only). `legs[].environment_source` says which (`user_table`, `computed_trapped`), and a computed table adds the warning check `environment_source`: the totals are then lower bounds (no solar protons, no cosmic rays). No requirement keys the dose: the tolerance is a property of the part and the margin factor a design value, so a requirement can only verify the analysis as a whole (`verify.analysis = "orbit.total_dose"`).

#### Trapped particle flux (`orbit.trapped_flux`)

`orbit.trapped_flux` is `AnalysisArea::Condition(ConditionTopic::Orbit)`. It gives the orbit-averaged and peak integral flux of trapped protons (AP-8) and electrons (AE-8) for solar minimum and maximum, the fraction of time with flux,
and the mission fluence (mean flux × the mission duration). Its input is built from the design orbit (one day of samples; the case's β applies as for the other orbit analyses) and the mission duration; it has no settings and no part data.
The AP-8/AE-8 data files are not part of a design: without them the analysis is a missing input whose reason says `fune data fetch radiation`. No dose or shielding depth is computed (the dose of a part stays the user's table of `orbit.total_dose`).
The models, the field each map is paired with, the limits and the data sources are in [trapped-radiation.md](trapped-radiation.md).

#### Trapped particle dose versus shielding depth (`orbit.trapped_dose`)

`orbit.trapped_dose` is `AnalysisArea::Condition(ConditionTopic::Orbit)`. It converts the orbit-averaged AP-8/AE-8 spectra into the dose rate in silicon behind aluminium shielding with SHIELDOSE-2, for solar minimum and maximum: per case a table of aluminium thickness → protons, electrons, bremsstrahlung and total (SI dose rate, shown per year).
Its input is the same as `orbit.trapped_flux` (one day of the design orbit; the case's β applies) plus optional `thicknesses`, `geometry` (default the centre of a solid aluminium sphere) and `nuclear` (default none); it has no design settings and no part data, and the output's `used` records what was used. It covers trapped particles only.
If a species has only two differential points because the positive differences start after the first interval, `differential_spectrum` warns that its dose is omitted. Without the data files (`fune data fetch radiation`) it is a missing input. `orbit.total_dose` uses its table for a leg without an environment table of its own (see above). Method, geometry normalisation (the factor 2 of the sphere), limits and verification are in [trapped-radiation.md](trapped-radiation.md).

#### Altitude decay by atmospheric drag and orbit maintenance (`orbit.decay`)

`orbit.decay` is also `AnalysisArea::Condition(ConditionTopic::Orbit)`. Its settings are `[decay]` in `conditions/orbit.toml` (all optional; the defaults are held by the analysis).

```toml
[decay]
span             = { value = 25, unit = "yr" }   # upper limit of the integration span (default 25 years)
reentry_altitude = { value = 120, unit = "km" }  # perigee altitude regarded as reentry (default 120 km)
drag_area        = { value = 0.06, unit = "m^2" } # drag area (if absent, the mean projected area over all directions of the union of the part boxes; §5.9)
band             = { value = 2, unit = "km" }    # altitude band for orbit maintenance (if absent, drag is cancelled continuously)
```

The upper limit of the lifetime (the disposal requirement) is **not** a setting: it is the `at_most` requirement with `verify.analysis = "orbit.decay"` and `verify.check = "max_lifetime"` (§7.9).
Without such a requirement no lifetime check is made.

Other input values use existing ones: the orbit (`conditions/orbit.toml`; the case β is not used), the mass (the sum of the parts' mass properties),
the outer shape (the boxes of all parts with a `size`, placed by the configuration in effect: the phase's configuration of the case, else the base; the same geometry as `structure.external_geometry`, §5.9), the drag coefficient (`analysis.aocs.drag_coefficient`, 2.2 if absent), and
the mission duration (the requirement `input = "mission_duration"`; the period used to judge lifetime and to accumulate the orbit-maintenance ΔV; 1 year if absent).
The propellant for orbit maintenance is the usable propellant of the propulsion analysis (`propulsion.propellant`, §7.7) (the propellant used with margin included); the propellant is not written here.
The specific impulse is the lowest among the propulsion subsystem's thrusters (conservative side), and the mass before firing is the mass with propellant loaded (`wet_mass`). The propellant and thruster used appear in the result's
`used.propellant` and `used.thruster`. Without a propulsion subsystem (maneuvers or propulsion parts), the propellant lifetime is not computed; with one, the propulsion inputs are required
(if they are missing, the altitude decay is also a missing input). The earlier `propellant` in `[decay]` is no longer read or used, and `check` urges removing it with a warning (`setting.moved`)
(`fune setting unset conditions.orbit.decay.propellant`).

**Method (orbit-averaged semi-analytic)**: With the semi-major axis `a` and the RAAN as state, the orbit-averaged rate of change of the semi-major axis over one orbit,
`da/dt = 2a²/μ ⟨v · a_D⟩` (the energy form of Gauss's planetary equations), is integrated with RK4. `a_D` is the drag acceleration from the NRLMSISE-00 effective mass density (including anomalous oxygen),
the velocity relative to the co-rotating atmosphere, and `Cd·A/m`; one orbit is sampled at 12 equally spaced points and averaged with the trapezoidal rule
(agreeing with 24 and 48 points to 4 digits). For a circular equatorial orbit with an altitude-only atmosphere it agrees with King-Hele's `da/dt = −ρ (Cd·A/m) √(μa) (1 − ω_E a/v)²`
(confirmed by tests). The RAAN advances at the J2 secular rate (for orbits that are not sun-synchronous, the orientation of the orbital plane relative to the dayside atmospheric bulge changes).
The step is at most 1 km of altitude decay per step and between 10 minutes and 10 days, and is cut at the boundaries of the space-weather samples. Reentry is the time when the perigee altitude falls below the reentry altitude (linearly interpolated within a step).
The orbit-maintenance ΔV is the integral of the thrust `−v̂ · a_D` that cancels along-track drag (with a band, the integral until the orbit is returned instantly to the original altitude at the lower edge of the band; equal to the ΔV to raise it, to first-order approximation).
The propellant lifetime is the ΔV obtained by using all the usable propellant (`sat_astro::rocket`) divided by the ΔV per year.

**Range of applicability**: near-circular orbits (a caution is issued above eccentricity 0.01; changes in eccentricity and argument of perigee are not tracked), altitude of roughly 180 to 1000 km.
Area and Cd are constant (attitude and panel orientation are accounted for by how the area is given). The one-orbit average picks up the daily change in universal time, so ΔV fluctuates by about 1% depending on the step.

**Solar activity conditions**: three conditions that hold the long-term values of ECSS-E-ST-10-04C Table 6-3 constant over the whole period (low F10.7 = 65, Ap = 0; medium 140, 15; high 250, 45), plus,
when a space-weather table is present (`fune data fetch space_weather`), the condition `dated` looked up by date. After applying any input patch, the service builds a series with `space_weather_at` every 27 days from the effective epoch through the longer of the lifetime integration and station-keeping spans. A patch that sets `dated_weather` supplies the series, and a patch that sets it to `null` disables the dated condition.
When a run uses the generated series, the result's `space_weather` records the table's source, retrieval time, SHA-256 and range. Outside the table and for missing values the medium preset is used.
`weather_sources` covers the whole series and gives counts by source for F10.7 and Ap, along with the first use of forecast values and presets (the table's monthly forecasts have no Ap).

**Verdict**: a caution is issued if any condition reenters earlier than the mission duration (orbit maintenance is needed). The lifetime limit is judged with the representative condition (`dated`, or medium if absent)
(keeping the low preset for decades is an extreme assumption that ignores the solar cycle, so it is not used). If it does not reenter within the integration span, a caution is issued when the span is shorter than the limit.
A caution is issued if any condition has a propellant lifetime that does not reach the mission duration. The KPIs are the shortest lifetime, the largest one-day altitude decay and the largest one-year orbit-maintenance ΔV.

**Order-of-magnitude checks (tests)**: for a 3U CubeSat at 500 km (4 kg, 0.039 m², Cd 2.2), the lifetime is about 2.6 years for medium and about 0.7 years for high (Oltrogge & Leveque, SSC11-VII-2, 2011 gives
2 to 10 years for a 3U at 500 km, and NASA's CubeSat 101 says "a few years at 500 km"). At 400 km it is about 0.5 years for medium. For an ISS-class case (m/(Cd·A) ≈ 130 kg/m², 410 km, 51.6°), the decay is
about 3 km per month for medium and about 11 km for high (the same order as NASA's explanation of "about 2 km per month on average").


## 2. Layer structure

| Layer | Contents | Created by | Used by | Storage |
|---|---|---|---|---|
| File layer | A `toml_edit::DocumentMut` per file, and position information | store (`read`) | the store's writes | the git working tree |
| Design | Values as written (`0.62 kg`; `1.0 mN*m` keeps its unit as written), sources, file locations. Normalized with typed IDs | the store's read + structural checks | ops (the target of edits), the GUI's "original value" display | the file layer itself |
| Resolved | Each part's values (SI) with catalog, kind and overrides layered, the origin of values (catalog / override / derived), the weakest evidence, body-frame coordinates obtained by following mounts, the selected candidate | `resolve(&Design)` (a pure function) | projection to analyses, GUI tables, check() | no (rebuilt each time; tens of ms for thousands of items) |
| Derived | Mass properties (total mass, center of mass, inertia), budgets, analysis and SIM results | budget, the analysis library, SIM | GUI, CLI, PR comments | not as a rule. Output location in §9 |

```mermaid
flowchart LR
  F["File layer<br/>TOML / CSV"] -->|"store read"| D["Design<br/>as written"]
  D -->|"resolve()"| R["Resolved<br/>SI, with provenance"]
  R -->|"project()"| I["Per-analysis input types"]
  I --> A["Analysis library / SIM"]
  A --> X["Derived<br/>budgets, analysis results"]
  O["Op (edit)"] -->|"plan / apply"| F
```

## 3. Entities

| Entity | Role | File | Main contents |
|---|---|---|---|
| Project | Settings for the whole project | `fune.toml` | schema version, the TOML version to write, references to shared catalogs |
| Allocation | Allocation | `budget/allocation.toml` | system margin and the allocation per subsystem (or per part) for each of mass, power and data. The limits are requirements (`verify.budget`, §7.9), not keys here |
| BudgetPolicy | Margin policy | `budget/policy.toml` | growth margin per maturity, default width of uncertainty, harness allowance |
| AttributeDef | Quantity kind | `defs/attribute/<id>.toml` | value type, dimension, allowed units, display unit, value range, whether it is looked up by state, which budget it enters, whether it is a direction (`unit_vector`: a unit vector in the part frame, drawn as an axis in 3D), and for a field-of-view half angle the direction attribute it is around (`fov_axis`, e.g. the built-in `fov_half_angle` has `fov_axis = "boresight"`; 3D draws the view cone from it, with the apex of §5.8). `fune attr add` takes `--unit-vector` and `--fov-axis <attribute>`; the Web does not know the attribute IDs. A text attribute can name a part with `references = "part"` (and `reference_roles`, with `fune attr add --references part --reference-roles a,b`): the GUI offers those parts to choose from, a part that does not exist is `ref.part`, renaming the part rewrites the value, and deleting a part that is named is refused (the same as `tank`). `fov_axis` is a reference to the direction attribute, so renaming that attribute rewrites it. Definition IDs are unique ignoring letter case, built-in ones included (adding or renaming to `Foo_x` next to `foo_x` is refused, because on a case-insensitive file system the two files would be the same file). A curve attribute (`type = "curve"`) names the dimension of its argument in `at_dimension` (`fune attr add --at-dimension Length`). |
| KindDef | Part kind | `defs/kind/<id>.toml` | parent kind, required and optional attributes, vocabulary of equipment states (off / standby / on …), port templates, role. A kind file without `extends` inherits nothing (the attributes of `component`, such as the default specific heat, are not added), so `fune kind add` writes `extends = "component"` when `--extends` is omitted; `--extends none` makes a kind that inherits nothing (like the demo's `wire`) |
| CatalogItem | Definition of a purchased or designed item (ElementDefinition) | shared catalog or `catalog/[<dir>/…]<id>.toml` (§11.1) | kind, model number, maturity, tags (`tags = ["flight_proven", "domestic"]`: a free classification that is neither manufacturer nor kind; omitted when empty; `fune catalog set <item> tags a,b` / `unset`; a tag is non-empty, has no leading or trailing whitespace and no `,`, and is not duplicated within the same item), attribute values, port values, shape, the datasheet source (a source ID; §7.8) |
| Group | Subsystem or nested folder | a directory under `parts/` that has no same-named file (the top level is usually a subsystem ID) | none (the subsystem's display name is a built-in vocabulary entry; allocations are in `budget/allocation.toml`) |
| Part | A use in the product tree (ElementUsage) | `parts/<…>/<ID>.toml` | definition (catalog / kind), trade candidates, count and redundancy, mounting target and relative attitude, override values, the nets the ports belong to Writing one state of a per-state value (`fune set RW_X.power.on "2 W"`) leaves the other states as they were: the catalog value (including a catalog value that is one constant for every state) and the source of each state that was not written. |
| Mode | The satellite's operating mode | `modes/<ID>.toml` | duration, part → {state, time fraction, active count, spare state}, eclipse override, joint laws per part (§7.12) |
| Net | Electrical connection (logical) | `nets/<ID>.toml` | kind (power / data / rf), rail voltage, regulated or not, source port, current limit, protocol, remarks |
| Harness | Cable segment (physical) | `harness/<ID>.toml` | ports at both ends, the nets it carries, wire, number of cores, length |
| Case | Analysis case | `cases/<ID>.toml` | a mode or mode time series, a phase (§7.10), which side of the uncertainty to read, Sun distance (cruise), the start time `epoch` (a day on the orbit), orbit, attitude law, environment conditions, period |
| Phase | Mission phase (commissioning, nominal operations, disposal) | `phases/<ID>.toml` | order, start and end conditions (free text), duration, the modes used, and optional configuration selection and overrides of the orbit and of the attitude law per mode for the cases that name the phase (§7.10) |
| Configuration | A named overlay of part poses (stowed, deployed and other placement variants) | `configurations/<ID>.toml` | label, optional English label (`label_en`), description, and per part a replacement pose (§7.11) and joint law (§7.12) |
| Maneuver | Maneuver | `maneuvers/<ID>.toml` | category (a row of the ΔV budget), calculation stage, thrusters, preceding maneuver, target orbit, constraints for fine-grained stages only, dates of an interplanetary transfer (§7.7) |
| Ground station | A ground station for the communication analyses | `conditions/ground/<ID>.toml` | label, latitude, longitude, altitude, minimum elevation, and the antenna and receiver values per band (`[link.<band>]`; §1.1) |
| Source | Ledger of sources | `sources/[<dir>/…]<ID>.toml` (§11.1) | kind (datasheet / measured / analysis / judgement / placeholder), reference, document version, retrieval date, SHA-256, distribution category, date, author (§7.8) |
| Requirement | Requirement (lightweight, a flat list) | `requirements/<ID>.toml` | statement (Japanese and English), the dimension of the constrained quantity, constraint (direction and value), quantification (all cases / named cases), source (a source ID), and what verifies it (an analysis check or a budget). The verdict itself comes from the analysis or budget (§7.9). Formal verdicts written out to external verification tools are not decided yet |
| Table | Tabular data | `tables/<ID>.csv` + `tables/<ID>.toml` | states over time (positions and velocities, §7.13). The units, the frame and the central body are declared on the TOML side. A reference from an attribute value (curves and characteristic tables) is not read yet |
| Tool | An analysis of your own | `tools/<ID>/tool.toml` | the program to run, its inputs and its outputs (§7.14). The code beside it is not design data |
| View | Presentation-only information (outside Design) | `view/…` | coordinates of the system diagram, the 3D camera |

### 3.1 Roles and states of kinds

Project-defined attributes and kinds can be renamed (`fune attr rename <ID> <NEW>`, `fune kind rename <ID> <NEW>`; Ops `rename_attribute`, `rename_kind`; `POST /ops`). The definition file is moved and
every reference found by the reference index (`Design::references`) is rewritten: for an attribute, the `required` / `optional` lists of kinds and the `[attr.<ID>]` keys of parts and catalog items
(including the by-state tables); for a kind, the `kind` of parts and catalog items and the `extends` of other kinds. Built-in attributes and kinds cannot be renamed, the new ID must follow the ID rules and must not be taken
(built-in ones included), and `fune check` still rejects names that clash with field names (`def.reserved`). Items of shared catalogs are read-only and cannot be rewritten, so a rename is refused
while one of them uses the definition (change the shared catalog first). Nothing else refers to a definition (analysis settings, view files and mode tables hold part, group, mode and net IDs only).

- A kind's `role` is a value of `fune_model::builtin::Role` (`enum_text!`). Its spelling is defined in one place, `role.rs` of fune-model (re-exported as `builtin::Role`), and unknown roles are rejected when serde reads them. If omitted, the parent kind's role is used, and if the parent has none, there is no role. Custom kind IDs are free, but the vocabulary of roles is not extended.
- A role's display name is the Japanese and English name of the corresponding built-in kind. `labels.role_system` holds the subsystem of every role, keyed by Role (correspondences that belong to no subsystem are made explicit as `None`). The API returns roles as the TS `Role` type, and the Web icon table covers all roles.
- The vocabulary of states is defined freely per kind. Only the conventional stopped state uses `fune_model::builtin::STATE_OFF`, and the processing that chooses the default state also refers to this constant (it is not made an enum). The convention is that a kind with the thruster role has the firing state `STATE_THRUSTER_FIRING` (`on`) in its vocabulary; if it does not, `fune check` emits a warning (`def.thruster_firing_state`).

## 4. Rust types (Design layer)

```rust
/// Typed ID. Matches the stem of the file name (or directory name) and is unique overall (compared case-insensitively).
pub struct Id<T> { name: SmolStr, _t: PhantomData<fn() -> T> }

/// The design as written. An immutable snapshot; a new one is made on every edit.
pub struct Design {
    pub project: Project,
    pub budget: Budget,                                    // budget/allocation.toml and policy.toml
    pub attributes: BTreeMap<Id<AttributeDef>, Arc<AttributeDef>>,
    pub kinds: BTreeMap<Id<KindDef>, Arc<KindDef>>,
    pub catalog: BTreeMap<CatalogRef, Arc<CatalogItem>>,   // with an origin, such as "lab/rw_18mNms"
    pub groups: BTreeMap<Id<Group>, Group>,                // directories with no same-named file
    pub parts: BTreeMap<Id<Part>, Arc<Part>>,
    pub modes: BTreeMap<Id<Mode>, Arc<Mode>>,
    pub nets: BTreeMap<Id<Net>, Arc<Net>>,
    pub harnesses: BTreeMap<Id<Harness>, Arc<Harness>>,
    pub cases: BTreeMap<Id<Case>, Arc<Case>>,
    pub maneuvers: BTreeMap<Id<Maneuver>, Arc<Maneuver>>,  // maneuvers/ (§7.7)
    pub phases: BTreeMap<Id<Phase>, Arc<Phase>>,           // phases/ (§7.10)
    pub configurations: BTreeMap<Id<Configuration>, Arc<Configuration>>,  // configurations/ (§7.11)
    pub sources: BTreeMap<Id<Source>, Arc<Source>>,
    pub requirements: BTreeMap<Id<Requirement>, Arc<Requirement>>,
    pub conditions: ConditionsSettings,                    // conditions/ (§1.1)
    pub analysis: AnalysisSettings,                        // analysis/ (§5)
    pub views: BTreeMap<String, ViewLayout>,               // view/ (§10.4)
    pub catalog_lock: Option<CatalogLock>,                 // catalog.lock (§12.2)
    pub revision: Revision,                                // BLAKE3 of the tracked files' (path, bytes)
}

/// A node of the product tree. Group and Part IDs are unique within the same namespace.
pub enum NodeRef { Group(Id<Group>), Part(Id<Part>) }

pub struct Group {
    pub parent: Option<NodeRef>,           // determined by the directory
}

pub struct Part {
    pub parent: Option<NodeRef>,           // determined by the directory (not written in the file)
    pub def: PartDef,                      // Catalog(CatalogRef) | Kind(Id<KindDef>)
    pub candidates: Vec<CatalogRef>,       // trade candidates. The catalog in def is the selected one
    pub count: u32,                        // count. If individual attitudes or wiring are needed, make them separate Parts
    pub redundancy: Redundancy,            // none (default) / cold / warm
    pub mount: Option<Mount>,              // the mounting target Part and mount point
    pub pose: Option<Pose>,                // position and attitude relative to the mount point's frame (for a root, which has no mount: in the body frame)
    pub joint: Option<Joint>,              // one-axis joint over the written pose (§7.12)
    pub mount_points: BTreeMap<Id<MountPoint>, Pose>,       // points where other parts attach to this one
    pub attr: BTreeMap<Id<AttributeDef>, Authored<Value>>,  // overrides of catalog values
    pub ports: BTreeMap<Id<Port>, PortBinding>,             // port → the net it belongs to
    pub maturity: Option<Maturity>,        // off_the_shelf / modified / new
    pub loc: Loc,
}

/// A written value, with its source and location.
pub struct Authored<T> { pub value: T, pub from: Option<From>, pub loc: Loc }

/// The value type is declared by AttributeDef, and the match is checked at load time.
pub enum Value {
    Scalar(Uncertain<Quantity>),
    ByState(BTreeMap<Id<State>, Uncertain<Quantity>>),   // per equipment state (power, heat dissipation, etc.)
    Vec3 { x: f64, y: f64, z: f64, unit: UnitExpr, frame: FrameRef },
    Quat { w: f64, x: f64, y: f64, z: f64 },
    Tensor3 { m: [[f64; 3]; 3], unit: UnitExpr, frame: FrameRef },
    Enum(Symbol),
    Bool(bool),
    Text(String),
    Range { min: Quantity, max: Quantity },
    Curve { at: Vec<f64>, at_unit: UnitExpr, values: Vec<f64>, unit: UnitExpr },  // §5.6
    Nozzles(BTreeMap<String, Nozzle>),                   // §5.8: exhaust direction, optional position and half angle
    Table(Id<Table>),                                    // reserved: an attribute cannot use a table yet
}

/// The number and unit as written. mN*m is kept as mN*m, and conversion to SI is done in Resolved.
pub struct Quantity { pub number: f64, pub unit: UnitExpr }

/// A nominal value and optional uncertainty. Which side to read is decided by the analysis case.
pub struct Uncertain<T> { pub nominal: T, pub min: Option<T>, pub max: Option<T> }

pub struct Mode {
    pub label: String,
    pub description: Option<String>,
    pub states: BTreeMap<Id<Part>, StateAssign>,
    pub max_duration: Option<Quantity>,    // time dimension. Used for the verdict of power.energy_balance (§5.1)
    pub when: Option<ModeWhen>,            // sunlit | eclipse | any: the period the longest-duration evaluation may place the mode in (§5.1)
    pub start: Option<StartRef>,           // { from: eclipse_exit | eclipse_entry, offset }: fixes the start of that evaluation (§5.1)
    pub eclipse: BTreeMap<Id<Part>, StateAssign>, // only the parts written here are replaced during eclipse
    pub joint: BTreeMap<Id<Part>, JointOverride>, // joint laws of this mode (§7.12)
}
/// The base state, and the fraction of time spent in other states. The remainder of the fractions is the base state.
pub struct StateAssign {
    pub state: Id<State>,
    pub duty: BTreeMap<Id<State>, f64>,
    pub active: Option<u32>,               // omitted means all units
    pub spare_state: Option<String>,      // explicit spare state for warm redundancy
}
pub enum Redundancy { None, Cold, Warm }

pub struct PortBinding { pub net: Id<Net> }

pub struct Net {
    pub kind: NetKind,                     // Power / Data / Rf
    pub label: Option<String>,
    pub source: Option<PortRef>,           // the power source ("PCDU.OUT3")
    pub rail: Option<Authored<Quantity>>,
    pub regulated: Option<bool>,
    pub limit: Option<Authored<Quantity>>,
    pub protocol: Option<Symbol>,
    pub bitrate: Option<Authored<Quantity>>,
    pub master: Option<PortRef>,
    pub note: Option<String>,
}

pub struct Harness {
    pub label: Option<String>,
    pub from: PortRef,
    pub to: PortRef,
    pub nets: Vec<Id<Net>>,
    pub wire: CatalogRef,                  // wire (mass and resistance per unit length)
    pub cores: u32,
    pub length: Authored<Quantity>,
}

pub struct Budget {
    pub allocation: BTreeMap<BudgetKind, Allocation>,      // Mass / Power / Data …
    pub policy: BudgetPolicy,
}
pub struct Allocation {
    pub limit: Option<Authored<Quantity>>,                 // an old key that is no longer read: the limit is a requirement (§7.9)
    pub system_margin: f64,
    pub alloc: BTreeMap<NodeRef, Authored<Quantity>>,
}
pub struct BudgetPolicy {
    pub growth: BTreeMap<Maturity, f64>,
    pub uncertainty: BTreeMap<Maturity, f64>,
    pub harness_allowance: f64,
}
```

## 5. Rust types (Resolved layer and projection to analyses)

```rust
pub struct Resolved {
    pub parts: BTreeMap<Id<Part>, ResolvedPart>,   // each part holds its product-tree parent (`parent`) and its mount (`mount`)
    pub configurations: BTreeMap<String, Resolved>, // the design resolved per configuration (§7.11); not part of any API output
}
// Diagnostics (severity, code, target `Target`, file location) are not a field of Resolved:
// they come from `fune_model::check` (and the load diagnostics of Design).

pub struct ResolvedPart {
    pub catalog: Option<CatalogRef>,       // the selected one when there are candidates
    pub kind: Id<KindDef>,
    pub count: u32,
    pub attr: BTreeMap<Id<AttributeDef>, ResolvedValue>,
    pub mount: Option<ResolvedMount>,      // the mounting target and the pose relative to it (the body-frame pose is composed by following the chain: `fune_projection::pose`)
    pub root_pose: Option<PoseSi>,         // the `[pose]` of a part with no mount (a root), in the body frame
    pub joint: Option<JointSi>,            // the part's own `[joint]` in SI (§7.12)
}

pub struct ResolvedValue {
    pub value: Cell<SiValue>,              // even if missing it is held as Unset and is not an error
    pub origin: Origin,                    // Catalog / Override / KindDefault / Derived / Unset
    pub evidence: Evidence,                // the weakest evidence (placeholder if any placeholder is mixed in)
    pub loc: Option<Loc>,
}
pub enum Cell<T> { Set(T), Unset }

/// Projection to the analysis library's input types. The analysis library does not depend on the design model.
/// (`fune_projection::dispatch`: one table row per analysis; `Context` carries the resolved design, the case and the configuration.)
pub trait Projects: Analysis {
    fn project(ctx: &Context<'_>) -> Result<Self::Input, ProjectionError>;
}
// A missing input is reported by target (fune_model::Target) as `MissingInputs`. It is displayed as a path such as "RW_X.max_momentum" or "<part>.power"
```

- Edit flow: an Op targets a path in Design (`RW_X.attr.mass`). The store turns it into a minimal-diff file edit,
  re-reads only the files it wrote to build a new Design, and rebuilds Resolved.
- Computation cache: Derived is memoized keyed by a fingerprint of the inputs. At the scale of thousands of items, simple full recomputation is enough.
  If it becomes slow, consider an incremental computation framework (such as salsa).

### 5.0 Editing a case

`fune case set <ID> --…` **writes the whole record** (`SetCase`): a field that is not given is removed. Every Op that replaces a record this way
(`case set`, `maneuver set`, `requirement set`, `source set`, `harness set`, `phase set` for its heading fields, `configuration set`, `net replace`, `sequence set`, the attribute and kind replacements)
reports the keys it removed from an existing file: the CLI prints `Removed from cases/hot.toml: beta, orbits (not given to set)` as a warning (`Would remove from …` before the diff of a `--dry-run`),
`POST /ops` returns them as `removed: [{ path, keys }]` (also with `dry_run`), and the GUI preview shows them. Nested keys are dotted (`target.altitude`); a key that a later Op of the same batch writes back is not reported.
To change one field and keep the rest, use the generic path `fune set <collection>.<ID>.<field> <value>` and `fune unset <collection>.<ID>.<field>`
(HTTP `POST /ops/from_text` and `/ops/unset_from_text` with the same `path`). They make one Op, `SetRecordField` (`{ "op": "set_record_field", "record": "cases", "id": "hot", "field": "beta", "value": { "type": "quantity", "value": … } }`; no `value` removes the field): the record must exist, the other fields stay as they are, a new key lands in its canonical position, and the result is validated like any other edit.
The collections and their fields (a field of a nested table is written with a dot, as in `constraint.value`):

| Collection | Fields (value type) |
|---|---|
| `cases` | `label`, `description`, `mode`, `phase`, `side` (`nominal`/`min`/`max`), `thermal_case`, `beta` (`"60 deg"`), `orbits` (integer), `sun_distance` (`"0.7 AU"`), `epoch` (ISO 8601) |
| `maneuvers` | `label`, `category`, `method`, `thruster`, `after`, `via_altitude`, `delta_v`, `target.body`, `target.altitude`, `target.perigee_altitude`, `target.apogee_altitude`, `target.inclination`, `constraints.sunlit_only` (`true`/`false`), `constraints.mode`, `constraints.duty` (number), `constraints.steering`, `transfer.departure`, `transfer.arrival`, `transfer.departure_by` |
| `requirements` | `label`, `statement`, `statement_en`, `quantity`, `source`, `input`, `constraint.kind`, `constraint.value`, `constraint.tolerance`, `constraint.min`, `constraint.max`, `quantify.all_cases`, `quantify.cases` (comma-separated), `verify.analysis`, `verify.check`, `verify.budget` |
| `harness` | `label`, `from`, `to`, `nets` (comma-separated), `wire`, `cores` (integer), `length` |
| `sources` | `kind`, `label`, `ref`, `revision`, `retrieved`, `sha256`, `distribution`, `date`, `by`, `note` |
| `phases` | the heading fields `label`, `order` (integer), `start`, `end`, `duration`, `modes` (comma-separated), `configuration` (the `[orbit]` and `[law.*]` tables are written by `--field` of `fune phase add|set` in the same edit, or one value at a time by `fune phase set-field`) |

The service reads the typed value from the declared type of the field (a quantity needs a unit, an enumeration must be one of its spellings, a count must be a non-negative integer); a field that does not exist is refused with the list of valid fields, and removing a required field (`requirements.<ID>.statement`) or writing a value the record cannot hold is refused before anything is written.
`maneuvers.<ID>.transfer.flybys` is not covered (use `fune maneuver set`). `phase` and `epoch` of a case make `SetCasePhase` and `SetCaseEpoch` (the same as `fune case set-phase` / `set-epoch`, which validates the time; the Ops themselves also refuse a time that cannot be read, so a direct `SetCaseEpoch` or a `SetRecordField` on `epoch` is refused the same way). The whole-record commands (`fune maneuver set`, `fune requirement set`, …) still replace the record and list what they drop. `fune maneuver set` (and the GUI form, which sends the same Op) keeps the source (`from`) of a quantity whose value and unit are unchanged.
A path is read as a record field only when it has at least three segments and its first segment is a collection name **and the design has no part (or group) with that ID**: an existing part wins, so `harness.mass` (two segments, always a part path) and `harness.power.on` (a part named `harness`) keep their usual meaning. When no such part exists, `harness.<ID>.<field>` is the record field. `cases` follows the same rule.

### 5.1 Condition selection for analysis cases

Projection's `case_policy::effective_case` gives priority to an explicit case. The targets to which `analysis.common.default_case` is applied
to the whole analysis when no case is given are only `power.orbit_generation`, `aocs.rw_unloading`,
`aocs.sensor_fov` and `thermal.transient`, as declared in the same module. Everything else analyzes the whole operation or all conditions with no case selected.
If the default setting points to a case that does not exist, it is a check error.
The `case` in the run result is the case ID used, and `case_source` is `explicit` / `default` (when no case is selected, both are null as a rule).
Setting changes not yet saved are applied to analyses by the same rule. The default case is not applied to `given`, which supplies the whole input.

When no case is specified, `power.energy_balance` lists all modes one case at a time, and each case's attitude law uses that mode's
`analysis.aocs.law`. Only the upper-level `timeline.attitude` uses the attitude law of the default case's mode, looked up by the same resolution function.
In this situation `case = null` and `case_source = default_attitude`. The default case's β, orbit count, side and so on are not applied.
If there is no default case, the attitude law is also used for the upper level only when it is unique; if there are several, it is a missing input.
When an explicit case is given, that case's mode and conditions are used as before.

An explicit case ID for an analyzed Power mode view or report export must exist in the design being read. Both operations return `not_found` for an unknown case.

The case's `phase` (an ID in `phases/`, §7.10) selects a mission phase for the case. In the projection, `Context::orbit_settings` is the only place that decides which orbit settings are in effect
(the phase's `[orbit]` if it has one, otherwise `conditions/orbit.toml`; see §7.10 for the rule) and `Context::laws` is the only place that decides the attitude laws in effect (`analysis.aocs.law` with the phase's `[law.<mode>]`
laid over it per mode). A case with no phase, or a design with no phases, reads the design's orbit and laws exactly as before. A phase that does not exist is a check error (`ref.phase`) and is ignored by the projection.

The case's `side` (`nominal`, `min`, `max`) chooses which side of a value's uncertainty the analyses read (`Uncertain<T>`: `SiScalar.min` / `max` beside the nominal).
The rule is literal and the same for every attribute: with `side = "max"` an analysis reads the value's `max` if the value has one and its nominal otherwise; `side = "min"` likewise with `min`;
`nominal` or no `side` reads the nominal. With no case (the default-attitude situation above, or a run with no case) every value is the nominal.
The choice is made in one place (`SiScalar::read`), and the scalar and per-state values that projections hand to analyses and the mass budget all go through it
(budgets run for a case follow it too; listings such as `part show` stay nominal). There is no per-attribute "conservative direction": a case that wants the worst case for generated power and for load
chooses the side per value by which bounds the data carries (for example, write only `max` on a load and only `min` on a generation efficiency, and use `side = "max"` or `"min"` accordingly).
A range such as a heater's `setpoint = { min, max }` is not an uncertainty and is not affected. The result's `side` shows the side that was read (`nominal` for a case with no `side`, absent when there is no case).
`check` notifies with info `case.side_without_bounds` when a case asks for `min` / `max` but no part or catalog value carries that bound.

How it combines with the budget policy: the growth margin (`budget/policy.toml` `[growth]`) is applied on top of the value that was read, so a `max` value still gets its maturity growth.
The policy's `[uncertainty]` width is not applied to inputs; it is only the default analysis margin of the thermal temperature-range verdict (a margin on predicted temperatures), so an explicit
`min` / `max` on a value (which moves the input) and that margin (which widens the verdict) are separate and are not double counted.

Each case's `energy_margin_per_orbit` in the power balance is the minimum energy margin over the completed orbits
(including battery efficiency, before clipping by the capacity limits, already converted to a per-period value). If there is no completed orbit it is `null`,
and `energy_margin_over_span` returns the balance over the whole analysis span without converting it to a per-period value. The orbit balance verdict in this case is Warning,
and the period's balance is appended to the verdict text. If there are completed orbits, `energy_margin_over_span` is `null`.
The marker for an insufficient span, `span_fallback = orbit_mean_over_span`, is still returned.
The KPI's power balance uses the average power (`orbit_average_balance`, which does not include battery efficiency), which is a different quantity.

There are three ways of operating in the power balance. The case fields (`max_dod`, `orbit_average_balance`, `orbits`, `series` and so on)
all remain the values for operating **continuously over the whole analysis span**. Which operation the verdicts (`dod`, `energy_balance`, `depleted` in `checks`)
were evaluated under is written in the case's `evaluation`.

- **Continuous** (`continuous`): a mode with no maximum duration, or a constant load. Even with a maximum duration, if there is no base mode it is
  `no_base_mode`, and if the mode itself is the base mode it is `base_mode`; both are judged as continuous.
- **Maximum duration** (`max_duration`): if the mode has `max_duration`, the base mode (`analysis.power.base_mode`,
  or if absent the mode of the first segment of `[[sequence]]`) is run continuously, and on top of that this mode is run once for the maximum duration.
  Where the window starts follows the mode's timing (`when`, `start`; see "Timing" below). With no timing, the start is shifted per sample within one orbit, and the start whose
  minimum SOC after the window is lowest is taken as the worst. The one orbit that is shifted is the orbit starting
  "period + maximum duration + period" before the end of the analysis span (it approaches steady state before, and one orbit of recovery is observed after; if that is not enough, the start of the span).
  The verdict uses the DoD **after the window starts** (`max_dod_from_start`) and a battery that runs empty after the window starts (`depleted`).
  The initial transient of the analysis (the base mode alone, starting from `initial_soc`) is not part of this verdict; it is judged by the base mode's own continuous case.
  The result is the case's `by_max_duration`: `timing` (how the start was decided: `fixed`, `windowed` or `unspecified`), `max_dod_from_start` (used for the verdict),
  `max_dod` (from the minimum SOC over the whole analysis span, including the initial transient; reference),
  `best_max_dod` (the best start, after the window), `base_max_dod` (the base mode only), `worst_start`, `worst_start_in_orbit`,
  `eclipse_overlap`, and `orbit_average_balance` and `energy_margin_per_orbit` (one orbit from the window's rise; when inserted once per orbit).
  The battery integration splits at the window’s start and end. Inside the window it uses the load and generation under that mode’s attitude law. The full window must fit inside the span. With no eligible start, `by_max_duration` is absent and the `dod` and `energy_balance` checks warn.
- **Mode sequence** (`sequence`): the sequence in use (see "Named sequences" below; `[[sequence]]` in the old form) is repeated to cover the analysis span, and the integration uses the load of the mode of the segment into which the remainder falls
  after dividing the elapsed time from the start of the sequence (the start of the analysis, or the sequence's anchor) by one period (sunlit and eclipse, and eclipse overrides, are evaluated as in `mode_load`) and the generation under the attitude law. The result is the output's
  `sequence.balance` (the same shape as a case; `load_sunlit` and `load_eclipse` are averages over the samples that use the sunlit and the eclipse load), which holds the
  DoD, minimum SOC, per-orbit balance (`orbits`) and verdicts over the whole operation, plus `name` (the sequence used; none for the old unnamed form), `cycle` and `origin` (the start time of the sequence). If there is no sequence, `sequence = null`.

Duty (the time fraction of a state) is turned into an average power consumption and applied as a constant in every operation (the time distribution within an orbit is not handled). If a mode used
has duty, it is indicated by `duty = averaged` on the case and the sequence. The KPI's maximum DoD and orbit-average balance (worst) are chosen from the values of the operation used for each case's verdict
(`by_max_duration` if present) and the sequence's values. Sequence panel generation and joint angles follow the mode selected at each sample. A segment shorter than the step can be missed, so it triggers `sequence_resolution`.

```toml
# analysis/power.toml (sequence and base mode)
base_mode = "NOMINAL"   # if omitted, the mode of the first segment of the sequence

[[sequence]]            # the old form: an unnamed sequence, read as the sequence named `default`
mode     = "NOMINAL"
duration = { value = 76.0, unit = "min" }

[[sequence]]
mode     = "DOWNLINK"
duration = { value = 9.6, unit = "min" }
```

**When the eclipse load applies.** `analysis.power.eclipse_load_threshold` (0 to 1, default 0.5) is the illuminated fraction below which the power balance uses the eclipse load of a mode. `0` keeps the sunlit load through the penumbra and uses the eclipse load in the umbra only. It changes nothing but the load (see `docs/analyses/power.md`).

```toml
# analysis/power.toml
eclipse_load_threshold = 0.0   # eclipse load in the umbra only
```

**Named sequences.** Several sequences can be kept by name (for example nominal operation, an imaging day, a downlink burst) and one is used by the analyses.

```toml
# analysis/power.toml (named sequences)
active_sequence = "imaging_day"   # the one the analyses use

[sequences.imaging_day]
anchor = { from = "eclipse_exit", offset = { value = 5.0, unit = "min" } }   # optional

[[sequences.imaging_day.segments]]
mode     = "NOMINAL"
duration = { value = 76.0, unit = "min" }

[[sequences.imaging_day.segments]]
mode     = "MISSION"
duration = { value = 10.0, unit = "min" }
```

- The sequence in use is `analysis.power.active_sequence`; if absent, `default` (the old `[[sequence]]`, or `[sequences.default]`), and if there is no such sequence, the first by name.
  A name that does not exist is a check error (another sequence is never used silently). The sequence is chosen per analysis setting, not per analysis case.
- The old form is still read as is (backward compatible) and is not rewritten by `fune fmt`. It cannot be written together with `[sequences.default]` (check error).
  Writing `default` with `fune sequence set default …` migrates it to `[sequences.default]` and removes `[[sequence]]`.
- `anchor` puts the start of the sequence at an eclipse event: `from` is `eclipse_exit` (sunlit again after an eclipse) or `eclipse_entry`, and `offset` (a time; negative means before; default 0). An eclipse is a drop of the sunlit fraction below 1 in the time series, so for a Moon orbit it includes the Earth's shadow (a lunar eclipse), which can last for hours.
  The sequence starts at the first such event in the analysis span and repeats with its period (the sample step rounds the event). Without `anchor` it starts at the start of the analysis.
  If the event does not occur in the span (for example no eclipse), the sequence starts at the start of the span and the sequence's `checks` carry a warning (`sequence_anchor`).
- The CLI and the GUI edit them with Ops: `SetSequence` (writes one named sequence in full; `fune sequence set <name> --segments "NOMINAL=76 min,MISSION=10 min" --anchor eclipse_exit --offset "5 min"`),
  `RemoveSequence` (`fune sequence rm`; also unsets `active_sequence` if it was the one removed), and `SetSetting` of `analysis.power.active_sequence`. The GUI's mode page lists the sequences and picks the one in use.
  Editing the segments in the GUI is not available yet (use the CLI).

**Timing of the longest-duration evaluation.** A mode with `max_duration` can say when it is used (`modes/<ID>.toml`):

```toml
max_duration = { value = 10.0, unit = "min" }
when  = "sunlit"                                                  # sunlit | eclipse | any (default)
start = { from = "eclipse_exit", offset = { value = 5.0, unit = "min" } }   # optional
```

- With `start`, the mode is evaluated only at that start (the first sample at or after the event time + offset, within the swept orbit): `by_max_duration.timing = fixed`.
- With only `when = sunlit | eclipse`, the start is shifted only over starts whose whole window lies inside that period: `timing = windowed`.
- With neither (`when = any` is the same as not writing it), today's search over every sample of one orbit is used and the verdict says so: `timing = unspecified`
  (the verdict sentence reads "worst start within the orbit; timing unspecified").
- If the timing cannot be honoured (the event does not occur in the swept orbit, or the window does not fit in any allowed window), the search falls back to the whole orbit and
  a `timing` warning is added to the case's `checks`. A fixed start that is outside the mode's own `when` also warns. `when`/`start` on a mode with no `max_duration` is a check warning (`mode.timing_unused`).
- `fune mode timing <mode> --when sunlit --start eclipse_exit --offset "5 min"` (no flags removes it; `SetModeTiming`). Dimension and spelling are checked like other settings.

Attitude laws are about the central body unless they name a body: `nadir_pointing` points `axis` at the central body (the generic meaning, whatever the body), `body_pointing` points `axis` at the body `target` (for example the Earth from a lunar orbit) and `inertial` fixes the attitude.
The keys of `[law.<mode>]` are `law`, `target` (`body_pointing`), `axis`, `secondary` (`along_track` for `nadir_pointing`), `secondary_reference` (`sun`, `orbit_normal`, `velocity` or `body`), `secondary_target` (the body when the reference is `body`) and `orientation` (`inertial`); bodies use the names of the orbit's `central`. Without `secondary_reference` each law keeps its original reference (the orbit normal for `sun_pointing`, the velocity for `nadir_pointing` and `body_pointing`), so existing files do not change. Misplaced keys (including axes and a rotation the law does not read: `along_track` outside `nadir_pointing`, `secondary` for `nadir_pointing`, `axis` for `inertial`, `orientation` for the other laws) and a reference at the same body as the primary axis are `setting.law_key` warnings, and a missing `target` is a missing input. See `docs/analyses/aocs.md`.
With the Sun as the central body, `sun_pointing` and `nadir_pointing` therefore point the same way (toward the Sun), and `nadir_body` of the thermal image's orbit data is the Sun direction as well.

When an analysis case specifies a `mode`, that mode's `[law.<mode>]` is required, and the attitude law of a different mode is not substituted.
If no mode is specified, an attitude law is used only when there is exactly one. With none or several, the analysis stops with a missing input.

### 5.2 Thermal analysis conditions

`thermal.transient` selects its environment condition with the analysis case's `thermal_case`. If omitted, it uses the thermal condition when there is exactly one,
and when there are several it reports the analysis case's `thermal_case` as a missing input. A selected ID that does not exist is also a missing input.
If no analysis case is selected at all, it reports `analysis.thermal.case`. It also stops when there are zero conditions.
`thermal.steady` still analyzes all thermal conditions.
For both analyses, the case's β is overridden only when the thermal condition has `beta`; if omitted, the case's β is kept.
Heat input on the outer surface consists of the Sun, the central body's albedo and the central body's infrared emission, and view factors are found from the central body's radius (`illumination::body_view_factor`).
**Shadowing (#424).** The **direct solar** input of an outer surface is multiplied by that surface's lit fraction (§5.9) for the Sun direction at that time: the shadows of the other parts' boxes (the surface is its part's box; a part with no box or no matching face is unshadowed and listed in `shadowing.unshadowed`). The central body's **albedo and infrared are not shadowed**: they are extended sources filling a large part of the sky, and a box blocks a small part of that view, so they keep the view factor only (but see covered faces below).
A part mounted on the surface's part (a sun sensor on a panel) that **has no thermal surface of its own** is part of the surface and does not remove the light under it; only a shadow that reaches beyond its footprint counts (`Footprint::Credited`, §5.9). A mounted part that **has a surface of its own** (a cell on a panel: its own area, normal and α/ε in the same analysis) is not part of its owner's surface: it covers or blocks the owner's face under it like any other part (below) and shades it, so each area is counted once (#472). A part that is not a thermal surface itself takes the light away from what it covers without absorbing it: give it an area, a normal and α/ε if its own heating matters. It is on by default when parts have sizes; `analysis.thermal.shadowing = false` restores the previous numbers exactly (shadows and covered faces go away together, and the `shadowing` output with them). The Sun direction is the sample's (orbit average) or the case's fixed direction.
**Covered faces (#446).** An outer surface covered by another part does not exchange with the environment over the covered area. The covered part of a surface's box face is the union of the cross-sections of the other boxes that **touch or cross the face's plane** (within 0.1 mm, `SURFACE_TOLERANCE`) and rise above it, clipped to the face (`sat_analysis::structure::external_geometry::lit::covers`; a box below the plane such as the parent the part sits on, a box floating off the plane, or a neighbour flush in the same plane does not cover by contact). It is read in the configuration in effect (the boxes of `structure::boxes`).
**Facing parts that do not touch.** A part standing off the face (the folded paddle a few mm above the sun-facing cells) blocks the face's view of the environment without touching it. For every other box with a face that is **parallel** to the surface's box face (normals opposite, `cos ≥ 0.999`), in front of it by more than 0.1 mm, and overlapping it in projection, the blocked fraction is the view factor `F` from the face to that box face (`sat_astro::view_factor::rect_view_factor`, the exact point-to-rectangle form #389 uses; no new routine). `F` falls with distance: a plate of the same size at a distance equal to its side gives 0.1998, at a 1 mm gap about 1, at 100 m about 3e-5. Boxes in contact are not counted here (the contact rule only), parts mounted on the surface's part and internal parts (inside another box) are not counted, and the fractions of several facing boxes add and are clamped to 1 (stacked boxes are counted on top of each other, so the sum can be larger than the true blocked fraction; the listing `facing_by` stops once the nearest ones reach 1). **Inclined blockers are ignored** (a paddle standing perpendicular to a face has `F = 0` there), and the radiative exchange between the surface and the box in front of it is **not** added: the two are linked only by the conduction and radiation couplings the design writes (`[conductive]`, `[radiative]`, the enclosure for the body faces) or, when `[view_factors]` is on, by that model, which pairs faces of the structure's cavity and the parts inside it and does not treat two external surfaces outside the box as a pair.
The exposed fraction of a surface is `(1 − c)(1 − ΣF)` (`c` the contact-covered fraction; the product avoids subtracting the same area under a contact cover and a facing box twice). It acts on three terms: **albedo and planetary infrared** are multiplied by it, and so is the **emission to space** `ε σ A` of the surface (the node's space coefficient, `Surface::exposed`). **Direct solar** has the covered area added to the dark area (it is dark already, since the covering box rises above the face: the shadow of the box contains its own footprint, so nothing is counted twice); a facing box that does not touch shades the face by the ordinary shadow rule.
Parts mounted on the surface's part (the chain of `mount` contains it) that have **no surface of their own** are never covers or facing blockers: the surface's area and optics already include them. A mounted part **with** a surface of its own is a cover (in contact: the cross-section on the face's plane) or a facing blocker (standing off: the view factor) by the same rules, and its shadow darkens the owner (#472). So the demo keeps writing a panel's area as the whole face and the cell as a surface of its own, and the panel exchanges with the environment (albedo, planet infrared, emission to space) only over the area the cell does not take, and absorbs direct sun only where the cell does not shade it; the cell exchanges over its own area. Whether a part "has a surface of its own" is the same decision `lost` uses (it is in the analysis's surface list). The panel's area must still be written as the whole face: if it were written net of the cells, the cells would be subtracted twice.
**Per cell (#456).** For a subdivided plate (§ "Temperature distribution inside a plate") the covered fraction, the facing view factors and the open fraction `(1 − covered)(1 − ΣF)` are evaluated on each cell rectangle of the plate's two big faces, not on the whole face: a part covering half of the plate stops the exchange of those cells with the environment, and the cell's emission to space is reduced by its own open fraction (`Surface::exposed` per cell). The facing parts are chosen per face; the view factor of a cell to a facing part is the same `rect_view_factor` applied to the cell rectangle, and the sum is capped at 1 per cell (so, with several stacked facing parts, the area-weighted cell sum can be below the capped whole-face value). For a part standing off the face by a gap much smaller than the face (a cell 0.45 mm above its panel), the cell-wise view factors are more accurate than the whole-face one (the quadrature samples 10 × 10 points per rectangle, so the boundary layer of width `gap` is resolved better by 10 × 10 points per cell): in the demo's `PANEL_PY` (100 mm × 366 mm, 0.45 mm below the solar panel mounted on it) the whole-face value was 0.9978 and the mean of the 8 × 8 cells 0.9945, against the closed form 0.9943 for two equal 100 mm × 366 mm rectangles 0.45 mm apart (Howell C-11); the open fraction of such a face therefore rises (0.0021 to 0.0051) when the plate is subdivided, a change of the numerical error, not of the model.
The same switch controls it: with `analysis.thermal.shadowing = false` nothing is covered or facing and the numbers are the old ones.
`thermal.steady` (per case) and `thermal.transient` carry `shadowing` (minimum and mean lit fraction of each surface over the sunlit samples) only when shadows were applied; each surface also gives `covered_area`, `covered` (the fraction) and `covered_by` (the parts touching it), `facing` and `facing_by` (the blocked fraction and parts in front of it) and `exposed`, and `coverers` lists all the covering and facing parts.
The default albedo and infrared emission are per body (`sat_analysis::thermal::planet`; the albedo itself is `CentralBody::default_albedo`, which the power analyses' optional albedo, §5.5, uses too):

| Body | Albedo | Infrared emission |
|---|---|---|
| Earth | 0.30 | uniform 237 W/m² |
| Moon | 0.12 | varies with the solar zenith angle θ at the subsatellite point: dayside `(1 − A)·S·cos θ` (subsatellite point ≈ 390 K), nightside `0.95 σ (100 K)⁴ ≈ 5.4 W/m²` |
| Sun | 0 | 0 (only direct sunlight; the written `albedo`, `planet_ir` and `preset` are not used) |
| Others | none (write `albedo` and `planet_ir` in the environment condition; if absent, projection reports a missing input) | |

The environment condition's `planet_ir` overrides the central body's uniform infrared emission (written for the Moon, it is used in place of the local-time model).
The old name `earth_ir` is also read as the same value and produces a `toml.renamed_key` warning (`fune fmt` rewrites it to `planet_ir`; §10.2 item 9).
`body` is not used as a name because it is confused with the spacecraft body.
If the solar flux is not written, it is found from the Sun distance at each time with `illumination::solar_flux_w_m2` (`SOLAR_CONSTANT·(1 AU/d)²`).
The preset solar flux (perihelion and aphelion at 1 AU) is used only for Earth and the Moon, and the preset albedo and infrared (representative LEO values) only for Earth,
so if you write a preset for any other body you must also write `solar_flux` (otherwise a missing input). The values used are in the output's `environment`
(for the Moon `planet_ir` is null, and the nightside value is `night_ir`). Albedo and infrared received from the Moon while orbiting Earth are not handled (a few tens of thousandths of Earth's or less).
With the Sun as the central body (an interplanetary cruise) the albedo and the planet infrared are 0 and there is no eclipse: only direct sunlight heats the outer surfaces.
Any written `albedo`, `planet_ir` and `preset` are not used (the preset values describe an Earth orbit), the solar flux is found from the Sun distance at each time
(or a written `solar_flux` is used as it is, for a worst-case flux), and a fixed-orientation steady case (`Fixed`) needs `solar_flux` (there is no conventional distance). The values used appear in the output's `environment`
(`albedo` 0, `planet_ir` 0, `solar_flux` null = from the distance). `thermal.steady` averages over one orbit (or is the steady state at the distance of a Sun-distance case, §1.1 "Heliocentric cruise"),
and `thermal.transient` runs `orbits` orbits (the case's `orbits`, else `analysis.thermal.orbits`, else one). The orbit display frame (`orbit_plane`, below) has no Sun side in this case.

#### Temperature ranges (three kinds) and verdicts

A part has three kinds of temperature range, and the thermal analysis judges each kind separately (the keys are `range_high:<node>:<kind>` and `range_low:<node>:<kind>`, one per side, and a node's range is the intersection of the parts' ranges for each kind.
In cases with a mode, the parts to which a range applies are chosen by power state; see the table below).

| Kind | Attribute | Meaning |
|---|---|---|
| `storage` | `temp_survival` | The range that does no damage even when powered off (non-operating) |
| `operating` | `temp_op` | The range in which function is maintained |
| `performance` | `temp_perf` | The range in which the specified performance is met |

Existing attributes are used as they are: `temp_op`, which was the only one judged until now, is assigned to "operating", and `temp_survival`, the non-operating range, to "storage"
(IDs are not changed, so existing designs can still be read. `temp_survival` is now also used for verdicts). The performance range is the new `temp_perf`.
Which range to judge against is chosen by the part's power state in the thermal case's mode (`[case.*] mode`; for transient analysis, the mode of the heating segment):

| Part's power in the mode | Ranges applied |
|---|---|
| Off (only the stopped state `off`) | storage only |
| On (only states other than `off`) | operating and performance |
| Both (alternating between `off` and other states by duty, or a cold spare exists) | all three |
| Undetermined (a case with no mode, a part with no assignment in the mode (such as the structure), or count 0) | all three (as before) |

The way power states are read is the same as in the mode table: the count, spares and duty are counted with `sat_analysis::modes::counted_states`, and among the states
whose time fraction and count are positive, `off` is treated as off and any other as on (`modes::power_states` only). A warm spare is in its spare state, so it is on.
The range selection is `ThermalRangeKind::applies`, and a node's range is, for each kind, the intersection of the ranges of the parts to which that kind applies (`ThermalNode::ranges_in`).
A kind with no part to apply is not judged (for example, a node whose parts are all powered in the mode has no storage verdict). In transient analysis with several heating segments,
a range that applies in any segment is applied.

Each kind gets two verdicts, one for the upper side (`range_high:<node>:<kind>`, the predicted maximum plus the uncertainty against the upper limit) and one for the lower side (`range_low:<node>:<kind>`), so a KPI can look at only its own side (the maximum-temperature KPIs use the upper side and the minimum-temperature KPI the lower side; exceeding only the upper limit does not flag the minimum temperature). The nodes-in-range KPI counts one item per node and kind: the two sides are merged and the item's verdict is the worse of the two. The comparison's own `verdict` is the worse of the two sides. Parts excluded by power state are written in the verdict text ("… (operating range -25.0 °C to 60.0 °C.
Excluding GPS and STX, powered off in mode SAFE)") and are also returned in the comparison's `excluded` (part, mode, power `power_state`).
The verdict over all steady-state cases (`envelope`) looks, for each kind, only at the cases to which that range applied; for the lower side it uses the range and margin of the case with the smallest margin to the lower limit,
and for the upper side those of the case with the smallest margin to the upper limit (if the range does not vary between cases, this is the same as comparing the minimum and maximum over all cases with the range).
The predicted temperatures in the verdict text are the temperatures of those two cases.

#### Analysis margin and worst-case presets

```toml
# analysis/thermal.toml
[margin]
uncertainty  = { value = 5.0, unit = "K" }  # uncertainty of the predicted temperature (default 0 K)
warning_band = { value = 5.0, unit = "K" }  # warn within this width of a range edge (default 5 K)

[case.hot]
preset = "hot"        # hot / cold / safe_mode
mode   = "MISSION"
```

The verdict compares "predicted minimum − uncertainty" and "predicted maximum + uncertainty" with the range; outside it is a violation, and within `warning_band` of an edge it is a warning.
The output margins (`margin_low`, `margin_high`) are the values before subtracting the uncertainty, and the values used are returned in the output's `margin`. It is a temperature difference, so write it in K (degC is a check error).

A preset fills in the solar flux, albedo and central-body infrared (`planet_ir`) not written in the environment condition (written values take precedence; the values are in `sat_analysis::thermal::preset`).
`hot` is 1414 W/m², 0.35 and 258 W/m²; `cold` and `safe_mode` are 1322 W/m², 0.25 and 217 W/m². `safe_mode` is a cold environment,
meant to be combined with the safe-mode operating mode (`mode`) to see whether heaters alone can keep the spacecraft warm.

#### Thermal nodes

**One part is one node by default.** Every part that `[nodes]` does not list is a node named after the part ID; its heat capacity is `mass × count × specific_heat` of that part (`specific_heat` falls back to the attribute's default, 900 J/(kg·K)).
`[nodes]` is an optional override that lumps several parts into one node, and only the parts written there are lumped:
```toml
# analysis/thermal.toml
[nodes]                           # node -> parts lumped into it; every other part stays its own node
ELEC = ["OBC", "PCDU", "GPS"]     # one node of Σ mass × count × specific heat, one temperature
```
Nothing guesses a grouping (no "one node per panel"). The map from part to node is decided in one place (`fune_model::design::ThermalSettings::node_map`); the network, mounts, external surfaces, heat sources, heaters, the couplings and `[heat_node]`
all go through it. Node names and part IDs share one namespace, so the rules are:
- A part listed in `[nodes]` belongs to that node and has no node of its own; a part in two nodes is a check error (`thermal.node_overlap`).
- A `[nodes]` key that equals the ID of a part that `[nodes]` does not list (and the part's own list is not that key) is a check error (`thermal.node_name_clash`): the part would be a node of the same name. Rename the key or list the part.
  A key equal to the ID of a part in the key's own list is fine. A key equal to the ID of a part that is listed in another node is allowed but gives the check warning `thermal.node_shadows_part`: wherever a node name is written, that name means the node and not the part.
- A node needs a positive heat capacity. A part without `mass` (a required attribute of every component kind) is a missing input `<part>.mass`, exactly as for a listed part; a part without `specific_heat` uses the attribute's default;
  `count` multiplies the capacity. A part of zero mass that is not listed in `[nodes]` would be a node of zero capacity, so it is **lumped into the node of the part it is mounted on**: the mount chain is followed to the first part whose node has a positive capacity, and the part joins that node (its outer surface, mount couplings and dissipation go with it, so the heat flows are those of the same dissipation written on the parent; its own heat capacity is zero, so the node capacity does not change). `fune check` names every such part as the note `thermal.massless_lumped`. A zero-mass part with no such mount ancestor stays a missing input `<part>.mass` of the thermal analyses, and `fune check` reports it before any analysis runs as the warning `thermal.zero_capacity` on the part (or on `analysis.thermal.nodes.<NODE>` when every part of a lumped node has zero mass), only when the design has `analysis/thermal.toml`; give the part a mass or list it in `[nodes]` with a part that has one. (`count = 0` is read as 1, so it never makes a node of zero capacity.)
  There is no separate notion of an organisational or purely logical part: groups and assemblies are not parts, and every part is a physical component with a mass. A launcher or dispenser is not a satellite part and is not a node.
- Node names in `[conductive.*]`, `[radiative.*]`, `[heat_node]` and in the requirement check keys `range_high:<node>:<kind>`/`range_low:<node>:<kind>` are part IDs or `[nodes]` keys. Renaming a part that is a per-part node rewrites those names
  (couplings, `[heat_node]` values, check keys) and removing it is refused while a requirement check key names it. The analysis input marks per-part nodes with `per_part` (display only, so the GUI can tell "per part" from "lumped").
- The mount default couples nodes along the mount relations, one link per node pair that has mounts (parallel mounts add), so with one node per part the number of links is the number of mounts (the default radiative coupling is also one per such pair, not every pair of nodes).
  A part with no mount (the root) has no mount link of its own.

Adding a part that `[nodes]` leaves out changes the thermal result (its mass is now counted and it is coupled along its mount). For the demo this applies to the electric thruster and the propellant tank.

#### Temperature distribution inside a plate (subdividing a part)

A plate-like part (a panel) is one isothermal node by default, so the difference between its edge and its middle, or between a hot component's footprint and the far corner, does not show.
`[subdivide.<part>]` in `analysis/thermal.toml` splits one part into a grid of thermal cells (the choice belongs to the thermal analysis, not to the part):
```toml
# analysis/thermal.toml
[subdivide.PANEL_PX]    # integers: the number of cells along the plate's two in-plane axes
u = 3
v = 5
```
It is edited with the generic setting operation (`fune set analysis.thermal.subdivide.PANEL_PX.u 3`, `… .v 5`, `fune unset …`; CLI and HTTP write the same bytes). A part is checked for: existing (`ref.part`), not lumped by `[nodes]` (`thermal.subdivide_lumped`),
1 to 8 cells per axis (`thermal.subdivide_cells`: the transient solver is explicit, so more cells make it take much smaller steps; see "Stiff networks"), and both `u` and `v` written (`thermal.subdivide_incomplete`, a warning while one is still missing).
Renaming the part renames the key. Whether the box is a plate is decided by the analysis from the resolved `size`: the thinnest side must be at most 1/4 of the next thinnest, otherwise the analysis stops with an input error naming the part.

- **Axes** (`sat_analysis::plate_grid`, shared with the coarse finite-element mesh). The plate's normal is the thinnest side of its box and the plate thickness is that side. The in-plane axes follow the normal cyclically: normal x → `u` = y, `v` = z; normal y → `u` = z, `v` = x; normal z → `u` = x, `v` = y.
  Cells are numbered `(i, j)` from 0 (`i` along `u`).
- **Cells are internal nodes** named `<PART>[i,j]` (for example `PANEL_PX[2,4]`) in the results, the time series and the `couplings.plates` report; each carries `cell = { part, i, j }`. **Everything you write keeps naming the part**: an explicit `[conductive.*]` or `[radiative.*]` pair,
  `[heat_node]`, `[surface.*]` and the requirement keys `range_high|range_low:<part>:<kind>`. Nothing stores a cell name, so renaming a part needs no migration.
- **In-plane conduction** between cells that share an edge: `G = k · t · (shared edge length) / (centre distance)`, with `k` the thermal conductivity of the part's `material` (`analysis.structure.material.<name>.thermal_conductivity`; a missing one is a missing input),
  `t` the thickness. For cells of `Δu × Δv`: `G_u = k t Δv/Δu` between neighbours along `u`, `G_v = k t Δu/Δv` along `v`. (A uniform grid: the shared edge is the other cell side and the centre distance is one cell side.)
- **Heat capacity** of a cell is the part's capacity times its area fraction (`1/(u·v)`). **Internal dissipation** on the part is distributed by cell area. **External heat** (solar, albedo, planet infrared, radiation to space) is distributed by cell area too, with the surface's coatings unchanged,
  **except what the other parts change on the face** (#456): the lit fraction (shadows, §5.2), the covered fraction and the share of the environment blocked by a facing part (§5.2 "Covered faces") are computed **per cell rectangle** of the plate's two faces (the faces normal to the plate's thin axis) with the same functions as for a whole face (`FaceOccluders::{lit_fractions_over, covered_fraction_in, facing_fraction_in}`, the rectangles from `structure::external_geometry::cells`).
  A plate half in shadow has its shaded cells at 0 W of direct solar input and its sunlit cells at the full value; a part covering half of the plate covers those cells, not half of every cell. The cells' sum equals the whole-face value for the lit and covered fractions (exact polygon areas, to rounding; tested). The edge faces of a plate (normals in the plate's plane) are not split into cells and keep the by-area distribution.
  The absorbed heat of each cell is in the steady output (`cases[].nodes[].absorbed` of the cell node `<PART>[i,j]`).
  A thermostat heater cannot be placed on a subdivided part (a thermostat senses one node): the analysis stops with an input error; put the heater on a part mounted on the plate.
- **Couplings to the part** are resolved first as for any node (explicit > enclosure > contact area > mount default, so the `couplings` list still names the part and its sources) and then distributed over the cells with the total preserved:
  explicit conduction and radiation, enclosure radiation and the radiation default by cell area (the radiation from `[view_factors]` is the exception, below); the conduction of a **mount** goes to the cells under the mounted part: the weight of a cell is its contact area with the other part's box
  (`OrientedBox::contact_area` applied to the cell's box, so a box on the face and a box against the edge both work), and when the boxes do not touch within the tolerance (0.1 mm) the weight is the overlap of the other box projected onto the plate with the cell.
  If neither can be determined (no box, no overlap) the coupling is spread by cell area and the other node is listed in `couplings.plates[].spread_by_area`. When both ends are subdivided plates the product of the area fractions is used.
- **Requirement keys** `range_high:<part>:<kind>` and `range_low:<part>:<kind>` evaluate the **hottest cell** (high side) and the **coldest cell** (low side) of the plate, the conservative reading, and the check text names the cell
  (`…, hottest cell PANEL_PX[2,4]`). The results still list every cell with its own verdict, and the KPIs (maximum and minimum temperature) include the cells.
- **Stiffness.** The solvers are unchanged and still explicit. `couplings.plates[]` reports each plate's thickness, the two in-plane conductances and the smallest cell time constant `C / ΣG` (the sum is over every conduction on the cell, in-plane and distributed). `thermal.transient` adds a warning check
  `plate_step:<part>` when that time constant is below 0.1 times the configured `time_step` (`PLATE_STEP_WARNING_FRACTION`); the message suggests fewer cells.
  The thickness cancels in the in-plane part: `τ = ρ c Δ² / (4 k)` for an interior square cell of side `Δ` (aluminium, `Δ` = 7 cm → about 18 s), and the conduction to a mounted part (a few W/K) shortens it further.

- **Per-cell view.** The analyses `thermal.steady` and `thermal.transient` can also return the temperature of every cell with the geometry to draw it (the analysis *detail*, the same mechanism as the mode shapes of `structure.modal_fem`). Ask for it explicitly; the default output does not contain it (about 8 KB for two plates of 15 and 16 cells and three cases):
  `fune analyze thermal.steady --json --detail`, or `POST /analyses/thermal.steady` with `{ "detail": true }` (the same for `thermal.transient`). The result then has a `detail` field of the type named by `detail_type` in `fune analyze ls --json` (`ThermalPlateTemperatures`); a design with no subdivided plate has no `detail` even when it is requested.
  `mesh` (`nodes`: grid vertices in the body frame in m, built from the plate's box pose and the shared `PlateGrid` and lying on the plate's mid-plane; `groups`: for each plate its part `id` and the vertex indices of its cells as quadrilaterals, counter-clockwise about the plate normal, in cell order `i · v + j`),
  `cells` (the same order as the quadrilaterals over all plates: the cell node ID and `cell = { part, i, j }`) and `fields`, each with a `quantity` and `temperature`, one value per entry of `cells`. For `thermal.steady` there is one field per case (`quantity` `steady`, with the case `case` and `label`), the solution of that case.
  For `thermal.transient` there are three fields: `min` and `max` over the run and `end` (the last sample of the run) per cell; the time history of a cell is not repeated, it stays in the output's `series` (key `<PART>[i,j]`).
  The GUI draws it in the row of the analysis on the Thermal page: every subdivided plate in its place, each cell in one colour of the same scale as the thermal image (the range is the lowest to the highest temperature over all fields shown, so switching the field does not change what a colour means), the plate IDs and
  the cell temperatures in a list beside the 3D view (pointing at a cell or a list entry shows its ID and temperature), and a selector for the case (steady) or min / max / end (transient).

Not modelled: a plate with an irregular outline or holes (cells are a uniform grid of the box), conduction through the thickness, a thermostat on a plate, and colouring the whole-spacecraft 3D thermal image per cell (it still colours whole parts by the hottest cell, `part_heat`; the per-cell view above is the way to see the field).

#### Heat dissipation

Heat dissipation is found by `sat_analysis::thermal::network::load` from the part's mode average. In order of priority:
1. If `heat_fraction` exists, heat dissipation = power consumption × `heat_fraction` (RF output is not considered; the override used so far),
2. otherwise, heat dissipation = power consumption − RF output (the per-state attribute `rf_output`; a state not written is 0).

The default value of 1 for `heat_fraction` was removed (a default would always act as an override and make RF output ineffective; if not written, a part with no RF output is all heat as before).
The link-budget transmit power `tx_power` has no states, so the per-state `rf_output` is written separately for heat dissipation.
The node that emits heat is by default the node the part belongs to, and writing `part = "node"` in `[heat_node]` places it on that node (every part is in a node, so every part with a power state is a heat source; `[heat_node]` moves it to another node).

#### Transient integration

`thermal.transient` integrates the node temperatures with the adaptive Dormand–Prince 8(5,3) method `sat_astro::ode::Dop853` (the workspace's only adaptive integrator; dense output).
The output samples stay at the timeline's sample times; the integrator takes whatever steps the error control asks for in between.

- **Tolerances.** The error of a step must stay within `abs_tol + rel_tol·|T|` per node (RMS over the nodes). The defaults belong to the analysis: `rel_tol = 1e-8` and `abs_tol = 1e-6 K` (`DEFAULT_REL_TOL`, `DEFAULT_ABS_TOL_K`).
  The inputs `rel_tol` and `abs_tol` override them; `max_step` is an optional upper bound on the integrator's step (there is no other step setting: the old stability estimate for the fixed-step RK4 is gone).
  The values used and the cost are returned in the output's `integration`: `smooth_segments`, `accepted_steps`, `rejected_steps`, `rhs_evaluations` and `events` (the heater switchings that stopped an integration).
- **Where the integration is split.** The right-hand side must be smooth inside one integration for the error control to work, so it is split at every sample time, at every change of the heat phase (mode), and at the eclipse boundaries
  (where the sunlit fraction leaves 1 or reaches 0; for the cylindrical shadow model the boundary is a jump, for the default conical model the penumbra begins and ends there with a kink).
  The timeline and season analysis share the geometric contact search. It refines contact brackets to 1 µs and adds samples for eclipses contained between base grid points.
- **External heat between samples (implemented: continuous evaluation).** The heat absorbed on the outer surfaces is evaluated inside the right-hand side at the integrator's own times, from the orbit, the Sun, the attitude law and the shadow at that time
  (`TimelineEvaluator::at`; Kepler and J2 are evaluated directly, a numerical propagator, including an element orbit with `propagator = "numerical"`, is integrated once on a grid of at most 1/100 of the period and interpolated with cubic Hermite polynomials, which agrees with a direct propagation within a metre).
  The incidence angle, the central-body view factor and illumination are evaluated between reporting samples. The reporting grid includes extra times around eclipse contacts
  (the old sample-and-hold evaluation held the value at the start of each sample interval). For cylindrical shadows, heat is evaluated just inside the segment ends (5 µs) to read the correct side of a jump.
  Other kinks of the input (for example a face turning away from the Sun, where its absorbed heat reaches 0 with a changed slope) are not located: the error control takes smaller steps there.
- **Heater switching by event location.** While a heater is on, the margin `off_above − T` of its node is watched, and while it is off `T − on_below`; the smallest margin of the active heaters is the event function. When it reaches 0 inside a step, the crossing time is found by bisection
  (`sat_astro::math::bisect`) on the step's dense output, the segment stops there, the heater switches and the integration continues. The temperature at a switching equals the set point within `1e-5 K`, so the node no longer leaves the band by one sub-step of drift,
  and the switching times, the duty, the longest on period and the last-orbit window use the exact times. After a switching the margin to the opposite set point is the band width, which is at least `0.001 K` (a narrower band is an input error),
  so a switching cannot repeat at the same time. Heaters whose thermostat is off in a phase are held off and do not stop the integration. A crossing that goes out and back inside one step is not seen (the band is wide compared with a step).
- **Orbit display frame (`orbit_plane`).** The output also carries what the GUI's "Thermal image" needs to show where the satellite is while a transient plays, for exactly the same sample times as `series.t`
  (`sat_astro::timeline::orbit_plane_track`, type `OrbitPlaneTrack`): the position projected into a fixed orbit-plane frame (`x`, `y` in metres), whether each sample is in eclipse (`eclipse`: the sunlit fraction is below `spec::SUNLIT_THRESHOLD`, decided by the analysis so the GUI does not judge it),
  the Sun direction `sun_dir_body` and the central-body direction `nadir_body` (unit vectors in the body frame) per sample, and once the central body's `body_radius`, the Sun's elevation above the orbit plane `sun_elevation`
  at the first sample (the beta-like angle) and the `shadow_half_width` of the band to draw. The frame is fixed from the first sample: z is the orbit normal (r × v), x is the Sun direction projected onto the orbit plane
  (the first position direction if the Sun is nearly along the normal), y = z × x, so the Sun is always on the +x side and the shadow on the −x side. The frame is not updated while the orbit plane precesses.
  With the Sun as the central body the Sun is at the origin, so there is no Sun side: x is the first position direction, `sun_elevation`, `body_radius` and `shadow_half_width` are 0 and no sample is in eclipse
  (a `body_radius` of 0 means there is no central body to draw, and the GUI draws no inset; the Sun arrow still uses `sun_dir_body`).
  The picture is a schematic: the shadow band is the cylindrical shadow (half-width = body radius) and the real eclipse is the per-sample `sunlit`. It does not change any temperature or check.
- **Stiff networks.** The method is explicit. A node with a very small heat capacity strongly coupled to a large one makes the step as small as the fast time constant, whatever the accuracy. A 12-node chain of alternating 0.09 J/K and 900 J/K nodes
  (G = 10 W/K) over five orbits takes about a million steps and 12 million evaluations of the right-hand side (about a minute in a debug build; see `stiff_chain_five_orbits_cost`). There is no implicit integrator: model such a node as part of its neighbour.
  With one node per part, small parts become small nodes. Measured on the demo with `[nodes]` removed (38 nodes, capacities 4.4 to 782 J/K, default 0.5 W/K per mount), `thermal.transient` over five orbits takes about 1100 steps and 15 000 evaluations (0.04 s in a release build), the same as with lumped nodes;
  the cost only grows when a part's capacity per unit of coupling approaches a second: a 0.05 g heater (0.045 J/K) and a 0.02 g heater in the same design raise it to about 100 000 steps and 1.3 million evaluations (2 s in a release build, 27 s in a debug build). Nothing is limited or warned for light parts; list a very light part in `[nodes]` with the part it is mounted on. Subdivided plates are the exception: their cell time constants are reported and warned about (see "Temperature distribution inside a plate").
- **Accuracy.** The penumbra of the conical shadow begins and ends with a `x^(3/2)`-like rise of the sunlit fraction, which the error estimate sees only partly; with orbits through the penumbra the global error is a few times the tolerance
  (about 1e-5 K at the defaults). Without a penumbra (cylindrical model, or no eclipse) the error is far below the tolerance.

#### Heaters

A heater part (`kind = "heater"`) with `setpoint = { min, max, unit = "degC" }` is a **thermostat-controlled heater** in both thermal analyses (`sat_analysis::thermal::network::{heater, heater_steady}`; the verdicts are `thermal::heater`).
It senses the temperature of its node (the node the part belongs to, or its `[heat_node]`, the same rule as heat dissipation) and heats the same node. `min` is the lower set point (on below it) and `max` the upper one (off above it);
in between the heater keeps its last state (hysteresis). When on, it dissipates its `power.on` (all of it becomes heat) times `count`.
A heater **with** a `setpoint` is passed to the analyses as a heater, **not** as a mode-average heat load, so it is never counted twice. A heater **without** a `setpoint` stays an ordinary part: its mode average power is its heat, as before.
At most one thermostat per node (a second one is an input error).

**Mode interaction.** The thermostat is active when the heater's state in the case's mode is anything other than `off` for part of the time (`on`, or `off` with an `on` duty: the way the demo writes it; `modes::power_states`).
It is disabled (0 W, never on) in a mode where the state is `off` and has no non-`off` duty. With no mode, or no assignment for the heater in the mode, it is active.
The `duty` in the mode is the *power side's* estimate and is not used by the thermal analyses while the thermostat is active (the thermostat decides the duty). In the transient analysis the mode is read per heat phase.

**Steady state** (`thermal.steady`). A thermostat has no single steady state inside its dead band, so the analysis defines it as: *the heater delivers the power P (0 ≤ P ≤ P_max) that holds its node at the lower set point.*
If the node is already at or above the lower set point without the heater, the heater is `off` (P = 0). If P_max is not enough, the heater is `saturated` (P = P_max) and the node settles below the lower set point.
Otherwise it is `regulating` and P is the heat the node would otherwise lose at the lower set point: for one node radiating to space, `P = ε σ A (T_set⁴ − T_space⁴) − Q_other`.
With several heaters the sets (off / regulating / saturated) are found by an active-set iteration until consistent: regulating nodes are fixed at their set point in the Newton solver and P is read from the node's heat balance; P < 0 moves a heater to off,
P > P_max to saturated, a saturated node above its set point or an off node below it to regulating. The result per case and heater is `state`, `power`, `capacity`, `duty_fraction = P / P_max`, `set_point` and `node_temperature`;
the node's `internal` heat includes the heater power. The check `heater:<part>` (worst case across cases) is a **violation if saturated** (capacity cannot hold the lower set point), a **warning if the duty is above 0.8** (`DEFAULT_HEATER_DUTY_WARNING`, overridable by `ThermalMarginPolicy.heater_duty_warning`, no setting yet), otherwise ok.

**Transient** (`thermal.transient`). Bang-bang with hysteresis for each heater, switching at the exact time the sensed node reaches a set point (event location; see "Transient integration"): the heater heat is constant between switchings,
and the node temperature at a switching equals the set point (within 1e-5 K), so it stays inside the band. The initial state is on below the lower set point, off above the upper one, and **off inside the band**. With `orbit_average_steady` the run starts from the steady state above
(regulating heaters start at their lower set point, using the first phase's modes).
Per heater the output has `duty_fraction` (on-time share of the run, including the start-up), `duty_fraction_last_orbit` (the last orbital period, or the whole run if shorter; used for the verdict), `mean_power`, `switchings` and `max_on_duration`,
and the series channel `heater:<part>` (W, the state at each sample time). The check `heater:<part>` is a **violation if saturated** (on for the whole last orbit and the node never reached the lower set point), a **warning if the last-orbit duty is above the threshold**, otherwise ok.

**Relation to the power side.** The electrical power analyses and budgets are unchanged: they read the heater's mode state (`on` = `power.on` all the time, `off` with an `on` duty = the weighted average). That is the conservative always-on value when the mode says `on`.
The thermal result's `mean_power` / steady `power` is what the thermostat actually needs, so the two can be compared; feeding the thermal duty back into the power budget is not done.
Limits: one thermostat per node; the redundancy of the heater only decides the power state in the mode (the heat is `power × count`); proportional or timed control, thermostat accuracy and the heater's own thermal mass are not modelled.

#### Surface materials

```toml
[coating.white_paint]
absorptivity = 0.2
emissivity   = 0.85

[surface.PANEL_PX]  # outer-surface part → surface material → area fraction (total 1)
white_paint = 0.86
black_paint = 0.14
```

A face's α/ε is the area-fraction-weighted sum (one face is one isothermal node, so both absorption and emission are linear in area). A part with `[surface.<part>]` written does not use the part's
`absorptivity` and `emissivity`. A fraction total other than 1 or a missing α/ε is a check warning (so it can be written partway through entering them one by one), and the analysis stops with an input error.

#### Couplings between nodes
Conduction and radiation between nodes come from four places. For each node pair exactly one value is used, chosen in this order (`sat_analysis::thermal::network::couplings`):
1. **Explicit** (`[conductive.*]`, `[radiative.*]`): replaces the value of that pair from the sources below (0 isolates the pair).
2. **Enclosure** (`[enclosure]`, radiation only, between the six faces of the box): replaces the value of the face-to-face pairs.
3. **View factors** (`[view_factors]`, radiation only, between the inner faces of the structure box and the parts inside it): replaces the mount default of every node pair it gives a value to (the paragraph "Radiation from view factors" below).
4. **Mount default** (`contact_conductance` and `radiative_coupling`): one conductive link per node pair that has mounts (`contact_conductance` × the number of mounts between the pair) and, if `radiative_coupling` is written, one radiative link per such pair.
   If `contact_conductance_per_area` is also written, the conduction of each mount is taken from the geometry instead (the next paragraph).
**Conduction from the contact area.** Writing `contact_conductance_per_area` (a heat-transfer coefficient `h`, `W/(m²·K)`, edited with `fune set analysis.thermal.contact_conductance_per_area "300 W/(m^2*K)"`)
makes each mount's conductance `h × A_contact` instead of the fixed `contact_conductance`. `A_contact` is the area where the two parts' boxes touch (`OrientedBox::contact_area` in `sat_analysis::structure::interference::obb`;
the same boxes as `structure.interference`). A face of one box and a face of the other **touch** when their outward normals point in opposite directions (negative dot product) and all four corners of the other face
lie within the distance tolerance of the first face's plane (0.1 mm, the default of `structure.interference`; this also bounds the tilt between the faces, about `tolerance / width`). The contact area is the area of the intersection of the two face rectangles projected on that plane
(the larger one if several face pairs touch). A mount whose contact cannot be determined — a part without a usable `size`, boxes that do not touch (a gap above the tolerance, a deeper overlap does not count either, or faces that are not parallel), or a zero area —
**falls back to the fixed `contact_conductance`**, as if `contact_conductance_per_area` were not written. The fallbacks are listed in the output with the reason (`couplings.mount_contact.fallbacks`: `no_box` or `not_touching`).
Mounts between two different nodes add as before: a node pair's conductance is the sum over its mounts of `h × A_contact` or the fixed value. Mounts inside one node contribute nothing. The setting does not change radiation (`radiative_coupling` and `[enclosure]` stay as they are);
radiation between internal parts comes from `[view_factors]` instead. Without `contact_conductance_per_area` nothing changes: the setting is off and the output has no `mount_contact` or `from_contact` fields.
```toml
# analysis/thermal.toml
contact_conductance_per_area = { value = 300.0, unit = "W/(m^2*K)" }   # optional: conduction of each mount from the contact area
[conductive.BAT]                              # node A -> node B -> conductance (the pair is unordered)
PANEL_MZ = { value = 0.8, unit = "W/K" }
[radiative.PANEL_PX]                          # node A -> node B -> effective radiative exchange area ε_eff·A·F
PANEL_MX = { value = 0.02, unit = "m^2" }
[enclosure]                                   # present with emissivity = the enclosure model is on
emissivity = 0.85                             # inner emissivity of the six faces (above 0, at most 1)
[view_factors]                                # present with emissivity = radiation between internal parts from view factors is on
emissivity = 0.8                              # emissivity of every internal face (above 0, at most 1)
```
A pair is written once, in either order; writing `A`→`B` and `B`→`A` is a check error (`thermal.coupling_duplicate`), as are a pair of the same node (`thermal.coupling_self`),
a node that is neither a part ID nor a `[nodes]` key (`ref.thermal_node`) and a negative value (`setting.range`). The dimension is checked against the setting-dimension table (`THERMAL_CONDUCTIVE`: W/K, `THERMAL_RADIATIVE`: m²).
Because a pair is a path (`analysis.thermal.conductive.BAT.PANEL_MZ`), it is edited with the generic setting operation (`fune set analysis.thermal.conductive.BAT.PANEL_MZ "0.8 W/K"`, `fune unset …`),
the same on the CLI and over HTTP; there is no separate operation. A `[nodes]` key cannot be renamed; renaming a part that is a per-part node rewrites the node name in these tables (see "Thermal nodes").
The surface materials are edited the same way: `fune set analysis.thermal.coating.white_paint.absorptivity 0.2`, `fune set analysis.thermal.surface.PANEL_PX.white_paint 0.7` and `fune unset analysis.thermal.coating.grey` (removing a table removes the whole coating or surface; a coating that a surface still lists is refused with `ref.coating`).
An unwritten absorptivity, emissivity or area fraction is read as a float (`fune set analysis.thermal.surface.PANEL_PY.grey 1` writes `1.0`; `ThermalSettings::field_shape`), a label as text, and a coupling as a quantity.
**The GUI's "Couplings and surfaces" tab** (Thermal page) lists every pair of `couplings` with its value in use, its source and, for `contact`, the contact area; typing a value writes the pair's explicit value, and "Withdraw" removes it so the pair falls back to its default source; a pair with no value yet is added from the node list. Below, the outer surfaces (fractions per coating, or the part's own α/ε) and the coatings (label, α, ε) are edited the same way.
The edits collect in a draft: `POST /ops/from_command` with `command: "thermal_set"` (`ThermalSetText`; `fune_service::edit::thermal_set_ops`) turns the changed cells into the same `SetSetting` Ops as the `fune set|unset` commands above (the CLI needs no separate command; the parity test `parity_thermal_tables` compares the files). The table and the node temperatures (`ThermalTablesView.temperatures`, the minimum and maximum over all cases of `thermal.steady`) are asked with the draft Ops applied in memory (`POST /thermal/tables`, `fune_service::thermal_tables`), so the save bar shows how the temperatures change before the edit is written. Checks that refuse the edit (`thermal.coupling_duplicate`, `thermal.coupling_self`, `ref.thermal_node`, `ref.coating`, dimension errors) appear in the save bar and block saving.
**Enclosure model.** The box is the root part's `size` (the one part without a mount; its frame is the body frame, a root turned by a multiple of 90° gives the permuted extents, §5.3; for the position check below the box is centred on the root's box centre in the configuration in effect), and its six inner faces are matched to nodes through the outer surfaces:
for each face (±X, ±Y, ±Z) the node of the outer surface whose normal points that way (within about 2.6°) and whose area is within 5 % of the face area. **If these candidates name exactly one node, that node is taken** (as before, wherever the part's box is, or if it has none).
**Only when several nodes are candidates is the position used** (#446): the candidates are narrowed to those that lie on the face. A surface lies on a face when the outward face of its part's box (`fune_projection::structure::boxes`, so the configuration in effect is followed; the box is centred on the root's box centre) is within 5 % of the box's shortest side of the face's plane
(a panel's thickness and the cells on it are allowed; the 5 % is `FACE_PLANE_TOLERANCE` in `thermal::network::enclosure_faces`, the single home of this judgement) and overlaps the face by at least half of the face's area (`BoxFace::contact_area`). Area and direction alone cannot tell a plate standing outside the body (a deployed paddle's back, or a folded paddle floating above a face) from a body face of the same size, so such a plate is dropped when it competes with a panel.
A candidate whose part has no box cannot be placed and stays a candidate; an input with no boxes at all is not narrowed. Designs that matched before therefore match exactly as before. If any of the six faces
is not found or ambiguous, two faces share a node, or the box size is not known, the model is **not applied**: it is not an error, the mount defaults stay, and the reason is returned in the output's `couplings.enclosure.note` (`applied: false`).
When it is applied, all 15 face-to-face pairs use the enclosure value (so the mount default `radiative_coupling` is not added on top of it). Pairs that involve a component node (not a face) keep the mount default or the explicit value.
The faces are diffuse gray surfaces with a common inner emissivity ε. The view factors come from closed-form catalog formulas (`sat_astro::view_factor`): two identical, directly opposed parallel rectangles (Howell, *A Catalog of Radiation
Heat Transfer Configuration Factors*, C-11) and two perpendicular rectangles sharing an edge (C-14; the same formulas are in Incropera). A cube gives 0.19982 (opposite) and 0.20004 (adjacent), and each row sums to 1.
With the areas `A_i` of the box faces and `ρ = 1 − ε`, the Gebhart factors `B_ij` (the fraction of the energy emitted by face i that is finally absorbed by face j, including reflections) solve
`B_ij = F_ij ε_j + Σ_k F_ik ρ_k B_kj` (`sat_analysis::thermal::enclosure`, with `sat_astro::math::solve_dense`), and the exchange area of the pair is `ε_i A_i B_ij` (it equals `ε_j A_j B_ji`).
The heat flow from face i to face j is `σ ε_i A_i B_ij (T_i⁴ − T_j⁴)`. For two parallel plates this approaches `A / (1/ε₁ + 1/ε₂ − 1)`.
Assumptions: the six faces are the only surfaces of the enclosure, and **blockage of the face-to-face views by components inside is ignored**. Components inside are not part of the enclosure model in this version;
their coupling stays the mount default or the explicit value. The wall thickness is ignored (the box is the outer size).
**Radiation from view factors.** Writing `[view_factors] emissivity` (`fune set analysis.thermal.view_factors.emissivity 0.8`; the value is a plain number, above 0 and at most 1) replaces the fixed `radiative_coupling` between internal parts with a value computed from the part boxes (the same boxes as `structure.interference`, in the configuration in effect). Without it nothing changes: no `view_factors` field appears in the output and the other values are untouched.
It is the radiation half of stage 2 of #389; the conduction half is `contact_conductance_per_area`.
- **What takes part** (`sat_analysis::structure::cavity_views`). A part whose box lies wholly inside another part's box (the rule of `structure.external_geometry`: all eight corners within 0.1 mm of the container, the lowest-numbered container if several) is an *internal part*, and the container is a *hollow shell* whose six faces are the cavity wall, seen from the inside (the normal is reversed; the wall thickness is ignored).
  Each cavity (one per container) has the six inner wall faces and the six outward faces of every internal part. **A part that is not inside a container does not take part**: it has no faces in the cavity and does not block any view (the outer panels, a deployed paddle, parts on the outside; they appear in `couplings.view_factors.outside`). A design in which no part lies inside another's box has no cavity: the model is **not applied** (`applied: false`, with the reason in `note`) and nothing is guessed.
- **View factor of a face pair.** Two faces of one cavity that can see each other (each has a corner in front of the other's plane) get the view factor `F_ij = (1/A_i) ∬ cosθ_i cosθ_j / (π r²) V dA_i dA_j` of diffuse Lambert surfaces (`sat_astro::view_factor::rect`, the only numerical rectangle-to-rectangle integration; the closed forms stay in `sat_astro::view_factor`).
  For each point `p` of face i, the factor to face j *without blocking* is exact (the Nusselt contour integral of the part of face j above the tangent plane at `p`, so faces a few millimetres apart need no special treatment). It is averaged over face i with a 10×10 Gauss–Legendre rule (`Quadrature::DEFAULT.source`).
  **Occlusion**: if another internal part's box (the two owners excluded, each box shrunk by up to 0.1 mm per side and at most half the half-width of each axis so grazing views pass and thin boxes retain a blocking interior; `OrientedBox::blocks_segment`) lies in the bounding box of the two faces, the exact value at `p` is multiplied by the visible share of face j: the kernel-weighted fraction of 6×6 Gauss–Legendre points on face j whose segment from `p` crosses no box.
- **Faces in contact are excluded.** A face pair for which `BoxFace::contact_area` is positive (opposite normals and all four corners within 0.1 mm of the other plane: the rule of `contact_conductance_per_area`, one function) is not integrated; two touching boxes conduct and their kernel would diverge. The number of excluded pairs is `couplings.view_factors.contact_pairs`.
  A part with `count` above 1 is one box (as in the other geometric analyses).
- **Effective exchange area of a face pair.** All faces have the same emissivity ε (`view_factors.emissivity`; a part's `emissivity` attribute is its *outer* surface and is not used). With `G_ij = A_i F_ij` and `ρ = 1 − ε` the pair exchanges `E_ij = 1 / (ρ/(ε A_i) + 1/G_ij + ρ/(ε A_j))`
  (the two-surface radiation network of Oppenheim: two grey diffuse surfaces that see only each other). For two equal faces with `F = 1` this is `A / (1/ε₁ + 1/ε₂ − 1)`, and for two surfaces enclosing each other it equals the Gebhart exchange area of the enclosure model (`ε₁A₁B₁₂`; a test compares them). Reflection through third faces is not counted, which is why the full Gebhart system of `[enclosure]` is not used here: the cavity is not closed (contact pairs are left out, boxes may overlap), and the missing reflections are small for a high ε.
- **From faces to node pairs.** The value of a node pair is the sum of `E_ij` over the face pairs between parts of the two nodes (parts of one node exchange nothing with each other). Every node pair that has at least one facing face pair gets a value and its source is `view_factor`:
  the value replaces the mount default of the pair (`radiative_coupling`), and a pair whose views are all blocked gets 0 (it is isolated radiatively, and counted in `blocked_node_pairs`). A pair with no facing face pair (only contact, or a part outside every cavity) keeps the lower-priority value. The enclosure and explicit values replace the view-factor value of their pairs.
  With plate subdivision (`[subdivide]`, #456) the value of the node pair is still the one resolved for the whole part (`E_ij` from the whole faces, identical to the design without subdivision, so the part-level numbers do not move); it is then distributed over the cells in proportion to the cell view factors:
  the plate's two big faces are cut into cell rectangles (`structure::external_geometry::cells`) and `structure::cavity_views` computes `A_c F_cc'` for every cell and the facing face (cell to cell when both ends are subdivided plates), with the same occlusion rules (`CavityViews::cell_pairs`).
  The cells' values sum to the whole-face value: unobstructed, to quadrature error (8e-10 relative for two parallel plates in a test); with occlusion the visibility is sampled, so the sum differs from the whole-face value by the sampling error (a few per cent at worst), which is why the whole-face value stays the total and the cell values only decide the shares (the shares add up to 1, so the total is conserved exactly).
  A face pair on a plate's edge face is distributed by cell area. An explicit or enclosure value that replaces the view-factor value of a pair is distributed by cell area as before.
- **Accuracy and the quality indicator.** Without blocking the integration reproduces the closed forms: two parallel unit squares at distance 1, `F = 0.1998…` (Howell C-11), and two perpendicular unit squares sharing an edge, `F = 0.2000…` (C-14), to rounding error (1e-14 and 3e-15); rectangles of different size, about 1e-5; 90 mm × 96 mm faces 2.5 mm apart (a gap of 1/36 of the width), 7e-4 relative;
  the six inner faces of a closed box sum to 1 (`Σ_j F_ij`) to rounding error, and `A_i F_ij = A_j F_ji` agrees to about 2e-5 (relative) when each direction is integrated on its own. With blocking, the value is sampled, accurate to a few per cent (the half-blocking plate gives exactly half by symmetry; a non-symmetric blocker agrees with the definition within 3 %).
  The output gives, per node, `residual = 1 − Σ_i A_i Σ_j F_ij / Σ_i A_i` over its faces in the cavity: 0 for a closed cavity, and larger by the share of its view that is not counted (contact pairs, views starting inside an overlapping box, sampling error). A node whose faces are mostly in contact with others has a residual near 1 and its radiation is not meaningful; look at `couplings.view_factors.nodes`.
- **Limits.** Boxes only (no cut-outs, cylinders or holes), grey diffuse surfaces, one emissivity for all faces, the wall is a thin shell, no interreflection through third faces, one level of nesting is handled per cavity, the cell shares of a subdivided plate are computed for its two big faces only, and an internal part that overlaps another box sees nothing from inside it. The matrix is computed once per analysis run, not per time step.
  Cost: face pairs grow with the square of the number of faces (about 100 faces for the demo's 15 internal parts); pairs that cannot face each other are dropped before integration and only the boxes near a pair are tested for blocking. The time spent is `couplings.view_factors.elapsed`.
Both thermal analyses return the couplings they used in `couplings`: for every pair the conductance (`conductive`) or exchange area (`radiative`) and its source (`mount`, `contact`, `explicit`, `enclosure` or `view_factor`; `contact` means at least one mount of the pair was taken from the contact area, and the pair's `from_contact` field gives the total contact area, the number of such mounts and `fixed_mounts`, the mounts of the same pair that used the fixed value instead),
and, when `[enclosure]` is written, the faces with their nodes and areas and the 6×6 view-factor matrix; when `[view_factors]` is written, the cavities, the parts left outside, the counts of faces, face pairs (found, in contact, blocked) and node pairs, the per-node residual and the time spent (`couplings.view_factors`; a `view_factor` pair has `from_view_factors` with the summed `A·F` and the number of face pairs); when `contact_conductance_per_area` is written, the number of mounts taken from the contact area and the fallback mounts with their reasons. The GUI shows these as the analysis's data tables.

#### Verification of the thermal analyses

Simple bodies whose answers are known in closed form are run through both `thermal.steady` and `thermal.transient`
(`crates/lib/analysis/tests/thermal_validation_*.rs`, public API only). Notation: α absorptivity, ε emissivity, S solar flux, σ Stefan–Boltzmann constant,
A_abs the area facing the Sun, A_rad the radiating area, C heat capacity, T_s the background temperature, τ = C / (4 ε σ A_rad T³). A face absorbs and radiates with its own area (the back of a plate is a separate face).

| Case | Closed form | Test |
|---|---|---|
| Plate, one face to the Sun | T⁴ = T_s⁴ + α S A_abs / (ε σ A_rad), steady and transient (converges after 30 τ) | `flat_plate_one_face_equilibrium` |
| Plate radiating from both faces | A_rad = 2 A_abs | `flat_plate_both_faces_radiate` |
| Cube, one face to the Sun | A_abs = a², A_rad = 6a² | `cube_one_face_to_the_sun` |
| Radiative cooling in deep space | 1/T³ = 1/T₀³ + 3 ε σ A t / C | `radiative_cooling_in_deep_space` |
| Small perturbation | decay e^(−t/τ) near equilibrium (linearised, within the nonlinear correction) | `small_perturbation_decays_with_linear_time_constant` |
| Nonlinear relaxation | C dT/dt = ε σ A (T_e⁴ − T⁴): atan x + ½ ln\|(1+x)/(1−x)\| grows linearly in t (x = T/T_e), from below and above T_e | `nonlinear_radiative_relaxation_matches_the_exact_solution` |
| White paint, black paint, MLI-like effective emissivity | T_eq ratio = ((α₁/ε₁)/(α₂/ε₂))^¼ | `surface_finish_ratios` |
| Mixed surface | area-weighted α and ε | `mixed_surface_equals_area_weighted_properties` |
| Conduction only | T_sink⁴ = Q / (ε σ A), T_hot − T_sink = Q / G | `conduction_only_steady_and_transient`, `conduction_to_a_fixed_temperature_node` |
| Two isolated masses | τ = C₁C₂ / (G (C₁ + C₂)), final temperature = heat-capacity-weighted mean | `isolated_masses_relax_to_the_energy_weighted_mean` |
| Radiation only | Q = σ E (T₁⁴ − T₂⁴) | `radiation_only_steady_and_transient`, `radiation_to_a_fixed_temperature_node` |
| Energy conservation | ∫(Q_in − Q_rad) dt = Σ C ΔT (the radiated heat is recomputed from the temperature series) | `transient_conserves_energy` |
| Orbit with eclipse | for the periodic transient, (⟨T⁴⟩ + C ΔT/(P ε σ A))^¼ equals the steady solution at the orbit-average input, whatever C is (ΔT is the temperature change over the last orbit) | `steady_matches_the_fourth_power_mean_of_the_periodic_transient` |
| Heater bang-bang | switching times τ ln 3, τ ln 1.5, τ ln 2 (first-order response between 270 K and 280 K), hence switchings, duty, longest on period and the power series | `bang_bang_period_duty_and_band_by_hand` |
| Convergence | halving the tolerance changes the result by less than the tolerance scale | `halving_the_tolerance_changes_the_result_by_less_than_the_tolerance`, `conical_shadow_converges_within_a_few_tolerances` |
| Eclipse boundary | a plate with ε ≈ 0 stops heating at the geometric entry (and resumes at the exit) of the cylindrical shadow; the time is read from the temperature change in one sample | `temperature_stops_rising_at_the_analytic_eclipse_entry_and_exit` |
| Sample-step independence | the same case with sample steps 10 s and 120 s gives the same temperatures and the same heater statistics | `results_do_not_depend_on_the_sample_step`, `heater_switching_does_not_depend_on_the_sample_step` |
| Nadir plate | absorbed = ε F q_IR A + α S ρ F A (at noon), F = (R/(R+h))² | `nadir_plate_planet_ir_and_albedo` |
| Heliocentric plate and cube (Sun as central body) | T_eq⁴ = α S₁ (AU/d)² A_abs / (ε σ A_rad), so T ∝ d^(-1/2) (0.5 / 1 / 2 AU; the 0.5 AU to 2 AU ratio is 2), steady and transient | `steady_plate_follows_the_inverse_square_root_of_distance`, `steady_cube_follows_the_inverse_square_root_of_distance`, `transient_plate_converges_to_the_distance_equilibrium` (`thermal_validation_heliocentric.rs`) |
| Heliocentric ellipse (0.7–1.5 AU) | orbit average: ⟨(a/r)²⟩ = 1/√(1−e²); transient follows T_eq(r(t)) quasi-statically | `steady_orbit_average_of_an_ellipse_uses_the_time_mean_of_inverse_square`, `transient_follows_the_equilibrium_along_an_ellipse` |

The tests use T_s = 0 unless stated (the default is 3 K, which is included in the formulas where used) and set the albedo and planet IR to 0 when only the Sun should act.
Tolerances of the closed-form comparisons (#297 with fixed-step RK4 and sample-and-hold, then #300): the deep-space cooling 1e-6 → 1e-8 K (observed 2e-10), the equilibrium after 30 τ 1e-6 → 1e-9 K (observed 1e-13),
the heater switching times, duty (1e-9) and longest on period (1e-5 s instead of 30 s), the energy balance 1e-5 → 1e-9 of ΔU on the sunlit case, and the periodic-orbit identity 0.1 K → 3e-4 K (sample step 1/4600 of the period so that the averaging window is exact).
`transient_stays_stable_when_equilibrium_is_hot` keeps a body that heats far above 400 K on a coarse sample step from diverging (the fixed-step RK4 once did); with adaptive steps it is a plain accuracy check (1 K → 1e-8 K).
`stiff_chain_with_capacity_ratio_1e4_is_solved` runs a stiff chain; the five-orbit cost is recorded by the ignored `stiff_chain_five_orbits_cost`.

### 5.3 Outer shape for attitude analysis

**Drag area** (#388 stage 3). `drag_area` in `[decay]`, if written, is used as it is (`used.area_source = given`). Otherwise the area is the **mean projected area over all directions of the union of the part boxes** (`used.area_source = body_boxes`): exactly the `mean_projected_area` that `structure.external_geometry` reports (one function, `ExternalGeometry::mean_projected_area`).
The part boxes are the input `body_boxes` (`fune_projection::structure::boxes`, so the configuration in effect is followed). A design with a single box and nothing else gets `(xy + yz + zx) / 2` as before; the deployed demo gets a larger area than its structure box alone. With no part that has a `size` (and no written area) the analysis reports a missing input.

**Aerodynamic and solar-pressure torque** (`aocs.rw_unloading`, #388 stage 4). The physical model is unchanged (force = coefficient × area along the flow, or away from the Sun, `τ = r × F`); only the area and the arm change. At every time sample the area is the exact projected area of the union of the part boxes along the flow (aerodynamic) or the Sun direction (solar pressure) in the body frame,
and the arm is the perpendicular part of the vector from the centre of mass (the mass properties) to the centroid of that projection (`ExternalGeometry::projected`; the same function as for the report and the drag area). A direction that repeats (the Sun direction of a sun-pointing law) is solved once.
`analysis.aocs.aero_area` / `srp_area` (an area) and `cp_offset_aero` / `cp_offset_srp` (a body-frame vector) replace the geometric value when they are written; each of area and arm is replaced on its own. The output `surfaces` says, for the aerodynamic and the solar-pressure surface, where the area and the centre of pressure came from (`written` or `geometry`)
and the range of the area and the arm over the time series. With a written area and a written centre of pressure no boxes are needed; otherwise a part with a `size` is required (a missing input if none). Cd and Cr remain `drag_coefficient` and `srp_coefficient`.
The aerodynamic area is no longer "the largest face of the structure box whatever the attitude": it is the area seen along the flow in the current attitude, so a design that relied on the old fixed value gets different torques (write `aero_area` to fix it).

The thermal enclosure and the launch-fit envelope fallback still use the root part: the part with `size` and no mount parent, if there is exactly one such part.
If there are several, the analysis stops with the candidate part IDs shown in the missing-input message, and does not choose by ID order. The handling of zero is as before.

A root's `[pose]` is its placement in the body frame (§7.1), but the remaining outline consumers (the launch-fit envelope fallback and the thermal enclosure) still read the box as "the root's `size`, centred on the body origin, aligned to the body axes".
So that a pose is never silently misread (`fune_projection::outline`):
- a root rotated by a multiple of 90° about the body axes gives the box extents permuted into the body axes (a quarter turn about z swaps the x and y extents), which is exact;
- a root with an offset from the body origin, or a rotation that is not a multiple of 90°, keeps its `size` as written and `fune check` warns `outline.root_pose` (the offset is ignored and the box is not turned by these consumers; mass properties, interference and the 3-D view do use the pose).
  The warning is given for the base, and for a configuration that overrides the outline root's pose. It appears only when exactly one part is the outline candidate. No numbers of a design whose root has no `[pose]` change.

### 5.4 Common analysis settings

The list of subsystems is held by `AnalysisSystem`, and returned in the same order in the API's `DefsView.systems`. The display name of `aocs` is "姿勢系" in Japanese and "AOCS" in English, and `payload` is "ミッション機器" in Japanese and "Payload" in English. Payload has no analyses and no settings yet. The old subsystem name `attitude` is not accepted.

Settings that belong to no subsystem are placed in `analysis/common.toml`. In the project's settings list, the scope is `analysis` and the system is null.
`default_case` is an analysis case ID string. It is used only for the target analyses in §5.1 and the upper-level attitude law of the power balance; if omitted, the no-case-selected handling is kept.
The CLI and the screen use the same `SetSetting`. Example: `fune setting set analysis.common.default_case hot_imaging`.

```toml
# analysis/common.toml
default_case = "hot_imaging"
```

### 5.4a Communication settings (`analysis/comm.toml`)

`stations` lists the ground stations to use, and each `[link.<name>]` is one link
(`direction` = `down` or `up`, `part` = the transceiver part, `band` = the band under `conditions/ground/<ID>.toml` `[link.<band>]`, plus losses and `ebn0_required`).

An optional `[band.<ID>]` table in `analysis/comm.toml` holds the band's `label` (text).
Links and stations that use the same band ID share its name. A missing or blank label displays the ID.
Set it with `fune set analysis.comm.band.<ID>.label "S band"` or edit it in the Communication Settings tab.
`fune check` warns if a labeled band has no performance settings at any ground station (`ref.band`).

The link budget is evaluated for every link × ground station pair whose station has that band.
The required link margin is a criterion, so it is held by a requirement (§7.9): `verify.analysis = "comm.link_budget"` with an `at_least` constraint and
`verify.check = "margin"` (every link and station), `"margin:<link>"` (that link at every station) or `"margin:<link>@<station>"` (one pair). The tightest one that covers a pair applies to that pair;
with none, the analysis default (3 dB) applies. `comm.data_throughput` uses the tightest margin of its downlink's stations. `ebn0_required` stays a link setting: it follows from the modulation and the BER, a design value.

- `data_rate` (optional, per link) is a positive data-rate quantity, for example `{ value = 64.0, unit = "kbit/s" }`.
  When omitted, downlinks use the transceiver’s `data_rate_down` and uplinks use `data_rate_up`. `fune check` validates the unit, dimension and value.
- `data_downlink` (optional) names the downlink whose rate counts toward the daily data volume (`comm.data_throughput`). If omitted, the first downlink by name is used.
  The other downlinks are not counted, and the analysis reports their names as a notice. `check` reports an error (`ref.link`) if the name is not a link and an error (`setting.link_direction`) if the link is not a downlink.
- `usable_pass_fraction` (optional, 0 to 1) is the fraction of a pass available for data transmission. The analysis defaults to 1.
- `initial_backlog` (optional, Information) is the data already queued when the simulation starts. The analysis defaults to zero.
  The `storage` check compares peak backlog with the tightest `at_most` requirement with `verify.budget = "data"`.
- `antenna` (optional, per link) is the part that carries the spacecraft antenna. Its `antenna_gain` attribute is used as the spacecraft-side gain of that link;
  if omitted, the transceiver's own `antenna_gain` is used. A part without `antenna_gain` is reported as a missing input that names the part. `check` reports an error (`ref.part`) if the part does not exist,
  and renaming the part rewrites `antenna` together with `part` (both come from the reference index `Design::references`).

```toml
# analysis/comm.toml
stations      = ["TOKYO_GS"]
data_downlink = "s_down"

[link.s_down]
direction = "down"
part      = "STX"
antenna   = "S_PATCH"
band      = "s_band"
```

Examples: `fune set analysis.comm.usable_pass_fraction 0.8` and `fune set analysis.comm.initial_backlog "250 MB"`.

A link cannot be built one field at a time with `fune set`, because a link without `direction`, `part` and `band` does not load. Links have their own Ops (all through Ops, so no file needs to be written by hand):

- `fune link add <name> --direction down|up --part <part> --band <band>` (Op `create_comm_link`; the GUI sends the typed text to `POST /ops/from_command` as `{ "command": "link_add", … }`)
  writes the required keys and accepts `--data-rate "64 kbit/s"` to include a rate (creating `analysis/comm.toml` if needed). Other fields are set with `fune set analysis.comm.link.<name>.<key> …`.
  The name follows the ID rules and must not collide with an existing link (a difference only in letter case collides). A missing part is refused by the final check (`ref.part`); a band that a listed station lacks is only a warning (`ref.band`).
- `fune link rename <name> <new>` (Op `rename_comm_link`) renames the table and rewrites `data_downlink` and the `verify.check` of requirements that name the link
  (`margin:<link>`, `margin:<link>@<station>`, `pfd:<link>`, `pfd:<link>@<station>`). The key format is the analysis's and is defined once in the `sat-checkkey` crate, which both the analyses (building keys) and `Verification::{check_names, check_with_renamed}` (reading and rewriting the names in a key) use.
  The reference index returns these as `Referent::Link` (`RefSite::{CommDataDownlink, RequirementCheck}`).
- `fune link rm <name>` (Op `remove_comm_link`) removes the table (and the `link` table when it was the last one), and clears `data_downlink` if it named the link.
  It is refused while a requirement's `verify.check` names the link; update or remove those requirements first.

#### Distance of a link (`comm.link_budget`)

The distance used for the link depends on the central body of `conditions.orbit` (`central`). The result says which model was used (`distance_model`).

- **`earth_orbit`** (Earth): the slant range from the station to the spacecraft. The link margin is judged at the longest distance (the station's `min_elevation`), and the shortest distance (zenith, equal to the altitude) is reported as `range_min`.
- **`station_to_body`** (Moon): the distance from the station to the spacecraft, from the same geometry as `comm.visibility` (the station on the rotating Earth, the geocentric position of the spacecraft from the Moon's ephemeris and the orbit around the Moon).
  Only the samples at which the spacecraft is visible count: the elevation is at or above the station's `min_elevation`, and the line of sight does not pass through the Moon (the same level as a pass). The margin is judged at the maximum of those distances, `range_min` is the minimum, and the epochs of both are reported. The span and the step are those of `earth_to_body` below, with the epoch of the orbit as the start.
  A station that never sees the spacecraft in the span has no such distance, and its link falls back to `earth_to_body` (the field `distance_model` shows it). This model needs the position of the station, so the projection hands it over only for orbits about another body.
- **`earth_to_body`** (a planet or the Sun, an orbit with no altitude, and the Moon when no station sees the spacecraft): the distance from Earth to the spacecraft, `|r_body(t) − r_earth(t) + r_spacecraft(t)|`, with the body position from the ephemeris (`sat_astro::ephem`) and the spacecraft position from the orbit around the body.
  It is evaluated over the mission duration (the requirement with `input = "mission_duration"`; one year when there is none; a planet's synodic period can be longer, so write the duration for Mars and beyond), or over the whole span of a one-off orbit (`transfer`, `state`), of the phase's orbit in effect for the case.
  The analysis case's `epoch` does not change it: the range is a worst case over the whole span. The extremes are the sample extremes at the usual step (`max(30 s, span / 200)`), so the margin is evaluated at a distance up to about 2·10⁻⁴ (relative) short of the true maximum for a heliocentric cruise (`orbit.geometry` reports the refined extremes).
  An orbit given by a state vector has no altitude, so a link about another body does not need one (`LinkBudgetLink.altitude` is optional; an Earth-orbit link without an altitude is an input error). Before, such a design reported "No links".
  The margin is judged at the **maximum** distance (`slant_range`); `range_min`, `range_min_epoch` and `range_max_epoch` report the minimum and the epochs of the extremes. Approximation: this distance is measured to Earth's centre, not to the station (an error of up to Earth's radius, 0.01 % or less beyond Mars; for the Moon the `station_to_body` model above replaces it, and the difference was up to 1.7 % of the distance, 0.15 dB in the free-space loss).
- `light_time` is the one-way light time at the maximum distance. Atmospheric and rain losses are the link's `atmospheric_loss` as before.

**Deep-space links.** For `station_to_body` and `earth_to_body` the result also shows the other end of the range, so that the worst and the best case are both visible
(the keys are absent for an `earth_orbit` link, whose output is unchanged). Everything uses the one link equation; only the distance changes:

- `margin_db_at_range_min` is the link margin at the **minimum** distance (the best case; the verdict stays on `margin_db` at the maximum). It is higher than `margin_db` by `20·log10(range_max / range_min)`.
- `max_data_rate` (at the maximum distance) and `max_data_rate_at_range_min` are the highest data rates that keep the required margin at the two ends. The rate scales with `1 / d²` (twice the distance, a quarter of the rate; 6.02 dB less margin at a fixed rate). They are information; no verdict unless a requirement points at the margin as before.
- `light_time` (maximum distance) and `light_time_min` are the one-way light times, `distance / c` (1 au is 499.005 s). For the distance over time, see `orbit.geometry`.
- `solar_conjunction` gives the minimum of the Sun–Earth–probe angle (SEP, see `orbit.geometry`) over the same span with its date (`sep_min`, `sep_min_epoch`) and the total time SEP is below the threshold (`time_below_threshold`, samples joined by straight lines).
  The threshold is 3° (`threshold`, the analysis default; there is no setting for it). The check `solar_conjunction` is a warning when SEP falls below the threshold, because the link is assumed to be needed over the whole span. The increase of the receiver noise near conjunction is not modelled.
  The extremes of the distance and the time below the threshold are found at the sample resolution of the span (period / 200 for a one-off orbit), the minimum SEP is refined between the samples.

`comm.visibility` and `comm.data_throughput` find passes from the real geocentric position of a spacecraft around another body (a daily pass of the Earth's rotation, above the station's `min_elevation`).
The central body occults the spacecraft: while the line from the station to the spacecraft passes through the sphere of the body (equatorial radius), the spacecraft is not visible and the pass is cut (so a Moon or Mars orbiter has several passes a day).
The occultation by Earth's own horizon is the elevation; atmospheric refraction and the bodies' oblateness are not modelled. For a lunar orbit, `comm.data_throughput` evaluates closure at the same mission-span range as the link budget for that downlink and station, including its Earth-centre fallback. For other time-sampled distances, throughput uses the maximum Earth distance within its pass-search window. A station with sufficient margin keeps its visible passes.

#### Power flux density at the ground (PFD)

For each **downlink** the link budget also reports the power flux density at the Earth's surface in the reference bandwidth,
`PFD = EIRP − 10·log10(4π·d²) − 10·log10(max(B_occupied / B_reference, 1))` [dBW/m² in `B_reference`],
evaluated at the **minimum** distance (the worst case): the zenith slant range (the altitude) for an Earth orbit, the minimum Earth distance for another body. Losses in the atmosphere are not subtracted. If `occupied_bandwidth` is not written the EIRP is taken to fall entirely inside the reference bandwidth (no spreading credit; the safe side).

Optional settings of `[link.<name>]` in `analysis/comm.toml` (set with `fune set analysis.comm.link.<name>.<key> …`; both are dimension-checked):

| key | unit | meaning |
|---|---|---|
| `pfd_reference_bandwidth` | `Hz`, `kHz` … | the reference bandwidth the limit is stated in (default 4 kHz) |
| `occupied_bandwidth` | `Hz`, `kHz`, `MHz` … | the occupied bandwidth of the signal |

The PFD limit is a criterion held by a requirement: an `at_most` requirement with `verify.analysis = "comm.link_budget"` and `verify.check = "pfd:<link>"` (every station) or `"pfd:<link>@<station>"`.
**No limit is built in or defaulted**: it depends on the band, the service and the angle of arrival, so take it from the regulation that applies to the mission.
Only a downlink that a requirement covers gets the check `pfd:<link>@<station>` (like `margin:<link>@<station>`): margin = limit − PFD; negative is a violation and under 1 dB is a warning.
Renaming or removing a station is refused while a requirement names it in `verify.check` (`…@<station>`), as for the margin key.
The demo's `R_PFD` holds a fictional limit of −135 dB for `s_down` to show the feature; it is not a regulatory value.

#### Ground stations described by G/T

A downlink band that writes `g_over_t` (dB/K; the unit is written `dB/K`, and a file that says `dB` is read the same) does not need `antenna_gain` or `noise_temperature`: the given G/T is used (`g_over_t_given` in the result). Without `g_over_t` both are required.
An uplink needs the station's `antenna_gain` and `tx_power`; a station given as an EIRP alone can be written as `tx_power` = the EIRP and `antenna_gain = 0 dBi`. A catalog of ground stations is not provided.

### 5.5 Reverse-computed power sizing (`power.sizing`)

A steady-state analysis belonging to the Power subsystem. It outputs the required SAP and battery sizes and does not write back to part attributes.
Its inputs are the orbit, the mission duration (the requirement `input = "mission_duration"`), parts with power and modes, `solar_panel` (with normals) and `battery` parts, the attitude law and the power settings.
If parts, orbit, duration, modes, attitude law or the DoD limit (the `at_most` requirement verified by `power.energy_balance` / `dod`) are missing, it returns a missing input.
If the explicit analysis case has a mode, that mode is used; otherwise every mode (and, for the time-series reverse computation, the mode sequence as well) is reverse-computed in turn,
and the result is decided by the operation with the largest required area (`area_mode`) and the operation with the largest required capacity (`capacity_mode`).
The time-series reverse computation uses the mode's `max_duration` and timing (`when`, `start`), the sequence in use (`analysis.power.active_sequence`, `[[sequence]]`, `[sequences.<name>]`), `analysis.power.base_mode` and `analysis.power.eclipse_load_threshold` in the same way as `power.energy_balance`. Longest-duration capacity is the maximum across all eligible starts. The time-series capacity calculation has no solution if initial DoD exceeds the limit.
The capacity is closed-form over the whole span of the judged operation (including the initial transient), so it is never smaller than the DoD after the window needs.
Growth margin, count, redundancy and eclipse overrides share the aggregation of `power.mode_load`.
For a mode that includes missing assignments or power values, the analysis stops so as not to underestimate the requirement.

**Shadowing between parts (#424).** The generation of every solar panel (`power.solar_sunlit`, `power.orbit_generation`, `power.energy_balance`, and through them `power.sizing` and `power.thrust_balance`) is `P = Φ · A · η · … · max(0, n̂·ŝ) · ν · λ`, where `λ` is the lit fraction of the panel's box face for the Sun direction `ŝ` in the body frame at that sample (§5.9: the shadows of the other parts' boxes, in the effective configuration, so a folded paddle shades the cells it lies on).
The panel is its part's box (matched by part ID), and its face is the box face whose normal matches the written `normal`. A part with no box or no matching face keeps `λ = 1` and is listed in the output's `shadowing.unshadowed`.
It is **on by default whenever parts have sizes** (the owner's rule for #388: switch by default, accept the demo's changes); `analysis.power.shadowing = false` turns it off and restores the previous formula exactly (the panel power is multiplied by 1, not recomputed). The setting is read through `fune_projection::structure::shadowing`; the default (`DEFAULT_SHADOWING`) belongs to the analysis.
The outputs of `power.solar_sunlit` (per case), `power.orbit_generation` and `power.energy_balance` carry `shadowing` only when shadows were applied: for each panel the minimum and the mean of `λ` over the samples in which the panel was lit (sunlit sample and `n̂·ŝ > 0`; a plain mean over those samples) and their number.
`power.sizing` scales the panel area, not the geometry (the lit fractions stay as the current boxes give them), so its required area and capacity **include the shadows of the current layout**; the output field `shadowed` says so, and the lit fractions are in the `shadowing` of `power.orbit_generation` / `power.energy_balance`. The Sun is a point source; the albedo, when it is switched on (next paragraph), has no shadows (reflected light is an extended source).

The longest eclipse calls `orbit.eclipse_season` with the same orbit, period and season step (the sum of umbra and penumbra).
The sunlit time is the orbital period minus the longest eclipse, and the lifetime is the mission duration converted to Julian years.
The Sun distance is limited to 1 AU, and the solar constant uses sat-astro's value. Anything other than 1 AU is an unsupported-input error.
The seasonal variation of Earth's Sun distance is not handled in this approximation.

With `Pd` and `Pe` as the sunlit and eclipse loads and `Td` and `Te` as their durations, the required generation is
`(Pe*Te/Xe + Pd*Td/Xd)/Td`. The required SAP area is this divided by the EOL generation per unit area.
Generation is computed with the existing `solar` model, using `cell_efficiency`, `packing_factor` and `eol_factor` for each part.
The incidence is obtained by running `power.orbit_generation` with the same time series, SAPs and per-mode attitude law as `power.energy_balance` (`analysis.aocs.law.<mode>`, or the upper-level attitude law if absent),
and multiplying by the incidence factor, which is the sunlit average generation divided by the generation when sunlight hits all panels head-on
(the solar flux is fixed at 1 AU, and conversion efficiency is counted in Xd, so it is not put into the time series).
It is further multiplied by `(1-annual_degradation)^lifetime_years` and `inherent_degradation`. The lifetime is the input design life `design_life` (projection passes the mission duration), or if absent the period of the season scan. Which was used is in `used.lifetime_source`.
When different panels are mixed, a design that scales up and down while keeping the current area allocation is assumed.
For a design in which aging and inherent degradation are already included in the existing `eol_factor`, override them so that additional degradation is not stacked on top.

The required battery capacity of one set is `Pe*Te/(dod_max*N*Xbattery)` (`dod_max` is the DoD limit requirement), and the total capacity is N times that.
As in the existing lumped battery model, the design capacity is the sum of all parts' capacities, and DoD and discharge efficiency are taken from the first battery. If voltage, efficiency, initial SOC or DoD differ between batteries, the result would change with the order of parts, so a `battery_mismatch` warning is emitted (only one in the output's top-level `checks`, for both the power balance and sizing).
Area and capacity include the parts' counts. The margin is `spec::ratio_margin`, and the verdict is `ratio_margin_verdict` (warning width 0).
If the load or eclipse is 0 and the requirement is 0, the margin is null (verdict OK).

The SMAD formula treats sunlit generation as a single average value, so for an attitude in which sunlit generation falls below the load (such as fixed panels in nadir pointing),
it does not count what is drawn from the battery even while sunlit, nor its losses, and underestimates area and capacity. The verdict therefore uses the following time-series reverse computation, and the SMAD values
are kept as reference values that can be compared with hand calculations.

**Time-series reverse computation.** With the same generation, battery and operation models as `power.energy_balance`, it finds the minimum area for which the balance over one orbit ≥ 0, and
the minimum capacity for which DoD stays within `dod_max`.

- The time series is run at the time of the longest eclipse: the dates and β of the upper-level time series (the same attitude law, period and step as `power.energy_balance`) are replaced with
  the date and β of `longest` of `orbit.eclipse_season`.
- Generation is the `power.energy_balance` model including the SAP's conversion efficiency and EOL (Xd, Xe and Xbattery are not used), multiplied by
  `(1-annual_degradation)^lifetime_years` and `inherent_degradation`. The time series is built only once per mode's attitude law and
  used after multiplying by the ratio to the area (generation is proportional to area; the current area allocation is kept).
- The operation is the same as the one `power.energy_balance` uses for its verdict (`evaluation`): a mode with a maximum duration is the worst case of running once on top of the base mode,
  with the start shifted within the orbit, and modes without one and the base mode are continuous. When all modes are reverse-computed, the mode sequence (`sequence`) is also counted as one operation
  (when a mode is chosen by the case, the sequence is not used. The base mode is the setting or the first of the sequence in either case).
- Area: the balance over one orbit (including battery efficiency, before clipping by capacity limits) increases with area, so starting from the SMAD area the upper end is doubled until it brackets the solution,
  then bisection narrows it until the interval width is at most `1e-4` of the upper end (`AREA_TOLERANCE`). The upper end whose balance is at least exactly 0 is taken.
  For the maximum-duration operation the worst start can change with area, so the balance at the upper end can remain larger than the tolerance.
- Capacity: each operation is run with the largest area among the operations, and the capacity is found in closed form from the per-step energy increments (independent of capacity)
  (`battery::required_capacity`. In an integration clipped at full charge, the shortfall from full charge is `max(initial shortfall − cumulative, peak − cumulative)`, so
  `capacity ≥ max(deepest drop / dod_max, smallest magnitude of cumulative / (dod_max − (1 − initial SOC)))`). The worst start of the maximum-duration operation is
  chosen from full charge with a battery size that never empties. If the initial SOC alone reaches the allowed DoD, the capacity cannot be determined.
- The required area and capacity are the largest among the operations (`area_mode`, `capacity_mode`; `sequence` for the sequence). Passing this area and capacity to `power.energy_balance` at the time of the longest eclipse
  gives a balance over one orbit ≥ 0 and DoD ≤ `dod_max` in every operation.
- For sun pointing (constant sunlit generation), if the efficiencies along the SMAD path are aligned with the power balance model (Xd = conversion efficiency, Xe = conversion efficiency × charge efficiency × discharge efficiency,
  Xbattery = discharge efficiency), the difference between the time-series values and the SMAD values is only the difference in eclipse length (the conical shadow of the season analysis versus the shadow in the time series), and in tests it is within 1%.
- When a verdict cannot be made, such as with a time series shorter than one orbit, the SMAD values are used for the verdict and a `time_series` caution is put in `checks` (`basis` is `smad`).

The output `SizingOutput` holds the method used for the verdict, `basis`; its required area and battery capacity (total and per set), margin and the deciding operation; the design area and capacity;
the overall SMAD values `smad` (required generation, area, capacity, margin, deciding mode, sunlit and eclipse loads); the time-series reverse computation `time_series` (the date and β used,
the area per operation, the balance over one orbit at that area, the capacity, and the number of evaluations); the per-mode reverse computation `modes` (incidence factor, SMAD values, time-series values and
the ratios to SMAD `area_ratio` and `capacity_ratio`); the sunlit and eclipse durations; the longest-eclipse sample (with date); the assumptions used `used`; and the verdict.
The Power page's KPIs "SAP margin" and "Battery margin" and the verdict text follow the value of `basis` (the method is written in parentheses in the verdict text).
If the optional `cell_voltage` and `cell_current` and `sizing.bus_voltage` are all given, the number in series is the bus voltage divided by the cell voltage,
and the number in parallel is the required current divided by the EOL cell current, each rounded up (the required current is from the SMAD required generation). Mixed cell types or missing attributes produce no series-parallel layout.
Temperature variation and degradation of voltage are not handled; to the current are applied EOL, aging and inherent degradation, and the incidence factor of the mode that decided the area.

Overrides are in `[sizing]` of `analysis/power.toml`. All are optional, and the defaults are held by the analysis.

| Setting | When omitted |
|---|---|
| `sunlit_efficiency` (Xd) | `analysis.power.conversion_efficiency` if present, otherwise 0.8 (a textbook rough value; `DEFAULT_SUNLIT_EFFICIENCY`) |
| `eclipse_efficiency` (Xe) | 0.6 (the whole path from the SAP to the eclipse load; a textbook rough value; `DEFAULT_ECLIPSE_EFFICIENCY`) |
| `battery_efficiency` (Xbattery) | the first battery's `discharge_efficiency` (1 in the existing model if that is omitted) |
| `annual_degradation` | 0 (no additional aging degradation) |
| `inherent_degradation` | 1 (no additional inherent degradation) |
| `battery_strings` (N) | 1 |
| `bus_voltage` | none (no series-parallel layout) |
| `sun_distance` | the conventional Sun distance of the central body (1 AU for Earth and the Moon; `CentralBody::nominal_sun_distance_m`). For other bodies (a planet), the **maximum Sun distance over the mission duration** from the orbit (the worst day: the lowest flux; `sat_analysis::orbit::sun_distance_extremes_over`, which uses the mission geometry of `sat_astro::timeline::geometry`). `used.sun_distance_source` (`span_max`, with `used.sun_distance_epoch`) says so; a written value or the conventional one is not marked. `power.sizing` does not run about the Sun or for a `transfer` / `state` orbit (no eclipse season on Kepler elements: not applicable), and an analysis case's `epoch` does not change it |

The solar flux is found from `illumination::solar_flux_w_m2` with `sun_distance` (the flux formula exists only there) and is used in both the SMAD and the time-series reverse computations
(at 2 AU it is 1/4, and the required area is 4 times). When a part's `packing_factor` and `eol_factor` are omitted they are 1, as in the existing generation model.
No sizing-specific defaults are provided for DoD, cell efficiency, area or battery capacity.
Ratios between 0 and 1 (the efficiencies and the factors above) are still written as decimals such as `0.8`; the analysis holds them as `Fraction`, so tables and verdict texts show them as percentages (`80.0 %`) and `used` in the JSON output stays the number `0.8`.

```toml
# analysis/power.toml (the DoD limit is the requirement verified by power.energy_balance / dod, not a key here)
[sizing]
sunlit_efficiency = 0.8
eclipse_efficiency = 0.6
annual_degradation = 0.02
bus_voltage = { value = 28.0, unit = "V" }
```

**Albedo on the solar cells (#608).** The generation above counts direct sunlight only. `analysis.power.albedo.enabled = true` adds the sunlight reflected by the central body to every analysis that computes generation from the panel incidence (`power.orbit_generation`, `power.energy_balance`, `power.sizing` and `power.thrust_balance` through the shared time series, and the timeline cases of `power.solar_sunlit`; a `power.solar_sunlit` case that only gives a Sun direction has no central body and takes none). It is **off by default** (a missing table, or `enabled` absent or `false`), and then every result is the same as before, byte for byte.

```toml
# analysis/power.toml
[albedo]
enabled  = true   # absent or false: direct sunlight only
value    = 0.30   # optional: the central body's albedo (0 to 1)
response = 1.0    # optional: cell response to reflected light (0 to 1)
```

| Key | Meaning | Default |
|---|---|---|
| `analysis.power.albedo.enabled` | Adds the reflected light | off |
| `analysis.power.albedo.value` | Albedo of the central body, 0 to 1 (`fune check` rejects other values) | the body's default (`CentralBody::default_albedo`: Earth 0.30, Moon 0.12, Sun 0); a body with no default and no written value is a missing input reported by projection |
| `analysis.power.albedo.response` | The cells' response to reflected light relative to sunlight, 0 to 1 (the reflected spectrum differs from sunlight); `fune check` rejects other values | 1 (the same as sunlight; the result says the factor in use) |

The set values are written with `fune set analysis.power.albedo.enabled true` (the same over `POST /ops/from_text`). **The power analyses never read the albedo of a thermal case** (`analysis.thermal.case.<id>.albedo`): a power result does not depend on which thermal cases exist. With the Sun as the central body (a heliocentric cruise) there is no reflected light, so the albedo is 0 and a written value is not used.
For a panel face of normal `n̂` (moved by the joint angle like the direct light) the reflected-light power is the direct-light chain applied to the irradiance `E = response · Φ · a · F · max(0, cos ζ)` (`sat_astro::illumination::albedo_irradiance_w_m2`, the same function as the thermal outer surfaces), where `F` is the face's view factor of the central body and `ζ` is the Sun's zenith angle at the sub-satellite point. It adds to the direct power; the results list the albedo part separately (`albedo` of `power.orbit_generation` and `power.solar_sunlit`, `orbit_average_albedo` of `power.energy_balance`, and the information check `albedo`) and only when the option is on. Part shadows and covers are not applied to reflected light.

### 5.6 Launch vehicle, dispenser and launch fit (#5)

A launch vehicle and a dispenser are **catalog items** of the built-in kinds `launcher` and `dispenser`. They are not satellite parts: the kinds do not extend `component`, so they have no `mass` and never enter the mass budget, part lists or diagrams,
and a part whose kind is (or extends) one of them is an error (`part.launch_kind`). All their attributes are optional: an attribute that is written becomes a limit, and one that is not written is not checked.

| Attribute | Dimension | Units | Meaning |
|---|---|---|---|
| `max_payload_mass` | Mass | kg, g | the mass limit for the satellite |
| `payload_mass_by_c3` | Mass (curve over C3, `SpecificEnergy`) | kg, g | the mass the launcher can inject as a function of the departure C3 (below) |
| `launch_envelope` | Length (vector) | mm, m | the allowed stowed box along the body axes x, y, z (z is the launch axis) |
| `launch_load_axial`, `launch_load_lateral` | Acceleration | g0, m/s^2 | quasi-static load factors |
| `launch_allowable_axial`, `launch_allowable_lateral`, `launch_ultimate_axial`, `launch_ultimate_lateral` | Force | N | Yield and ultimate force allowables for the whole launch interface |
| `launch_allowable_moment`, `launch_ultimate_moment` | Torque | N·m | Bending allowables for the whole launch interface |
| `min_frequency_axial`, `min_frequency_lateral` | Frequency | Hz | minimum first natural frequencies |
| `max_tip_off_rate` | AngularVelocity | deg/s, rad/s | maximum angular rate at separation (stored; no analysis reads it yet) |
| `launch_constraint` | enumeration | `base_fixed`, `rails`, `tabs`, `fixed`, `free` | how the interface supports the satellite for `structure.modal_fem` (§5.10) |
| `launch_constraint_face` | enumeration | `+x`, `-x`, `+y`, `-y`, `+z`, `-z` | the face of the body box that `base_fixed`, `tabs` and `fixed` constrain (`-z` is the launcher side of the launch axis) |

The design selects them in `conditions/launch.toml` with the same reference form as a part's `catalog` (`<catalog>/<id>`, read by `fune_model::design::CatalogRef`):

```toml
launcher   = "local/lv_alpha"        # item of kind `launcher`
dispenser  = "local/disp_6u_rs"      # optional; item of kind `dispenser`
load_axial = { value = 6.0, unit = "g0" }   # written values take precedence over the catalog
```

They are edited with `fune set conditions.launch.launcher <catalog>/<id>` and `fune unset conditions.launch.launcher` (the same for `dispenser`; the Op is `SetSetting`, so HTTP `POST /ops/from_text` writes the same bytes).
`fune check` reports a selection that is not defined (`ref.launcher`, `ref.dispenser`) or has the wrong kind (`launch.kind`). Renaming the catalog item rewrites the selection, and removing the item (or its catalog) is refused while it is selected.

The optional `configuration = "STOWED"` in `conditions/launch.toml` selects the placement for launch analyses (§7.11). Set it with
`fune set conditions.launch.configuration STOWED` and clear it with `fune unset conditions.launch.configuration`. If configurations exist and this field is absent,
`fune check` reports `launch.configuration_unset` as info, and launch analyses use the base placement unless the request selects a configuration.

**Capability curve** (`payload_mass_by_c3`). Attribute values have one more type besides scalars, vectors and ranges: the **curve** (`type = "curve"`), a one-variable function written as points in increasing argument order,
joined linearly between points. The definition declares the unit dimension of both axes (`dimension` for the values, `at_dimension` for the argument; for this attribute `Mass` over `SpecificEnergy`, the dimension of C3 in km²/s²):

```toml
# catalog/lv_beta.toml (fictional launcher)
[attr]
payload_mass_by_c3 = { at = [0.0, 10.0, 20.0, 30.0], at_unit = "km^2/s^2", values = [140.0, 120.0, 90.0, 40.0], unit = "kg" }
```

The text form for `fune catalog set <item> payload_mass_by_c3 "<text>"` (and `POST /ops/from_text`) is `argument:value` pairs and the units in parentheses:
`"0:140 10:120 20:90 30:40 (km^2/s^2 -> kg)"`. `fune check` reports a curve with no point, with different numbers of arguments and values, with non-finite numbers or with arguments that are not strictly increasing (`curve.shape`),
and units of the wrong dimension on either axis (`unit.dimension`).
The curve is read only when the design has a dated transfer whose departure burn is provided by the launcher (`departure_by = "launcher"`, §7.7): it is evaluated at that transfer's C3 (`propulsion.maneuvers`' `dated_transfer.c3`).
Evaluation (`sat_analysis::structure::launch_fit`): piecewise linear in C3; **above the last point the launcher is not capable** (no extrapolation: the mass limit is 0 kg, a violation whose verdict text says "Not capable" and gives the C3 of the end of the curve);
**below the first point the mass of the first point is used** (the injected mass only grows as C3 falls, so this is the conservative reading). Without a curve, or without a transfer departed by the launcher, the curve plays no part and the numbers are exactly those of the scalar limit.
The declination of the departure asymptote against the launch site latitude is not a launch-fit check yet (a later item); `propulsion.maneuvers` reports the declination as a launch requirement.

**Precedence** (`fune_projection::launch`, the only place): a value written in `conditions/launch.toml` (`load_axial`, `load_lateral`) → the dispenser → the launcher (the nearer interface first; a value is taken from the first of them that has the attribute).
`structure.static_load` reads the loads this way. When none gives a load, the missing input is `conditions.launch.load_axial` (or `load_lateral`) and the message says it can also be given as `launch_load_axial` / `launch_load_lateral` on the dispenser or launcher.
`structure.modal_estimate` takes its minimum natural frequencies the same way (the item's `min_frequency_*`), and a requirement on `lateral` / `axial` can only tighten it (the larger wins).
`structure.modal_fem` reads `launch_constraint` and `launch_constraint_face` in the same order: the keys of the same names in `conditions/launch.toml` (`launch_constraint = "rails"`) → the dispenser → the launcher
(`LaunchValues::text_set`). **The constraint kind and its face are a pair: the face is read only from the source that supplied the kind** (launch.toml, or that dispenser, or that launcher), never mixed from another source.
If that source gives a kind that needs a face (`base_fixed`, `tabs`, `fixed`) and no face, the missing input is the face and the message names the source and says where to write it (the face is read only from the source that gave the kind, so with a kind on the dispenser or launcher the face goes on that item, or both keys go in `conditions/launch.toml`); a face written on the same source is ignored by `rails` and `free`. The vocabulary is the `symbols` of the attribute definitions (a value outside it is `launch.constraint` in `fune check`); when nothing gives a support type, the missing input is `conditions.launch.launch_constraint` and its fix offers the vocabulary as choices (the same for the face).

**`structure.launch_fit`** judges the design against the selected items and needs at least one of them (the missing input is `conditions.launch.launcher`):

- **Mass**: launch mass = the sum of part mass × count × (1 + growth allowance) + the loaded propellant (`propulsion.propellant`, when there is a propulsion system), against the mass limit.
  When the launcher provides the departure burn of a dated transfer (§7.7), the loaded propellant no longer contains that burn, so the launch mass is the **mass at injection** (the spacecraft that the launcher injects onto the departure asymptote).
  Launch fit and the mass budget share the part and propellant calculation. The mass budget alone includes the harness (the allowance or the recorded cables, §7.4). For both, the part rows are the mass budget's rows (`fune_projection::parts::mass_budget_items`), the growth allowance is applied once by `budget_rollup`, and the propellant is a row with no growth allowance.
  The judgement uses this growth-inclusive mass; the bare sum (without the growth allowance) is also reported (`bare_mass`), and the verdict text shows both (`Launch mass with growth allowance … (bare …) (limit … from …)`).
  The budget's system margin is not applied (it reduces the budget's own limit; the launch limit is compared as it is).
  The limit is the tightest of **all** candidates: the scalar catalog value `max_payload_mass` (the dispenser's, else the launcher's), the capability curve at the transfer's C3 (when it applies, above; the dispenser's curve, else the launcher's)
  and the mass budget requirement (`verify.budget = "mass"`). A scalar limit is therefore kept as a cap (for example an adapter or structural limit) while the curve gives the performance at this C3.
  The verdict text names where the winning limit came from (`dispenser local/…`, `requirement R_MASS`, `launcher local/… at C3 12.1 km²/s²`).
- **Envelope**: the stowed envelope is compared with the allowed one **axis by axis without rotation**: body x with the allowed x, y with y, z with z. The launch axis is the body z axis, and an item's envelope is written in the same axes.
  A different orientation is a different `launch_envelope`, not a rotation inside the analysis. Only sizes (the extent, maximum minus minimum, per axis) are compared; there is no placement of the satellite inside the allowed box.
  Where the extent comes from depends on whether a configuration is in effect (§7.11; the launch conditions name one in `configuration`, or the run names one with `--configuration`):
  - **A configuration is in effect: from the parts** (`envelope_source = "parts"`). The extent is the axis-aligned box that encloses the boxes of **all** parts that have a `size`, placed in that configuration
    (the same boxes as `structure.interference`, §5.7: `fune_projection::structure::boxes`; the enclosing box is `obb::axis_aligned_extents`). Parts that stick out of the structure (a sun sensor, a folded paddle) are therefore measured.
    The verdict text of each axis names the part(s) whose box reaches the minimum and the maximum of that axis (`from -56.5 mm at SS_MX to 60.2 mm at SAP_PY`) and gives the offset of the centre of the extent from the body origin (information: a stowed assembly is often not centred; it is not judged).
    The output carries them on each axis row as `at_min`, `at_max` and `centre_offset`. Parts without usable dimensions are listed in `skipped` (as in §5.7). If any are skipped, the analysis reports an `envelope_incomplete` check (a warning only when a part has a size that cannot be used). The count of a part is ignored (copies are at one pose).
  - **No configuration in effect: from the root part** (`envelope_source` is omitted, the same output as before). The extent is the `size` of the root part of the mounting tree (the same rule as the outer shape for attitude analysis, §5.3); parts that stick out of it are not measured.
  If both could apply, the parts win: the root `size` is not read when a configuration is in effect. Which configuration is in effect follows the launch rule of §7.11 (the run's explicit one, else the launch conditions'; a case's phase is not read).
- **Natural frequencies**: the whole-body first mode in each direction (lateral, axial) against the larger of the catalog minimum and the requirement (`structure.modal_estimate` / `lateral`, `axial`).
  The estimates come as **one list with a source for each entry**: the finite-element model (`structure.modal_fem`, §5.10) and the beam estimate (`structure.modal_estimate`). For each direction the rule is (`sat_analysis::structure::launch_fit::frequency`, the only place):
  1. a global mode in that direction from the first source that has one (priority: finite element, then beam estimate); its lowest one is compared with the limit, and the verdict text says which source it came from (`81.9 Hz by the finite-element model, mode 2 (required at least 50.0 Hz from …)`);
  2. otherwise, when a source computed all modes up to a frequency and none of them was global in that direction, the first global mode there is **above** that frequency (the eigenvalue solver checks that no mode below the highest one returned is missed). If that frequency is at least the limit the check is **ok** (a lower bound: `estimated` stays empty, `searched_up_to` is set, and the margin is that frequency / limit − 1);
     if the searched range does not reach the limit, a lower first mode cannot be ruled out, so it is a **warning "Not verified"** with the range;
  3. otherwise a **warning "Not verified"**; a missing estimate is never reported as fit.

  What counts as global is the mode class of `structure.modal_fem` (an effective mass fraction of at least 5 % on one axis, §5.10); a mode with less is local, so rule 2 says "no global mode", not "no mode".
  The finite-element model is asked for 12 modes here (`FEM_MODE_COUNT`; its own default is 6), because the first axial mode of a satellite made of panels is often a few modes above the first lateral one.
  The finite-element model is an **optional** input: when it cannot be built (no launch constraint, no panels, …) or solved, `structure.launch_fit` runs as before from the beam estimate, and the reason is listed in the output (`unavailable`) and at the end of the frequency rows (`; finite-element model not used: …`); it never becomes a missing input of `structure.launch_fit`.
  **Local modes** (panel out-of-plane, or a panel carrying heavy parts) are not compared with the whole-body requirement, but the lowest one that is below the limit is reported on the row (`lowest_local`, and in the text) as information, so it is not hidden.
- Verdicts are two-level (fit or not): the margin is limit / value − 1, and a negative margin is a violation. Check keys are `mass`, `envelope:<x|y|z>` and `frequency:<lateral|axial>`.

Not modeled yet: random vibration (PSD), interface details (the mechanical interface, separation springs) and shock. The angular rate at separation is only stored.

### 5.7 Part interference (`structure.interference`, #384)

`structure.interference` checks whether the boxes of the parts overlap. Every part that has a `size` is a box: its centre is the part's origin, its edges are `size` along the part's own axes, and its position and orientation in the body frame
come from the mount chain (`fune_projection::structure::boxes`, which reads them only through `Resolved` / `pose::body_pose`, so the analysis follows whichever configuration the resolved design is in; mass properties use the same placement).

**An overlap is only a warning.** Boxes are larger than the real shapes (cylinders, cut-outs, lightened walls), so a hit may not be a real contact. Nothing about it is an error: `fune check` has no diagnostic for it, the analysis run is `ok`, and
the verdict of every overlapping pair is `warning` (check key `overlap:<first>:<second>`; the text says "box approximation"). With no overlap there is one `ok` check (`interference`). A violation is never produced.

- **Judgement**: oriented-box separation by the separating-axis test over 15 axes (3 + 3 face normals, 3 × 3 edge cross products; `sat_analysis::structure::interference::obb`, the only place).
  The signed separation is the largest gap over the axes. Negative means overlap: the depth is the smallest translation that separates the boxes, and its direction is `separation_axis` (body frame, from `first` to `second`: moving `second` that far along it separates them).
  For boxes that do not overlap, the gap is the best separating axis's gap, a **lower bound** of the true distance (exact when two faces face each other). All pairs are compared, O(n²) with a constant 15 axes per pair, with no broad phase (fine up to a few hundred parts).
- **Tolerance**: an overlap is reported only when its depth is **greater than** the tolerance. The default is 0.1 mm: small enough to be far below the coarseness of the boxes, large enough to ignore rounding in positions and faces that merely touch.
  It can be set in `analysis/structure.toml` as `interference_tolerance = { value = 1.0, unit = "mm" }` (`fune set analysis.structure.interference_tolerance "1 mm"`).
  Panel boxes are centred on the face of the part they are mounted on, so neighbouring panels overlap at their corners by half a panel thickness; that is not hidden by the tolerance but classified as an **edge contact** (next item).
- **Edge contact** (`sat_analysis::structure::interference::edge_contact`, the only place): an overlap whose penetration is confined to a thin sliver along an edge is **not an interference**. It is listed in its own group `edge_contacts` (`first`, `second`, `depth`, `thickness`), is not a warning, has no check, and is still counted in `pairs_judged`; the `ok` check text says how many there are, so nothing is hidden.
  The rule is purely geometric (no roles). For a box `P`, along each of its three axes the overlap interval is the part of `P`'s range that the other box's projection covers, of length `e_k` (exact when the axes line up, an upper bound of the overlap's extent otherwise, so a tilted sunk part is never taken for a sliver).
  The thickness `t` is the smaller of the two boxes' shortest sides. The axis with the longest interval is the **edge direction**; the other two are the **cross-section**. Both boxes must satisfy (with the interference tolerance as the slack of "at most" and "touches"):
  (1) each cross-section interval is at most `t` **and touches an end of `P`'s range** (the sliver lies at an edge or a face boundary of the box, not in the middle of a face), and the edge-direction length is at least 4 times the longer cross-section interval (a sliver is long);
  (2) the volume bound `Π e_k` (the smaller of the two boxes' bounds) is at most **2 %** of the smaller box's volume.
  So two panels meeting at a corner (overlap `t/2 × t/2 × full length`) are an edge contact, whatever their sizes. A part sunk into a panel face is not: the panel's in-plane intervals are as long as the part (not at most `t`), a thin small part inside a panel fills most of its own volume (rule 2) and does not touch the panel's boundary, a slight face overlap of two fat boxes has no long edge direction (rule 1), and a plate edge stuck into the middle of another plate's face does not touch that plate's boundary.
  The 2 % and the factor 4 are conservative on purpose: when in doubt the overlap stays a warning. The rule does not read acknowledgements: an acknowledged pair that is now an edge contact is reported by `acknowledged.stale` (below).
- **Mount ancestors and descendants are not judged.** A part is placed relative to the part it is mounted on, frames and panels hold their children in their box, and a child touches or sinks into its mount face by design. A pair is skipped when one part is on the other's mount chain
  (the direct mount, or any ancestor, even through a part that has no size). Siblings and parts on different branches are always judged. The limit of this rule: whether a child sticks out of, or crosses, its own ancestor's box is not seen,
  because a box cannot tell containment from interference. The number of skipped pairs is reported (`pairs_in_mount_chain`).
- **`count` > 1**: the copies share one pose, so the part is one box: it is not compared with itself, and it is listed in `repeated`. Overlaps between copies are not judged.
- **No `size`**: the part is listed in `skipped` (reason `no_size`; a `size` that is not positive is `invalid_size`). It is not a missing input. With fewer than two boxes the result is empty and successful.
- **Output**: `overlaps` (pairs, deepest first: `first`, `second`, `depth`, `separation_axis`, and for an acknowledged pair `acknowledged`, `reason`, `acknowledged_configuration`), `edge_contacts` (the edge contacts above, deepest first; not findings, so neither the findings list, the 3D highlight nor the KPI tally counts them), `parts_judged`, `pairs_judged`, `pairs_in_mount_chain`, `tolerance` (the one used), `min_clearance` (the closest non-overlapping pair), `skipped`, `repeated` and `checks`.

- **Over a joint range** (§7.12): the result above is the written pose and does not change. For each part with a `[joint]`, the boxes it moves (itself and everything mounted on it) are also turned about its axis on the grid of angles of the mass properties (both ends of the range; a `sun_tracking` joint without a range is a full turn; a `fixed` joint is evaluated at its written angle only), and every pair of a moved and an unmoved box is judged with the same tolerance, edge-contact rule and mount-chain exclusions. A pair that overlaps only at some angles is listed in `joint_overlaps` (the joint, the angle intervals, the worst depth and its angle; a pair that also overlaps at the written pose appears there only when its overlap changes over the range), with the same check key `overlap:<first>:<second>` and the same verdict (a warning, or `ok` for an acknowledged pair: the acknowledgement is per pair). `joint_sweeps` states the grid and the geometric displacement bound `2R·sin(h/4)`. A sample classified as edge contact can still hide an interference finding between samples, even above the penetration tolerance plus that bound. Joints are swept one at a time. Without a joint nothing is added and the output is unchanged.

Not modeled: real shapes (STEP, #344), stops and the timing of a motion (an angle in the range counts as reachable). Sensor fields of view and thruster plumes are judged against the same boxes by `structure.cone_clearance` (§5.8).

#### Acknowledged pairs (#414)

Some findings are known consequences of modelling parts as boxes (the hinge edge, panels meeting at a corner). The designer records "known, accepted" for one pair with a reason, so that it stops being a warning but **stays visible**.
One list serves both analyses (`structure.interference` and `structure.cone_clearance`): `[[acknowledged]]` in `analysis/structure.toml` (`fune_model::design::AcknowledgedFinding`; the vocabulary of `finding` is `FindingKind`).

```toml
[[acknowledged]]
finding = "interference"
first   = "SAP_PY"
second  = "SP_PY"
reason  = "Hinge edge: the paddle box and the solar panel box meet at the hinge line, where the real parts only touch"

[[acknowledged]]
finding       = "cone_clearance"
first         = "SS_PX"      # the carrier of the cone
second        = "SAP_PY"     # the part inside the cone
configuration = "STOWED"     # optional; absent means every configuration and the base placement
reason        = "The sun sensor is not used while the paddle is folded"
```

- **Keys**: `finding` is `interference` or `cone_clearance`. `first` and `second` are two parts. For an overlap the order does not matter (a pair is one pair either way). For a cone, `first` is the carrier and `second` the part inside its cone, in that order (the same pair as the check key `obstruction:<carrier>:<part>`; a carrier has one cone kind, so no further key is needed).
  `configuration` is optional; `reason` is required and not blank. A pair written twice for the same configuration is a warning (`acknowledged.duplicate`).
- **Semantics** (`sat_analysis::structure::acknowledged`, the only place): an acknowledged finding is still computed and listed (`acknowledged: true`, `reason`, and `acknowledged_configuration` when the acknowledgement names a configuration, so that withdrawing it points at the same entry),
  but its check is `ok` instead of `warning` and its text starts with `Acknowledged: <reason>.` (the verdict has no informational level; `ok` with the text keeps the finding visible). A configuration-specific acknowledgement applies only when that configuration is in effect (`fune_projection::structure::acknowledgements`). The overall verdict follows the checks, so an analysis whose findings are all acknowledged is `ok`.
- **KPIs** (`structure_kpi`): the tally has `flagged` (unacknowledged findings; for cones, carriers with an unacknowledged part in the cone) and `acknowledged` (acknowledged findings; for cones, carriers whose parts in the cone are all acknowledged), so the web never counts.
  The text has the form `N / M need review, K acknowledged` (`M` is the number of pairs judged).
- **Stale acknowledgements**: an entry that matches no current finding is a **warning** `acknowledged.stale` from `fune check` (and the GUI's diagnostics). The model's `check` cannot run analyses, so `fune_service::stale_acknowledgements` runs both analyses (for the placement the default case selects and for each configuration) and compares; it is called from `Snapshot::of`, next to the other diagnostics that need the projection. A placement whose cone analysis could not sweep a joint (`unswept_joints`) is not evidence: a pair missing from it does not make an acknowledgement stale (a pair it does list still matches).
  An entry with a `configuration` is compared only with that configuration's findings; an entry without one only has to match some placement (findings differ between configurations, so one placement cannot call it stale). An entry whose analysis could not run for any comparable placement (a size is missing, say) is not called stale.
  Limit: the placement "the default case selects" is the base placement unless the default case's phase names a configuration.
  An acknowledged interference pair that is now an **edge contact** (§5.7) is also stale (an edge contact is not an overlap, so it is not a finding): the warning says so ("is now an edge contact … no longer needed") and names the `fune acknowledged rm` command.
- **Parts and configurations are references**: `fune check` reports a part or configuration that does not exist (`ref.part`, `ref.configuration`). Renaming a part or a configuration rewrites the entries (`RefSite::{AcknowledgedPart, AcknowledgedConfiguration}` of the reference index), and removing a part or a configuration an entry names is refused until the entry is withdrawn (the same behaviour as the other settings that name parts).
- **Editing** (Ops `Acknowledge` / `Unacknowledge`; a list of records cannot be edited sensibly with `SetSetting`): `fune acknowledged add interference SAP_PY SP_PY --reason "…" [--configuration STOWED]` and `fune acknowledged rm interference SAP_PY SP_PY [--configuration STOWED]`. Acknowledging a pair that is already acknowledged (same configuration, either order for an overlap) rewrites its reason.
  Withdrawing a pair that is not acknowledged is refused. The GUI sends the same Ops from the analysis result ("Acknowledge" asks for a reason and offers "only in this configuration" when the result was computed for a configuration; "Withdraw"). The CLI and HTTP write byte-identical files (parity test).
- **In the demo** (`fixtures/demo-6u`): the 1 mm hinge-edge overlap of `SAP_PY` and `SP_PY` is acknowledged. (The panel-corner overlaps, 0.75 mm, are edge contacts by the rule of §5.7 and need no acknowledgement. The hinge-edge pair is not an edge contact: the overlap is 1.0 mm × 1.6 mm × 366 mm, but along the paddle box's Y axis (113 to 339 mm) it spans 113.7 to 115.3 mm, which does not touch the paddle's lower end (0.7 mm away, more than the 0.1 mm tolerance), so the rule keeps it an overlap and it stays acknowledged.) The other findings are left as warnings: the sun-sensor boxes sunk into the solar panel boxes (`SP_*`/`SS_*`), `EPT` against `PANEL_MZ`,
  and the cone findings (the paddle in the field of view of the sun sensors, `STT` against `SP_MY`) are not documented as accepted, and some of them may be real.
- **3D** (layout page): a switch (off by default) paints the parts that the findings of the configuration being viewed involve: parts with an unacknowledged finding in the warning colour, parts whose findings are all acknowledged in the good colour, the others grey (`lib/tone.ts` `findingHex`), and lists the findings; choosing a part name selects and focuses it.
  The state of each part is decided by the service (`AnalysisRunResult.part_findings`, `analysis::part_findings`); the web paints. The cones of §5.8 are drawn by the "FoV" and "Plume" toggles.

### 5.8 Plume and field-of-view clearance (`structure.cone_clearance`, #397)

`structure.cone_clearance` asks, for every part that carries a **cone**, which parts of the spacecraft lie inside it. A thruster plume and a sensor field of view are the same geometry (an apex, an axis, a half angle, an optional range), so there is one analysis, one geometry (`sat_analysis::structure::cone_clearance::cone`) and one report. The parts are the same oriented boxes as in §5.7
(`fune_projection::structure::boxes`, so the configuration in effect is followed: stowed and deployed layouts give different answers). The box selection (parts without a `size` are listed, not an error), the mount-chain rule and the report shape (`checks`, `skipped`) are shared with `structure.interference` (`usable_boxes`, `on_mount_chain`).

**A hit is only a warning**, for the same reason as §5.7: boxes are larger than the real shapes. No `fune check` diagnostic, the run is `ok`, never an analysis failure, and nothing blocks an edit. One `warning` check per (carrier, part), key `obstruction:<carrier>:<part>` (renaming a part rewrites the key); with no hit, one `ok` check `cone_clearance`. A pair the designer acknowledged (§5.7, "Acknowledged pairs") is still listed (`acknowledged`, `reason`) but its check is `ok`.

- **Carrier table** (`fune_projection::structure::CARRIERS`, the only place that says which attributes give the cone): a part of one of the roles in a row carries a cone whose axis is `axis_sign × <axis attribute>` (read in the part frame by `part_cones` and turned to the body frame by `pose::to_body` for the judgement) and whose half angle is `<half-angle attribute>`.
  Today: **thrusters** (roles `thruster`, `propulsion_thruster`): axis = −`direction` (the exhaust leaves opposite to the thrust, `direction` being the direction the spacecraft is pushed), half angle = `plume_half_angle`, kind `plume`. So `direction` is the direction of the force on the spacecraft, not of the exhaust: a thruster on the −Z face of the bus has `direction` = +Z (the built-in attribute's description says the same).
  **Sensors with a field of view** (the sensor roles of `aocs.sensor_fov`: `star_tracker`, `sun_sensor`, `camera`): axis = `boresight`, half angle = `fov_half_angle`, kind `field_of_view`.
  **Antennas** (role `antenna`, #414): axis = `boresight`, half angle = **half of `beamwidth`** (the row's `half_angle_scale` is 0.5; the others are 1), kind `beam`. Adding another carrier is one row in this table
  (and the attribute in the vocabulary); the geometry, rules and report do not change. An antenna's findings use the same key family `obstruction:<antenna>:<part>` and are acknowledged with the same entries (`fune acknowledged add cone_clearance <antenna> <part> --reason …`).
- **`plume_half_angle`** (new built-in attribute, Angle, 0 to 90°, optional on `thruster` and `propulsion_thruster`): the half angle of the cone the exhaust spreads into. Nothing is assumed when it is absent: the thruster is listed in `skipped_carriers` with reason `no_half_angle`
  (a carrier without a readable axis, with a zero axis, or with a half angle outside (0, 90°) is listed with `no_axis`, `invalid_axis` or `invalid_half_angle`). It is not a missing input.
- **`beamwidth`** (new built-in attribute, Angle, 0 to 180°, optional on `antenna`): the full half-power beamwidth, centred on `boresight`. Both it and `boresight` are optional: an antenna without either (an omnidirectional or low-gain antenna has no `boresight`) is listed in `skipped_carriers` (reason `no_half_angle` / `no_axis`), never a missing input and never an assumed width.
  The beam is modelled as a circular cone of the half-power width, so a box inside it is a warning only as far as the half-power cone matters; sidelobes and the near field are not modelled. Not drawn in 3D.
- **Apex** (#814): the optional attribute `cone_apex` of the carrier (`thruster`, `propulsion_thruster`, `star_tracker`, `sun_sensor`, `camera`, `antenna`), a point in the part frame (a vector with a length unit, for example `"0 0 50 mm"`), used as written whether it is inside or outside the box. Without it, where the forward ray from the centre first exits the carrier’s own box; the part origin when the carrier has no `size`. The default takes a nozzle or an aperture to be on the box face the axis points through.
  A `cone_apex` with a unit that cannot be read or is not a length is a missing input when a cone uses it (it is not used when every nozzle has a `position`); the default is not used in its place, and the same holds for `nozzles`. 3D leaves out only the cones that need the unreadable value. A value whose form is wrong in the file (for example a nozzle without `exhaust`) is also a missing input of the analyses that read it, as for every attribute, and `check` reports `value.syntax`.
- **Nozzles** (#815): the optional attribute `nozzles` of `thruster` and `propulsion_thruster` gives a part several named nozzles, each with its own cone:

  ```toml
  [attr.nozzles]
  main   = { exhaust = { x = 0.0, y = 0.0, z = -1.0 }, position = { x = 20.0, y = 0.0, z = -50.0, unit = "mm" }, half_angle = { value = 20.0, unit = "deg" } }
  canted = { exhaust = { x = 0.0, y = 0.6, z = -0.8 } }
  ```

  `exhaust` is the direction the exhaust leaves in the part frame, so it is opposite to the thrust and to `direction`. Without `half_angle` the nozzle uses the part's `plume_half_angle`; without `position` it uses `cone_apex`, then the box exit of its own axis. When nozzles are written they replace the single plume from `direction`. `direction` and `thrust` remain those of the whole part and are what the propulsion and attitude analyses read; they do not read `nozzles`.
  Each nozzle is judged as its own cone (`nozzle` in the output rows). The check key stays `obstruction:<carrier>:<part>`: two nozzles that reach the same part give one check that names both, and an acknowledgement covers the pair. `check` reports an empty table (`nozzle.empty`), an unusable name (`id.invalid`), a zero direction, a number that is not finite, a unit of the wrong dimension and a half angle out of range.
  Versions of `fune` without this attribute do not read `nozzles`: their `check` reports `value.syntax`, and they judge only the single plume from `direction`. Do not judge the clearance of a design with nozzles with them.
- **In 3D**: the service reads the cones once (`fune_projection::structure::part_cones`) for the judgement and for the view (`PartRow.cones`), so both have the same apex, axis and half angle. The two differ in these cases, on purpose. A cone with a half angle above 80° is drawn at 80° (a flatter cone cannot be read), while the judgement uses the written angle. A half angle of 90° or more is not judged (the carrier is listed in `skipped_carriers`): such a plume is not drawn, and such a field of view is drawn (at 80°) but not judged. Every attribute with `fov_axis` is drawn as a field of view, but only the `fov_half_angle` of a `star_tracker`, `sun_sensor` or `camera` is judged: an attribute of your own, or `fov_half_angle` on a part of another kind (for example an `antenna`), is drawn but not judged. An antenna beam is judged but not drawn. The layout view draws fields of view ("FoV") and plumes ("Plume") with separate toggles; the drawn length is for display only and is not the range.
- **Not judged**: the carrier's own box, and parts on its mount chain (its mount ancestors, and any part mounted on the carrier). A mount ancestor is judged after all when the apex is written (`cone_apex`, or the `position` of the nozzle) and lies outside its box. Siblings, parts on other branches and deployables are always judged.
  The limit of this rule: a carrier without a written apex, or with one inside the box of its mount, that points into its own mount (for example a thruster that fires through the bus) is not detected through the mount part itself, only through the other parts in the way. The number of boxes skipped for this reason is `parts_in_mount_chain`.
- **Range**: only points within the range of the apex count. The default is the diagonal of the axis-aligned box that holds the boxes of all parts with a usable size, the origins of all carriers and the written apex of every carrier and nozzle (its `position`, or else `cone_apex`), also of one that is not judged and is listed in `skipped_carriers` (a `cone_apex` that nothing uses, because every nozzle has a `position`, is not included), and, for each joint, the sphere about its pivot that the boxes, carrier origins and written apexes it moves can reach (a turn about the pivot keeps the distance to it). The whole sphere is taken whatever the joint's range is, also for a joint whose values cannot be swept; only a `fixed` joint at angle 0, which turns nothing, adds no sphere. No apex is farther than this from any point of a box, at the written pose or at any angle of a joint (joints are swept one at a time), so by default nothing is excluded, in the sweep too. A written range applies to the sweep as it does to the written pose;
  `analysis/structure.toml` `cone_clearance_range = { value = 0.5, unit = "m" }` (`fune set analysis.structure.cone_clearance_range "0.5 m"`) narrows it. `range_is_default` tells which was used.
- **Over a joint range** (§7.12): as in §5.7, the written-pose result is unchanged and each joint with a range is also swept on the grid of the mass properties: the boxes the joint moves, or a carrier on the jointed part (its apex as a point, its axis as a rotation), are turned with `RigidMotion`, and the cone test is repeated at every angle for each (carrier, box) pair in which only one of the two moves. A part that enters a cone only at some angles is listed in `joint_obstructions` (`carrier`, `part`, the joint, the angle intervals, the nearest angle and distance and where they occur; a part that is also in the cone at the written pose appears there only when that changes over the range), with the same check key `obstruction:<carrier>:<part>`, the same verdict and the same acknowledgement. `joint_sweeps` states the step limit. Joints are swept one at a time; without a joint the output is unchanged.
- **Geometry is exact for the box**: the cone is a circular cone (half angle strictly between 0 and 90°) and the box is a convex polytope. The minimum angle from the axis is 0 when the axis ray meets the box, else it is found in closed form on the 12 edges. The minimum distance from the apex to the part of the box inside the cone is the least of
  closed-form candidates (vertices, edge–cone crossings, the foot of the perpendicular on a face, the point of a face where the cone surface has the generator nearest the face normal). Touching counts as a hit (±1e-12 rad). The reported angle is over the whole box, not limited to the range. The error that remains is the box approximation itself, not the geometry.
- **Output**: `cones` (per judged cone: `id`, `nozzle` when the cone belongs to a named nozzle, `kind`, `half_angle`, `axis`, `apex`, `range`, `parts_judged`, `parts_in_mount_chain`, `obstructions` = `part`, `min_angle`, `min_distance`, nearest first), `skipped_carriers`, `skipped` (parts without a size), `range`, `range_is_default`, `parts_with_box`, `cones_judged`, `cones_obstructed`, `checks`.
- **Relation to `aocs.sensor_fov`**: that analysis is the time-domain one (which celestial bodies enter the field of view and the exclusion angles over an orbit); this one is static geometry (which of the spacecraft's own parts block it). They read the same attributes (`boresight`, `fov_half_angle`) and neither feeds the other.

Not modeled: the effect of a plume on what it hits (heating, force and torque, contamination: they need a plume flow model), real shapes (STEP, #344), fields of view that are not circular cones (rectangular fields), and drawing the antenna beam in 3D.

### 5.9 External geometry (`structure.external_geometry`, #388)

`structure.external_geometry` reports the spacecraft's outer shape as the parts' boxes give it: the **projected area** along any direction (boxes hide each other, so the areas are not summed) and the **exposed surface area** (the faces not covered by other boxes).
It is a report: no verdict is produced (one `ok` check with the numbers). The drag area of `orbit.decay` (§5.3) and the aerodynamic and solar-pressure torques of `aocs.rw_unloading` (§5.3) take their areas (and the torque arm) from the same geometry; the launch envelope (§5.6) takes the stowed envelope from the same boxes under a configuration, and the thermal enclosure still uses the root box. The boxes are the same oriented boxes as §5.7 (`fune_projection::structure::boxes`, so the configuration in effect is followed), with the same skip of parts without a `size`.

- **Projected area**: the silhouette of an oriented box along a direction is the convex hull of its 8 projected corners (a hexagon at most; a rectangle along a face normal, a segment edge-on). The projected area is the **exact area of the union of the silhouettes**, by a slab sweep in `sat_astro::math::planar`:
  the plane is cut at every vertex ordinate and every edge-crossing ordinate, inside a slab each silhouette is a trapezoid and their order does not change, so the union of intervals gives the area and the first moments in closed form (the trapezoid rule and Simpson's rule are exact on linear widths).
  There is no grid and no resolution parameter; shared edges, coincident and identical boxes, edge-on plates and nearly parallel edges are handled by the same code and the result does not depend on the order of the parts. A part hidden inside others needs no classification: the union hides it.
- **Centre of the projection**: `Projection.centre` is the centroid of the union expressed as a **point in body coordinates on the plane through the body origin perpendicular to the direction** (its component along the direction is 0). The lever arm about the centre of mass is the difference between this point and the centre of mass projected onto the same plane;
  only the components perpendicular to the direction matter. The silhouette along `−d` is the same point set as along `d` (the same orthogonal projection), so the area and the centre are equal for opposite directions.
- **Mean over all directions**: `A(d) = A(−d)`, so the mean over the sphere is an integral over a hemisphere. `DirectionSet::standard` is a product Gauss–Legendre rule: 12 polar nodes on `[0, π/2]` (with the `sin θ` weight; the integrand is smooth in θ) × 8 nodes in each of the 4 azimuth quadrants (the kinks of a box's `|dx|`, `|dy|` lie on the quadrant boundaries) = **384 directions**.
  Measured against the closed form of one convex box, `(xy + yz + zx) / 2`: about 1e-15 relative for an axis-aligned box, and at worst about 1e-3 over 40 random orientations (the kinks of a rotated box do not lie on the quadrant boundaries; the error falls roughly with the inverse square of the node count: 3e-3 at 192 directions, 1e-3 at 384 here).
  This one set is the only one (the mean projected area for the drag, the minimum, maximum and mean of the report). Cost in a release build with 41 boxes: about 0.09 ms per direction (hidden boxes are skipped when they lie inside another box with no tolerance, which does not change the union), about 40 ms for all 384 directions, and about 0.25 ms for the whole exposed surface.
  An `#[ignore]`d test (`cost_of_the_projection_on_forty_boxes`) records it.
- **Exposed surface area**: for every face of a box (a rectangle), the other boxes are cut by the face's plane. A box that crosses the plane covers its cross-section; a box that touches the plane within 0.1 mm covers the contact set (a face of it, an edge or a point). The cross-sections are clipped to the face and united with the same planar union; the exposed part is the face area minus that union (a remainder below 1e-12 of the face counts as fully covered).
  Totals are given overall, per part, and per face direction. The direction is the body axis along which the face normal has its largest component (±X, ±Y, ±Z): exact for axis-aligned boxes; for a rotated box the face goes to the nearest axis (the sum is unchanged), and a normal exactly between two axes goes to the lower axis (x before y before z).
  Two boxes glued face to face lose the contact rectangle twice; a panel that covers a face exactly leaves that face with 0.
- **Internal parts** (tier 1): a part whose 8 corners lie inside another single box (with 0.1 mm of tolerance) is internal. It is listed (`internal_parts`, with the box that holds it), and it is not counted in the exposed area (neither its faces, nor as a cover). Two boxes that contain each other (the same box twice) leave the one that sorts first. The projected area needs no classification. When coplanar faces point outward in the same direction, their shared exposed area belongs to the part whose ID sorts first.
  Not done: tier 2 (silhouette invariance over the direction set). A part enclosed by several boxes together, but by no single box, is still counted as exposed where its faces are free of other boxes.
- **`count` > 1**: the copies share one pose, so the part is one box and is counted once (listed in `repeated`). **No `size`**: listed in `skipped` (the same rule as §5.7). With no box at all the analysis reports a missing input (`a part with a size`).
- **Output**: `projected` (X, Y, Z: `area`, `centre`; +/− directions are equal), `mean_projected_area`, `min_projected` and `max_projected` (`area` and the `direction`; the extremes over the direction set and the three body axes: `directions_measured` in all, so the maximum is a lower bound and the minimum an upper bound of the true extremes),
  `exposed_area`, `exposed_by_direction` (−X, +X, −Y, +Y, −Z, +Z), `exposed_by_part`, `internal_parts`, `skipped`, `repeated`, `parts_with_box`, `checks`.

- **Lit fraction of a face (shadowing, #424)**: the fraction of a box face that a distant source (the Sun) can see, with the shadows of the other boxes removed (`sat_analysis::structure::external_geometry::lit`; **the shadow of one box on another is only computed here**; solar generation (§5.5) and the thermal outer surfaces (§5.2) use the same function). It is not part of this report's output.
  For a face `F` (outward normal `n`) and a direction `d` from the face toward the source: (1) if `n·d ≤ 0` the face receives no light (lit fraction 0, the usual back-face rule; a box never shades its own faces); (2) every other box is cut by the plane of `F`, and the part on the source side of the plane is projected along `d` onto the plane (a point at height `h` lands `h·tan θ` aside; the convex hull of the projected corners and of the edge crossings with the plane is the shadow polygon);
  (3) the polygons are clipped to the face rectangle and united by the same planar union (`sat_astro::math::planar`); the lit fraction is `1 − shadow area / face area` (1e-12 snapped to 0 or 1). No grid and no new clipper; the Sun is a point source (no penumbra from its 0.27° radius).
  **Flush rule**: a box that does not rise more than 0.1 mm (`SURFACE_TOLERANCE`) above the face's plane is not an occluder. A neighbour in the same plane, and the panel behind a cell mounted on it, never shade the face; a box that rises above the plane (even if its base is below it, as an embedded part) does.
  **Footprint rule** (`Footprint`): a part that sits on the face covers the face under it: a box that touches or crosses the face's plane (within 0.1 mm), or a part whose mount chain (`mount_ancestors`) includes the face's part (the mount decides, not the tolerance: in the demo a cell is mounted 0.45 mm above its panel's box). For a **solar cell** (`Blocks`) that area is dark. For a **thermal outer surface** (`Credited`) the area under a part **mounted on the face's part and without a surface of its own** stays lit (a mounted part that has its own surface is not credited: it covers the face and shades it, #472), because the surface's optical properties stand for the surface including what is mounted on it (the existing convention that the cells on a panel are counted through the panel's surface), so the area under such a part (its orthogonal projection on the face) is credited and only the shadow that reaches beyond it is subtracted. The credit means only that the mounted part's own shadow does not darken its owner: the shadow of another part falls over the credited area as anywhere else, even when that part has a credited footprint of its own (a folded paddle above the cells darkens the panel under them). A part that merely touches the face without being mounted on its part is a **cover** (#446, §5.2 "Covered faces"): its contact area is dark, and the surface stops exchanging with the environment there.
  A face is the box face whose normal best matches the part's written normal (`cos ≥ 0.999`, about 2.6°); a part with no box, or a normal that matches no face, is not shadowed (lit fraction 1) and is listed in the report's `unshadowed`. Results are cached per direction (`direction_key`, components rounded to 1e-12), so a fixed Sun direction is solved once.

- **Shaded or covered but not absorbed (thermal)**: the thermal `shadowing` output lists `casters` (parts that cast a shadow on a reported face in some sunlit sample), `coverers` (parts that cover a reported face, #446) and `lost`: `parts` (the casters and coverers that have **no outer surface of their own** in the network), `power` (the absorbed heat, summed over all surfaces, with only the shadows and covers of parts that have a surface, minus the same with all shadows and covers; an orbit mean for `OrbitAverage`, a sample mean in `thermal.transient`) and `fraction` (`power` / absorbed heat with all shadows and covers).
  **With plate subdivision (§ "Temperature distribution inside a plate")** (#456) the lit fraction, the covered fraction and the facing share of the plate's two big faces are computed **per cell**: each cell is a rectangle on the face, the shadow, cover and footprint polygons are cut by it and united exactly as for the whole face (no sample points: the lit fraction of a cell is the exact area of the rectangle not covered by the union of the polygons), and the facing view factor is that of the cell rectangle. A shadow edge across a plate shows in the cell temperatures; the cells' direct-solar input sums to the whole-face value (exact to rounding for shadows and covers; the facing factor to quadrature error). The cell of a design without `[subdivide]` is the whole face and runs through the identical code, so its numbers do not change. The per-part `shadowing` report stays one entry per part (whole face). The edge faces of a plate are not split.
  A part with no area and optical properties intercepts sunlight but absorbs nothing in the model, so that heat disappears (and so does the albedo and infrared of the face it covers, §5.2 "Covered faces"). `lost.power` is the part of that heat taken by parts **without** an outer surface: the absorbed heat with only the shadows and covers of the parts that have a surface, minus the absorbed heat with all of them (a part with its own surface absorbs what it intercepts, so it loses nothing; `LitSurfaces::lit_surfaced_only`). When `parts` is not empty and `fraction` (`power` / the absorbed heat with all shadows and covers) exceeds `SHADOW_LOSS_WARNING_FRACTION` (2 %, defined only in `thermal::orbit_heat::external`), the analysis adds a warning check (key `shadow_loss`; `thermal.steady` gives one check, for the case with the largest fraction). The remedy is to give the shading part an external surface (area, normal, absorptivity, emissivity) or to lump it into the surface it covers.

Not modeled: real shapes (STEP, #344), penumbra from the Sun's disc, and a drag or reflection coefficient that depends on the face (the per-face coefficients of #424 are not part of this change).

### 5.10 Finite-element modal analysis (`structure.modal_fem`, #370)

`structure.modal_fem` meshes the panels of the design into flat shell elements (one common grid per body axis, so panels that share an edge or meet at a T-junction are joined at shared nodes; panels that are not aligned with the body axes get their own grid), optionally adds the frame as beam members along the edges of its box, and returns the lowest natural frequencies of the whole body
with each mode's effective mass fraction per axis and class (rigid, axial, lateral, local). It is a **launch analysis**: parts are placed in the launch configuration (§7.11), so a deployable is a lumped mass at its stowed pose like any other part (nothing stowed-specific is built).
It is an order-of-magnitude and trend tool, not a detailed model. How the model is built from the design (`fune_projection::structure::modal_fem`):

- **Panels.** Every part of role `panel` is a rectangular mid-surface: its box centre is the centre, the thinnest box extent is the normal, the other two extents are the sides, `thickness` and the material (`analysis/structure.toml`, read by the same code as `structure.modal_estimate`) give the stiffness.
  A panel whose box follows the body axes (a multiple of 90°) is meshed on the common grid. **A panel whose box is turned by any other rotation is modelled too** (see *Skewed panels* below). Joints are found from sizes and positions with a tolerance (`joint_tolerance`) and listed in `joints`. When it is not written, the tolerance is the larger of 1 mm and half the thickest panel thickness + 0.5 mm, so that thick plates butted together (edges half a thickness from the neighbour's mid-surface) are joined; a written value is used as it is. A panel that shares no node with any other panel or frame member is reported in the `checks` of the result.
  If a panel has a `mass`, the mass matrix uses it times `count` (a lightened panel; `mass = 1 kg` and `count = 2` pass 2 kg to the analysis) while the stiffness still comes from Young's modulus, Poisson's ratio and thickness, not from density; otherwise the mass is density × thickness × area × `count` (the stiffness does not change with `count`). A `mass` that cannot be read (an unknown unit) is a missing input, not an absent mass.
- **Frame.** Parts of role `structure` are read by `fune_projection::structure::modal_fem::frame`. **Without** the optional attributes `member_width` (outer side of a square section, mm) and `member_wall` (wall thickness, mm; no wall means a solid bar) the frame adds **mass only**, spread over the whole model in proportion to the area each node carries (it is "frame stiffness not modelled": no `frames` entry appears in the output, and the frequencies tend to be on the **low** side).
  **With `member_width`** the frame also needs its `size` (the box; its sides must follow the body axes) and a `material`, and it becomes **beam members along the 12 edges of its box** (the rails and end-frame members of a CubeSat-like structure). A frame reads only the material's Young's modulus and Poisson's ratio (its mass is written, so no density is needed). A `member_width` or `member_wall` that is written but cannot be read (an unknown unit) is a missing input, not an absent section:
  - *Nodes.* No new nodes: the members join the existing mesh nodes that lie on each box edge (within the joint tolerance), in order along the edge, one beam element between neighbours. An edge with fewer than two nodes (no panel runs along it) is **not** a member and is listed in `frames[].unmodelled_edges` (as `+x +y`: the two faces that make the edge).
  - *Element.* A 2-node Euler–Bernoulli beam (6 degrees of freedom per node, shear deformation neglected: the members are slender), cubic bending, linear axial and torsion, square section: solid `A = a²`, `I = a⁴/12`, `J = 0.1406 a⁴`; tube with wall `t`: `A = a² − (a − 2t)²`, `I = (a⁴ − (a − 2t)⁴)/12`, `J = t (a − t)³` (thin-walled closed section). `E` and `ν` come from the frame's material (the same lookup as the panels, `structure::panel::properties`). The section sits on the panel mid-plane edge (no eccentricity) and the beams are added on top of the panels (the small overlap of the rail and the panel edge is not removed).
  - *Mass.* The frame's `mass` attribute (× count) is the frame's mass; the section only gives stiffness (the same convention as a panel's `mass`). It is spread over the members in proportion to their length, half on each end node, so the total is preserved (a test checks it); members have no rotary inertia. A frame with no member (every edge unmodelled) puts its mass over the whole model like a mass-only frame, so the mass is never lost.
  - *Output.* `frames[]` (`id`, `members`: beam elements, `edges`: box edges modelled, `unmodelled_edges`, `mass`) appears only when a frame with a section is in the model.
- **Mounted parts.** Every other part with a `mass` is a lumped mass (mass × count) at the part's origin (its centre of mass in this model), tied rigidly and spread over the projection of its `size` box when the box follows the body axes. **Where it is tied** is decided in this order:
  1. the `tie` setting (a panel);
  2. the nearest panel **or frame with members** in the part's mount chain (a part mounted on a panel is tied to that panel; a part mounted on a frame that has a section is tied to the frame's members);
  3. otherwise the **nearest panel(s)** (found by the analysis). Panels whose distance is within the joint tolerance of the nearest one are all nearest: the part's mass is **split equally** among them
     (a part midway between two panels gives each half), so no panel is favoured by ID order. A `tie` or a mount on a panel always means exactly one panel.
  A frame whose members could not be built (every edge unmodelled) is skipped in step 2, so a part on it falls to step 3.
  - *Tie to frame members* (`sat_analysis::structure::modal_fem::frame_tie`). For a point `p` (the part's position; with a `size` box, 5 × 5 × 5 points over the box, each carrying an equal share), find on each modelled box edge the closest point `qₑ` (within the nodes' extent) and its distance `dₑ`. Choose the pair of edges that minimises `dᵢ + dⱼ + dist(p, segment qᵢqⱼ)` (ties go to the edge listed first: axis `x`, `y`, `z`, then the faces in the order `−`, `+`), project `p` onto the segment and give `qᵢ` the share `1 − s`, `qⱼ` the share `s`; each point is then spread linearly over the two nodes that bracket it on its edge.
    The total mass is preserved exactly and so is the first moment about the **projected** point: if `p` lies on the segment (for example a part on a face midway between two rails) its centre of mass is unchanged; otherwise only the offset perpendicular to the segment is dropped, the same kind of simplification as projecting onto a panel. Rotary inertia of the offset is not modelled.
  `attachments` has one row per part and tie target: the panel (or, for a tie to members, the frame in `panel` and the box edge in `edge`), the distance, `share` (the fraction of the part's mass, 1 unless split or spread over several edges) and `automatic` (true for the nearest-panel choice and for every tie to members, whose nodes the analysis picks).
  A part that is far from its panel puts its mass at the nearest point of the panel; the rotary inertia of the offset is not modelled.
- **Skewed panels.** A panel whose box is not aligned with the body axes is meshed on **its own uniform in-plane grid** (cells of at most the mesh size; `fune_projection` passes the box pose as `orientation`) and placed in the body frame by that pose. Each shell element is formulated in the panel plane and its stiffness matrix is rotated to the body axes (`assemble::to_global`: the same step the axis-aligned elements and the beam members go through, where the rotation is a permutation of the axes), so a rigid rotation of a panel or of the whole structure does not change the frequencies (checked to 1e-7 against the axis-aligned model in the tests; the drilling penalty is formulated about the panel normal and rotates with the element).
  The actual grid spacing in each in-plane direction must exceed the joint tolerance.
  Nodes that coincide (within the joint tolerance) with a node of another panel are **shared**; that is the only way a skewed panel is joined: where its edge lies along another panel's surface and the grids do not match, the panel is **not** tied there (a general node-to-surface tie is not built). The output says so, per skewed panel in `skewed_panels[]`:
  `joined_edges` (all nodes of the edge are shared with another panel), `partly_joined_edges` (some are, for example only the corner) and `unjoined_edges` (none are: a free edge, or a joint whose grids do not match). A panel with four unjoined edges is a mechanism (its rigid-body modes are reported). Skewed panels are not checked for overlap with other panels.
  Lumped masses are tied to skewed panels like any other panel (projection onto the panel plane in its local axes, the footprint projected onto the in-plane axes).
- **Mass.** The model mass is the **bare** mass (no growth allowance, no propellant, which is not a part): the sum of mass × count of all parts that have a `mass`. For the demo it equals the mass budget's bare dry total.
- **Constraint.** `launch_constraint` (§5.6): `base_fixed` fixes all degrees of freedom of the nodes on the face; `rails` fixes the four edges parallel to the launch axis (body z) laterally and the eight corners along it (a CubeSat dispenser);
  `tabs` fixes the translations of the two edges of the face parallel to the launch axis; `fixed` fixes the translations of the nodes on the face (rotations free); `free` has no constraint (tests and diagnostics; the rigid-body modes are reported as `rigid`).
  There is no default: without a support type the analysis is a missing input. With `tabs`, each edge needs at least one node within the support selection tolerance.
- **Settings** (`analysis/structure.toml`, all optional; `fune set analysis.structure.modal.mesh_size "20 mm"`):

  ```toml
  [modal]
  mesh_size       = { value = 20.0, unit = "mm" }   # element size; default min(shortest panel edge / 4, 25 mm)
  joint_tolerance = { value = 1.0, unit = "mm" }    # edges and planes closer than this are the same; default max(1 mm, half the thickest panel + 0.5 mm)
  [modal.tie]
  OBC = "PANEL_MZ"                                    # part -> panel; overrides the mount chain and the nearest panel
  ```

  A `tie` that names a part that does not exist or something that is not a modelled panel is a missing input at that setting. A rename of a part or panel does not rewrite `tie` (the check at analysis time catches it).
  Pairs of panels that must not be joined are not supported yet.
- **Mode shapes.** The analysis can also return the shape of each computed mode, for display. Ask for it explicitly; the default output does not contain it (it is about 290 KB for the demo, 6 modes, against about 32 KB for the result without it):
  `fune analyze structure.modal_fem --json --detail`, or `POST /analyses/structure.modal_fem` with `{ "detail": true }` (both call `analysis::run_analysis`). The result then has a `detail` field of the type named by `detail_type` in `fune analyze ls --json` (`ModalFemShapes`):
  `mesh` (`nodes`: positions in the body frame in m; `groups`: for each panel its `id` and the node indices of its quadrilaterals, counter-clockwise about the panel normal; `lines`, present only when a frame has members: the end nodes of each beam element), `normalization` and `modes` (for each mode, the `index` that matches `modes[].index`,
  `displacement`: the nodal translation (x, y, z) for each node of `mesh.nodes`, and `magnitude`: its norm). **Normalization** `max_translation`: the eigenvector is scaled so the largest nodal translation magnitude is 1, so a shape is dimensionless and only its form is meaningful (not an amplitude); the sign is fixed (the first component that is at least 99 % of the largest is positive).
  Rotations are not returned, and the lumped masses are not drawn. The GUI draws it in the row of the analysis (Structure page): the undeformed mesh as faint lines and the deformed mesh coloured by `magnitude` (the frame's members are drawn as lines in the same faint style, not coloured); the amplitude slider and the animation are display settings only (position = node + scale × displacement).
- **KPI.** `first_frequency`: the lowest non-rigid mode (it may be a local mode such as a panel carrying heavy parts; the output separates `lowest_lateral` and `lowest_axial`). There is no verdict of its own: `structure.launch_fit` takes the lowest global lateral and axial modes (and the searched range) and compares them with the launcher's minimums (§5.6).

Known biases: **without a member section** the frame stiffness is omitted (frequencies low); **with one** the members are straight beams of one square section along the box edges, with no eccentricity to the panels, no shear deformation, and any stiffness of the real corner joints is rigid (frequencies tend high compared with bolted joints); parts are tied rigidly at one point or one projected area (a heavy part on a thin panel gives a low local mode), the tie to members drops the offset from the segment of the two chosen edges, the nearest-panel tie is a modelling choice made by distance only, the joints between panels are rigid, and the joints of skewed panels exist only where nodes coincide.

### Part shape (`shape`, `shape_axis`)

A part's `size` is its bounding box. The optional enumeration attribute `shape` says what fills the box: `box` (the default when not written, so existing designs read as before), `cylinder` or `sphere`. For a cylinder, `shape_axis` (`x`, `y` or `z`; default `z`; the part's own axes) is the axis: the height is `size` along it and the diameter is the other two sides (an elliptic cylinder if they differ; a sphere is an ellipsoid if the sides differ). An unknown value reads as a box. **`size` is always the whole bounding box of the shape.** The 3-D view and `structure.mass_properties` use the shape (and so does every analysis that takes the inertia from the shared mass properties: the attitude analyses, e.g. `aocs.slew_time` and the gravity-gradient torque, change with the inertia of a cylinder or sphere) (`fune_projection::body_boxes::shape_of`, `sat_analysis::structure::BodyShape`); every other analysis (interference, launch fit, outline, thermal, aerodynamic and solar areas, the coarse FEM) uses the bounding box, so a cylinder or sphere is treated slightly larger there.

### Shape file (`shape_file`, `shape_file_rotation`, `shape_file_offset`)

A part can name a GLB file (binary glTF 2.0) that shows its real shape. The file is in the design's `shapes/` directory, and `shape_file` is its name, for example `stt.glb` (letters, digits, `_`, `-` and `.`; no subdirectory). A catalog item can set the attributes too; the file is always looked up in this design's `shapes/`. **The file is only a picture for the 3D view: no analysis reads it**, so `size` and `shape` are still needed.

- **Axes.** glTF has Y up. The view turns the file back to Z up, so a file exported from CAD has the CAD's own axes. `shape_file_rotation` then rotates it about the part's x axis, then y, then z.
- **Position.** The center of the file's bounding box, after the rotation, is put at the part's origin (the center of `size`). `shape_file_offset` moves it from there along the part's axes.
- **Limits.** At most 64 MiB and 1,000,000 triangles. The file must contain everything it needs: references to other files or URLs are not followed. Draco and meshopt compression are not supported. Colors, textures and animations are ignored; the part is drawn in the color of its subsystem, temperature or finding. Edge lines are not drawn for a file with more than 100,000 triangles.
- **Problems.** If the file cannot be drawn, the part is drawn from `size` and `shape`, and the page says why. The same happens when a side of the file's bounding box differs from `size` by more than a factor of 1.25, which usually means a wrong unit or rotation.
- **Revision.** `shapes/` is part of the design and belongs in git, but it is not part of the design's revision, and the edit history does not cover it. Do not put a vendor's CAD data in a public repository without permission; the converted file counts too.

Not supported yet: importing STEP (#344), uploading from the GUI, and shape files in shared catalogs.

## 6. Product tree and mounting

### 6.1 Two hierarchies

A part has two parents: "which subsystem it belongs to (function)" and "where it is attached (physical)".
An RW belongs to AOCS, but is physically attached to the -Z panel. Trying to express both with a single tree distorts one of them.

- **Product tree (function)** = the directory structure of `parts/`. Used for comparison with allocations and for budget aggregation.
- **Mount hierarchy (physical)** = each part's `mount` (the mounting target part and mount point). Used for 3D placement, center-of-mass and inertia computation, and thermal contact.
- Positions are written only as values relative to the mount point. If you move a panel, the parts attached to it move too. Body-frame coordinates are derived in Resolved.

### 6.2 Directory rules

There is just one rule. **A directory alone is a grouping (Group); if a file with the same name exists, it is itself also a part (a physical assembly).**

```
parts/
├── aocs/              functional grouping: a directory only (no file needed)
│   ├── RW_X.toml
│   └── STT.toml
└── power/
    ├── BAT.toml
    ├── SAP_PX.toml    physical assembly: an ordinary part file (mass, mount, mount points)
    └── SAP_PX/        a directory of the same name = child parts of SAP_PX
        ├── CELLS.toml
        └── HINGE.toml
```

- A Group's ID is its directory name. It must be unique within the same namespace as part IDs. Two directories of the same name in different places (`parts/power/spares/` and `parts/payload/spares/`) are one group ID, so reading reports `id.duplicate` for the second; the parts below it are still shown under the first.
- A Group has neither mass nor mounting. The subsystem directory names are `aocs`, `cdh`, `comm`, `payload`, `power`, `propulsion`, `structure` and `thermal`. Any other top-level folder (a mechanism or harness assembly, say) is allowed and only reported as an `info` diagnostic `part.system_dir` that lists the subsystem IDs.
  **"Subsystems that own analyses" and "top-level folders of the product tree" are separate sets.** The first (`AnalysisSystem`, returned as `DefsView.systems`) is the key of analyses, settings, allocations and colors and is fixed in code; the second is free. The link between them is only `Design::system_of` (location, then the kind's role, then none): parts under a non-system top-level folder belong to a subsystem only through their role, and otherwise go to the "Other" row of a budget. IDs of nested assemblies and folders are arbitrary.
- A part's subsystem is decided only by `Design::system_of`: the top-level subsystem of its location → the subsystem of the kind's role (`role_system`, including inheritance) → `None`. Parts directly under `parts/` are also allowed, and belong to a subsystem if they have a role.
- A subsystem's display name is the built-in vocabulary `labels.section` (Japanese and English). It is not overridden by the project. The API's `PartRow.system` is `System | null`, and the tree and budget rows also return `system` and the Japanese and English display names. The Web's colors look this subsystem up through the single mapping in `lib/systems.ts` (those without a subsystem get the neutral color). Allocations are written in `budget/allocation.toml`.
- A physical assembly (`SAP_PX`) has its own mass, mounting target and mount points, and child parts attach to the assembly with `mount = { on = "SAP_PX", … }`.
  In the budget, "the assembly itself plus the sum of its child parts" is the assembly's mass.
- Moving a part to another grouping moves the file, and git shows it as a rename.
- **Grouping parts of one subsystem** (say the three reaction wheels as `RW` under `aocs`): `fune part mv RW_X aocs/RW` moves the part into the folder `parts/aocs/RW/`, creating it if it does not exist. The destination is a path of IDs, outermost first
  (`aocs/RW`, or `aocs/RW/pair` for a deeper group); the first ID must already exist, and a new group goes under a subsystem or another group, never under a part, and the last ID must not be an existing part (the move is refused: it would turn that part into an assembly; move into an assembly with `fune part mv GPS STT`, without a path). `fune part add RW_W --kind reaction_wheel --group aocs/RW` creates a part in it, and a bare ID (`--group RW`) still means an existing node.
  Move parts back with `fune part mv RW_X aocs` (the last part to leave removes the empty folder); `fune part rename-group RW WHEELS` renames the group. In Ops the same thing is `MovePart { id, to: "RW", under: ["aocs"] }` and `CreatePart { group: "RW", group_under: ["aocs"] }`.
  Grouping changes neither a part's ID, its subsystem nor any analysis or budget number: only the file path (`PartRow.dir`, `parent`) and the product tree change. A group has no display name of its own (the folder ID is shown); IDs of groups and parts are in one namespace, so a group cannot be named like a part.
  The Components page has the same operations: "Group…" in a part's header (the checked parts of the same parent), and rename and ungroup on the frame of a group in the overview.
- `CODEOWNERS` can assign review owners per directory.

## 7. modes / nets / harness

### 7.1 Placement principle

- **Information complete within a single part** (mass, which net a port belongs to, and so on) is written in the part file.
- **Things that span several parts and have their own names or attributes** (modes, nets, harnesses) get their own directories.
- **References are by ID.** Part IDs are unique overall, so a part can be pointed to as `RW_X` from any directory.
- `nets/` and `harness/` are laid out flat. Only `parts/` gives directories the meaning of "parent".
- **Placement of a part** (`[mount]`, `mount_points`, `[pose]`). A part with a mount is placed by its `[pose]` relative to the mount point of the part it is mounted on (the point's own pose, or the origin and no rotation when no point is given). A part **without** a mount (a root) is placed by its `[pose]` in the **body frame**: its position and orientation are the root's own place in the vehicle, and not written means the origin with no rotation, exactly as before.
  The body-frame pose of any part is one composition (`Resolved::pose_chain`, composed by `fune_projection::pose`) that starts with the root's `[pose]` and follows the mounts down, so children follow a moved or rotated root, several roots can sit at their own places, and everything that reads body poses (mass properties, interference, cone clearance, thermal surface normals, solar panel normals, thrust directions, the 3-D view) follows without a second composition.
  The body origin is wherever the design puts it: a dummy "origin" part whose centre happens to be the origin is not needed. The "root = vehicle outline" rule of the analyses is a separate matter (§5.3).
  `fune part place <ROOT> --root --position … --rotation …` (or the GUI's placement fields with no mount target) writes the root's `[pose]`; the same command with `--root` also un-mounts a mounted part, so un-mounting and giving the body pose are one command.
  Placing in vehicle coordinates (`--body-pos`, `POST /parts/{id}/place_body`, the 3-D drag) goes through the same inverse for a root, where the mount frame is the body frame itself, so the requested pose is written as the root's `[pose]` unchanged.
  *Change in behaviour:* a root's `[pose]` used to be ignored; a design that has one written now has it applied (numbers change). Designs whose roots have no `[pose]` are byte-identical in files and numbers.
- When placing a part in vehicle coordinates, use a length unit. The default is metres. If the caller omits a base revision, the edit checks against the revision taken for the coordinate conversion. A revision mismatch prevents the edit from being saved.
- **Mount load data** is optional on the carried part in `[mount.load]`. `fastener_count` is a positive integer. `allowable_shear`, `allowable_tension`, `ultimate_shear` and `ultimate_tension` are forces per fastener. `allowable_moment` and `ultimate_moment` are whole-connection bending moments. If a moment allowable applies under lateral load, the analysis requires a moment arm for the mass the connection carries. Each allowable is a positive quantity with units. `allowable_*` represents yield and `ultimate_*` represents ultimate load. Pose edits preserve the load data when the mount target and point stay the same. A different target or point starts a new connection and clears those values.
- **Joint of a part** (`[joint]`, §7.12). A part may carry one optional one-axis joint: a rotation about an axis whose angle is given by a law (follow the Sun, no faster than an optional drive rate limit, or a fixed angle) at each time, on top of the pose in effect (the written `[pose]` or a configuration's). The power analyses use its angle (solar incidence and shadows between parts), the thermal analyses use it for the external heat (direct solar, albedo, planetary infrared, the direct-solar shadows between parts, the covered and facing faces and the emission to space), the sensor field of view uses it for the boresight of the sensors the joint moves (the part itself and what is mounted on it; a sensor that no joint moves keeps its written boresight), the mass properties apply a `fixed` angle and report the envelope over the range of a tracking joint, the attitude analyses (slew time, reaction wheel unloading frequency) take the worst case from it, and interference and cone clearance sweep the range for overlaps and cone intrusions at other angles; everything else keeps the written pose.

```
my-sat-design/
├── parts/      the parts themselves          ports point to nets
├── modes/      operating modes               → refer to parts (part → state)
├── nets/       electrical connections        ← referred to from parts' ports
├── harness/    cable segments (physical)     → refer to parts' ports and nets
└── cases/      analysis cases                → refer to modes (mode time series)
```

### 7.2 modes/: one file per mode, a "part → state" table

The display order is placed in `[modes] order` of `fune.toml`. Modes in the list come in the specified order, and unspecified modes follow in ID order.
If omitted, ID order is used. An ID that does not exist yields a `check` warning. In canonical form, `[modes]` is omitted when the actual order equals ID order
(a list containing a nonexistent ID is kept so that the warning remains). Renaming also rewrites the list, and deleting removes the mode from the list. Adding appends to the end when a list exists.

Move with `fune mode move <ID> --before <ID> | --after <ID> | --first | --last`.
The GUI column headers' "Move left" and "Move right" also use the same service function through `POST /ops/from_command`.
The source of truth for display order is `Design::ordered_modes`. The mode table, the CLI listing and the analyses' mode columns use this order, and the Web does not reorder.

```toml
# modes/NOMINAL.toml
label       = "Nominal"
description = "Standby in nadir pointing. Communication only while visible"

[states]
BAT    = { state = "on" }
HEATER = { state = "off" }
OBC    = { state = "on" }
PCDU   = { state = "on" }
RW_X   = { state = "on" }
RW_Y   = { state = "on" }
RW_Z   = { state = "on" }
STT    = { state = "on" }
TRX    = { state = "rx", duty = { tx = 0.1 } }
```

- `state` is chosen from the equipment states defined by the catalog (kind). Power values live on the catalog side and are not written here.
- `duty = { tx = 0.1 }` means "10% of the orbit in tx, the rest in the base state (rx)".
- A mode's power consumption is derived as the sum of "each part's power per state × time fraction". In the GUI it is edited in a "part × mode" table.
- A part not written in the table is not treated as 0 W; an "unspecified" warning is issued instead, with the command that sets it. `fune mode add <ID>` writes an empty table (every part unspecified) unless you ask: `--from <MODE>` copies a table, and `--fill <STATE>` gives every part whose kind has that state (usually `off`) that state, so a default is never assumed silently.

Part redundancy and a mode's active count are written as follows.

```toml
# parts/aocs/RW.toml (fields of other parts omitted)
count = 4
redundancy = "warm"
```

```toml
# modes/NOMINAL.toml
max_duration = { value = 90.0, unit = "min" }

[states]
RW = { state = "on", active = 3, spare_state = "idle" }
HTR = { state = "off", duty = { on = 0.2 } }

[eclipse]
HTR = { state = "on" }
```

- `active` is at most `count`. Omitted means all units. To write it explicitly, `redundancy = "cold"` or `"warm"` is required.
- Active units follow `state` and `duty`, and the remaining units are always in the spare state. A cold spare is in the built-in stopped state `STATE_OFF`.
  A warm spare is chosen from `spare_state`, then the kind's vocabulary entry `standby`, then `idle` (`WARM_SPARE_DEFAULT_STATES`). If the spare state cannot be determined, or is not in the vocabulary, it is an error.
- `[eclipse]` replaces the whole assignment of each part written there, during eclipse only (fields such as `active` and `duty` are not inherited individually).
  Parts not written use `[states]`. An override target absent from `[states]` is a warning, as with unspecified, and is not added to the analysis.
- `[joint.<PART>]` replaces the joint law of a part while the mode runs (§7.12).
- `when` and `start` (timing of the longest-duration evaluation; §5.1) are optional; `start.offset` is dimension-checked as a time.
- `max_duration` is dimension-checked and shown in the CLI listing and the GUI's mode header. `power.energy_balance` judges by running this mode for the maximum duration
  on top of the base mode (§5.1). It does not affect the analysis span or the mode's time fraction (`mode_share`).
- Counts are evaluated only by `sat_analysis::modes::counted_states`. Power is "active units × the state's average power + spare units × the spare state's power".
  `power.mode_load.total` is for sunlit, and `total_eclipse` for eclipse (with growth margin, `*_with_growth` respectively).
  `power.energy_balance` uses these sunlit and eclipse loads. C&DH counts the same number of units from the sunlit assignment.
- The thermal mode load uses the same count evaluation. At this stage it uses only the sunlit assignment, and changes in heat dissipation due to eclipse overrides and orbit averaging are not handled.
- The CLI is `fune set RW.redundancy warm`, `fune mode set NOMINAL RW on --active 3 --spare-state idle`, and
  `fune mode set NOMINAL HTR on --eclipse`. `fune mode unset NOMINAL HTR --eclipse` returns to inheriting the sunlit assignment.
  `fune mode duration NOMINAL --max-duration "90 min"` writes the duration, and omitting the flag removes it.
  HTTP turns these into Ops through the existing `/ops/from_text` and `/ops/from_command`.
- In the GUI, the active count and spare state are changed in the edit field of a mode-table cell, and the override is saved in the separate "Eclipse state" field.
  The redundancy scheme is chosen in the basic fields of the part detail, and the maximum duration is edited in the mode header.

### 7.3 nets/: one file per net, only the net's own properties

```toml
# nets/P12V_AOCS.toml
kind   = "power"
label  = "AOCS 12 V rail"
source = "PCDU.OUT3"
rail   = { value = 12.0, unit = "V" }
limit  = { value = 2.0, unit = "A" }
```

```toml
# nets/CAN_BUS.toml
kind     = "data"
label    = "System CAN"
protocol = "CAN"
bitrate  = { value = 1.0, unit = "Mbit/s" }
master   = "OBC.CAN1"
```

Which parts are connected is not written on the net side but on the ports of the parts. Adding a part does not rewrite a shared file, so no conflicts arise.
The system diagram is built and drawn from "the nets plus each part's ports".

- `source` and `master` (and the harness's `from` and `to`) are written as a `"part.port"` string and become a `PortRef` (part ID and port name) when read.
  If it is not in this form, the file is not read, as an error in the file's shape (`toml.schema`, with line number). Whether the part and port exist is checked by `fune check`.
- `regulated` (optional, `true` or `false`) says whether the voltage of a power net is regulated. Without it, a net with a `rail` is taken as regulated, except one whose source is a battery or that a solar panel is on. Write `regulated = false` for an output that passes the battery voltage through and still has a nominal `rail`. It decides the class of the net in the system diagram and the voltage column of the power channel table ([report.md](report.md#power-channels)); no analysis reads it.
- `note` (optional) is free text, the remarks of that table.
- A **return (GND) net** is one with `kind = "power"` and `rail` of 0, or one whose ID contains the word `GND` or `RTN` (words separated by `_`; case-insensitive)
  (`fune_model::design::Net::is_return`). In the system diagram it is drawn in the GND layer. The display name (`label`) is not looked at.

```toml
# parts/aocs/RW_X.toml (excerpt)
catalog = "lab/rw_18mNms"

[ports.PWR]
net = "P12V_AOCS"

[ports.DATA]
net = "CAN_BUS"
```

### 7.4 harness/: one file per segment, the physical cable

```toml
# harness/H_PCDU_RWX.toml
label = "PCDU → RW_X power"
from  = "PCDU.OUT3"
to    = "RW_X.PWR"
nets  = ["P12V_AOCS"]
wire  = "lab/awg22_ptfe"
cores = 2

[length]
value       = 0.35
unit        = "m"
from.source = "layout_estimate"
from.note   = "Rough estimate from the 3D layout"
```

- Whereas a net is a "logical connection", a harness is the "actual wire". Several nets can be carried in one bundle.
- Mass is computed per segment as length × the wire's `linear_density` (mass per unit length of one core) × `cores` (1 if omitted). `linear_density` and the kind of the wire's catalog item are defined in the project's `defs/`, as in the demo: an attribute in units of mass per length, and a kind without `extends` (a wire is not equipment). Voltage drop is not computed yet (#974).
- The mass budget takes **the larger of** the total mass of the recorded segments and the allowance (`[harness].allowance` in `budget/policy.toml` × the counted dry parts mass before growth), as a separate row included in the dry and wet totals. Recording a few segments therefore never makes the harness lighter than the allowance. When the recorded mass is the larger one, nothing is added for segments that are not recorded yet. When every segment is recorded, set the allowance to 0. A segment without a wire, a length or a `linear_density` is listed, not counted as 0.

### 7.5 Files that change in common operations

| Operation | Files that change |
|---|---|
| Add a part (RW_Z) | `parts/aocs/RW_Z.toml` (new), and one line in each `modes/*.toml` |
| Add a mode | only `modes/NEW.toml` (new) |
| Connect a part to a net | one line in that part file's `ports` |
| Create a new net | `nets/X.toml` (new), and the `ports` of the parts to connect |
| Add a harness segment | only `harness/X.toml` (new) |
| Rename a part | moving the part file, and rewriting `source` in the modes, harnesses and nets that refer to it (the Rename Op does all of this at once) |
| Rename a net (`fune net rename`) | moving `nets/X.toml`, and rewriting `ports.<port>.net` of the parts, `nets` of the harness segments and the diagram node keys in `view/*.toml` that refer to it. Hand-drawn line keys (`[edge]`, `P5V:PCDU.OUT2>CAM.PWR`) are not rewritten (as for a part rename) |
| Rename a harness segment (`fune harness rename`) | only moving `harness/X.toml` (no other entity holds a harness ID) |
| Rename an analysis case (`fune case rename`) | moving `cases/X.toml`, and rewriting `default_case` of `analysis/common.toml` and `[quantify].cases` of the requirements |
| Rename a source (`fune source rename`) | moving `sources/…/X.toml` (it stays in its directory), and rewriting the `from.source` of the values of parts and catalog items (including per-state cells), `source` and `datasheet` of the catalog items, and `source` of the requirements. A shared-catalog source, or a source used by a shared-catalog item, is refused because shared catalogs are read-only |
| Rename a maneuver (`fune maneuver rename`) | moving `maneuvers/X.toml`, and rewriting `after` of the maneuvers that follow it |
| Rename the project, change its display name (`fune project set name\|label`, `fune project unset label`) | only `[project]` of `fune.toml` (comments and key order stay; `schema` and `toml` are not set by commands) |
| Reassign an allocation | only `budget/allocation.toml` |

### 7.6 The trade-off of placing modes on the mode side

Adding one part changes one line in as many files as there are modes. Conversely, if each part file carried `[modes] NOMINAL = "on"`,
adding one mode would change the files of all parts, and the whole picture of one mode could not be seen in a single file.
Giving priority to "the power lead can check the whole of a mode in one file", modes are placed on the mode side.
Lines are sorted in ID order, so git can merge automatically unless two branches add adjacent IDs at the same time.

### 7.7 maneuvers/: one file per maneuver

Input shared by the propulsion analyses (positioned like the mode table). The ID is the file name.

```toml
# maneuvers/RAISE.toml
label    = "Orbit raise 550 → 600 km"
category = "insertion"   # insertion / station_keeping / unloading / deorbit / other (a row of the ΔV budget)
method   = "propagated"  # impulsive / finite_burn / low_thrust / propagated (numerical propagation with thrust)
thruster = "EPT"         # the thruster part (thrust, specific impulse and power consumption while firing come from the part)
after    = "LEOP"        # the preceding maneuver (optional. An ID that is not a maneuver is currently treated as the first maneuver)

[target]                 # only the elements to change (elements not written stay as in the previous orbit)
altitude    = { value = 600.0, unit = "km" }   # circular orbit. Not written together with perigee_altitude or apogee_altitude
inclination = { value = 97.8, unit = "deg" }

[constraints]            # effective only for numerical propagation (propagated). The result records that analyses of other methods ignored them
sunlit_only = true       # fire only while sunlit (sunlit fraction 0.5 or more)
mode        = "THRUST"   # mode while firing (power.thrust_balance runs the power balance)
duty        = 0.8        # fraction of the allowed firing time actually fired (0 < duty ≤ 1, 1 if omitted)
steering    = "tangential"  # tangential (velocity direction. If inclination also changes, Edelbaum's yaw angle) / inertial (fixed to the initial direction)
```

`power.thrust_balance` uses the firing mode’s attitude law for continuous or sunlit-only firing. For unrestricted partial duty, it averages firing and resting generation and load by duty at each sample.

A maneuver can instead carry a **written ΔV**, an allowance for trajectory correction, orbit maintenance or margin that is not computed from an orbit change:

```toml
# maneuvers/TCM.toml
label    = "Trajectory correction allowance"
category = "station_keeping"   # the row of the ΔV budget (the purpose; `label` says it in words)
method   = "impulsive"         # impulsive or low_thrust
thruster = "CHEM"
after    = "MARS_TRANSFER"
delta_v  = { value = 15.0, unit = "m/s" }
```

- It is the same maneuver entity: it takes its place in the sequence by `after`, fires the thruster it names, and `propulsion.maneuvers`, `propulsion.dv_budget`, `propulsion.propellant`, `propulsion.thruster_usage` and `propulsion.mass_properties` count it like any other maneuver
  (propellant by the rocket equation with the mass at that point, the ΔV margin, the budget row of `category`). The orbit does not change, so the maneuvers after it see the same orbit.
  `impulsive` is one burn (no finite-burn loss) and `low_thrust` a continuous burn (the transfer time is the burn time); without a thruster only the ΔV is counted (note `no_thruster`). The result carries the note `written_delta_v`.
- It cannot be combined with `[target]`, `via_altitude` or `[transfer]` (`maneuver.delta_v_conflict`, error): those compute ΔV from an orbit change. `finite_burn` and `propagated` need an orbit change. Both `fune check` (`maneuver.delta_v_method`) and the propulsion analyses reject that combination.
  A negative or non-finite value is an error (`maneuver.delta_v_negative`), and the unit must be a velocity (`unit.dimension`). There is no repeat count: write one maneuver per allowance (or the total).
- Edit with `fune maneuver add|set ... --delta-v "15 m/s"` (the GUI maneuver dialog has the same field; `set` rewrites the whole maneuver, so leaving the flag out removes it).

A maneuver that targets another planet can carry the two dates of the transfer:

```toml
# maneuvers/MARS_TRANSFER.toml
label    = "Earth → Mars transfer and capture"
category = "insertion"
method   = "impulsive"
thruster = "MAIN"
after    = "RAISE"           # the orbit after RAISE is the parking orbit

[target]                     # capture orbit (altitudes from the target body's radius)
body             = "mars"
perigee_altitude = { value = 300.0, unit = "km" }
apogee_altitude  = { value = 33000.0, unit = "km" }

[transfer]                   # dated transfer (optional)
departure = "2028-12-10T00:00:00Z"   # same form as conditions.orbit.epoch (ISO 8601)
arrival   = "2029-09-25T00:00:00Z"
# departure_by = "launcher"          # optional: the launcher provides the departure burn (below)
```

- The target elements that can be written are `body`, `altitude`, `perigee_altitude`, `apogee_altitude` and `inclination` (changes in RAAN are not handled yet).
- If `body` (the spelling of the central body) differs from the previous orbit's central body, the transfer between bodies is computed by patched conics
  (`sat_astro::transfer::patched_conic`; `method` is `impulsive` or `finite_burn`, or `low_thrust` as described below). The bodies' orbits are regarded as circular and coplanar,
  and are connected by a Hohmann transfer. Departure is at the periapsis of the previous orbit (for Earth → Moon, a burn at the periapsis of the transfer ellipse; for Earth → Mars, a hyperbolic escape),
  and capture is a burn at the periapsis of the target orbit (`altitude`, or `perigee_altitude` and `apogee_altitude`; altitudes are from `body`'s radius; if not written, a `check` error).
  Only parent-child pairs (Earth ⇄ Moon) and bodies orbiting the same parent (Earth ⇄ Mars) are supported; Moon → Mars is split into a maneuver at an intermediate body.
  Inclination changes and launch windows (the timing of the encounter) are not counted (notes `plane_change_ignored` and `patched_conic`). Later maneuvers are computed around the target body.
  The output's burns and orbits carry the non-Earth central body `central` and the hyperbolic excess velocity `v_inf`.
  With a `[transfer]` table (below) the transfer is instead solved from the positions of the bodies on two dates.
  With `method = "low_thrust"` and no `[transfer]`, the transfer between two bodies that orbit the same parent (planet ⇄ planet) is a spiral estimate instead: three continuous burns (escape about the departure body, Edelbaum about the parent, capture about the arrival body; note `low_thrust_spiral`; constant thrust, no trajectory or dates; see `docs/analyses/propulsion.md`, equation 6a).
  `propagated`, a dated low-thrust transfer (`maneuver.transfer_method`) and a low-thrust parent ⇄ child pair such as Earth ⇄ Moon (`maneuver.body_method`) are `check` errors.
  Writing `via_altitude` (top level) makes impulsive and finite-burn computations use a bi-elliptic transfer with that altitude as the intermediate apoapsis.
  Bi-elliptic coast time runs between the earliest and latest retained impulses. A negligible endpoint impulse removes its adjacent coast leg.
- `[transfer]` (`departure` and `arrival`, both required) makes the ΔV between the bodies come from Lambert's problem between the positions of the two bodies on those dates
  (`sat_astro::transfer::dated_transfer`; zero revolutions, prograde about the ecliptic north) instead of the Hohmann estimate. Without `[transfer]` the Hohmann-based calculation above runs unchanged.
  It is the same maneuver entity and `method` (`impulsive` or `finite_burn`; `low_thrust` and `propagated` are `check` errors, `maneuver.transfer_method`) and needs `target.body`.
  Scope: two different bodies that orbit the same parent (planet ⇄ planet), or a body and its own moon (Earth ⇄ Moon), as the departure body is the central body of the orbit before this maneuver.
  A parent ⇄ child transfer is one conic about the parent that starts on the parking orbit periapsis (or ends at the arrival periapsis) and reaches the moon's real position on its date
  (`sat_astro::transfer::dated_parent_child_transfer`), not a Lambert arc. It is a patched conic aimed at the moon's centre: no sphere-of-influence passage, no third-body perturbation, a coplanar departure in the moon's orbit plane.
  A time of flight longer than the half period of the minimum-energy ellipse (arrival after apoapsis) is an error, and `[[transfer.flybys]]` is rejected for it. `propulsion.transfer_check`, the `transfer` orbit source and `propulsion.launch_window` do not take such a transfer. The departure burn is at the periapsis of the parking orbit (the orbit before this maneuver) and the capture burn at the periapsis of the target orbit,
  as for the Hohmann estimate; the sphere of influence is a point. The estimate holds the planes fixed and warns when the magnitude of the departure asymptote’s declination exceeds the parking orbit plane’s limit.
  The date strings use the same form as `conditions.orbit.epoch`; UTC, TT and TDB are not distinguished (the leap seconds and the UTC/TT difference are ignored, which is within the precision of concept design).
  - Checks (all errors unless noted): both dates present (`maneuver.transfer_dates`), a target body (`maneuver.transfer_body`), `propagated` not used (`maneuver.transfer_method`; by model);
    dates parse (`maneuver.transfer_epoch`), inside the ephemeris range (`maneuver.transfer_ephemeris`; 1800 to 2050, wider when DE440 is installed), arrival after departure (`maneuver.transfer_order`),
    and sibling bodies or a body and its own moon (`maneuver.transfer_bodies`; by `fune_projection::maneuver_dates`, which has the ephemeris, and appended to `fune check` by `fune_service::workspace::Snapshot::of`).
  - Maneuvers otherwise carry no dates; a maneuver starts when the previous one ends, counted from the first orbit's epoch (below). When that time is later than `departure`, `propulsion.maneuvers` and
    `propulsion.dv_budget` carry a warning (`dated_transfer_timing`); the date is not moved. A second warning, `dated_transfer_plane`, is for a departure declination whose magnitude exceeds the parking orbit plane’s limit $\min(i,\pi-i)$, where $i$ is its inclination.
  - Body positions come from DE440 when it is installed (`fune data`) and from the analytic elements (VSOP87A, Standish) otherwise, so the ΔV can differ slightly; the result's `ephemeris` says which was used
    (`de440` only when both dates were served by DE440). The result (`dated_transfer` of `propulsion.maneuvers`, `dated_transfers` of `propulsion.dv_budget`) has the time of flight, the characteristic energy C3,
    the departure and arrival excess speeds, and the departure asymptote declination (for Earth to Moon, the Moon's declination on the arrival date); the burns carry `v_inf` as for the Hohmann estimate, and the note is `dated_lambert` instead of `patched_conic`.
  - Edit with `fune maneuver add|set ... --body mars --depart 2028-12-10T00:00:00Z --arrive 2029-09-25T00:00:00Z` (both or neither; `set` rewrites the whole maneuver, so leaving them out removes `[transfer]`).
  - **`departure_by`** (optional; `spacecraft` when not written, or `launcher`; flag `--departure-by`, which needs the two dates; the GUI maneuver dialog has it next to the dates).
    With `launcher`, the launcher injects the spacecraft onto the departure asymptote, so the departure burn is not the spacecraft's: `sat_analysis::propulsion::plan` leaves it out of the burn list
    (note `departure_by_launcher`), and so `propulsion.maneuvers`, `propulsion.dv_budget`, `propulsion.propellant` and `propulsion.thruster_usage` count only the capture burn and the later maneuvers (total ΔV = the total with the
    spacecraft departing minus the departure burn; the propellant follows by the rocket equation, and the finite-burn transfer time adds half of the capture burn only).
    The dated transfer result still carries C3, the excess speeds and the departure declination (as launch requirements; `departure_by` is in the result), and `dated_transfer_plane` and `dated_transfer_timing` are not raised
    (the parking orbit and the end of the previous maneuver play no part). `structure.launch_fit` takes the C3 of the first such transfer for the capability curve (§5.6), and its launch mass is the mass at injection.
    Check: `maneuver.departure_by_launcher_after` (warning) when such a maneuver follows another maneuver (`after`): the launcher injects the spacecraft directly, so a maneuver before it does not fit (it is still counted).
  - **Swing-bys** (`[[transfer.flybys]]`, optional, in date order between `departure` and `arrival`): the transfer passes intermediate planets (planets that orbit the same parent as the departure and arrival bodies; a body may not be followed by itself).
    ```toml
    [transfer]
    departure = "2028-10-01T00:00:00Z"
    arrival   = "2030-03-01T00:00:00Z"

    [[transfer.flybys]]
    body         = "venus"
    date         = "2029-01-10T00:00:00Z"
    powered      = true                                  # optional, default true
    min_altitude = { value = 400.0, unit = "km" }        # optional minimum periapsis altitude

    [[transfer.flybys]]
    body = "earth"
    date = "2029-06-01T00:00:00Z"
    ```
    The transfer becomes a chain of Lambert legs between the positions of consecutive bodies on the given dates (`sat_astro::transfer::dated_transfer_via`; a transfer without flybys is the same code with one leg and gives identical numbers).
    The departure burn comes from the first leg, the capture burn from the last, and each flyby from the two legs around it (patched conics, `sat_astro::transfer::flyby_geometry`):
    - v∞ in and out are the leg velocities minus the body's velocity; the turn angle δ is the angle between them. A half turn is `asin(1/e)` with `e = 1 + r_p v∞²/μ`; the periapsis radius `r_p` is solved (bisection) so that the two half turns sum to δ.
      For `|v∞in| = |v∞out|` this is `sin(δ/2) = 1/(1 + r_p v∞²/μ)`, i.e. `r_p = μ/v∞² (1/sin(δ/2) − 1)`. If the two speeds differ, the **periapsis burn** is the difference of the periapsis speeds `√(v∞² + 2μ/r_p)` of the two hyperbolas (zero within `1e-3 m/s` for a ballistic flyby).
    - `min_altitude` is the minimum periapsis altitude above the body's equatorial radius; it must be positive (`maneuver.flyby_altitude`; a periapsis at or below the surface is never accepted). If omitted, a convention per body class applies (`transfer::default_min_altitude_m`, the only place):
      300 km for Venus, Earth and Mars (outside the sensible atmosphere and navigation uncertainty), 200 km for Mercury (no atmosphere). **The giant planets have no convention** (radiation belts, rings and the depth of the atmosphere differ), so omitting it for them is an error: write the altitude. These are concept-design conventions, not mission values.
    - If δ exceeds the maximum turn at the minimum altitude, the flyby is **infeasible with these dates** in this model: the result has `feasible = false`, the required periapsis radius/altitude (below the minimum, possibly below the surface), and a warning `swing_by_turn`.
      For a powered flyby, the burn is taken at the minimum radius and the missing turn `δ − δ_max` is charged at periapsis as the chord `2 |v∞out| sin(Δ/2)` (an estimated change of the outgoing excess velocity). For an unpowered flyby, the warning reports the infeasible turn and the budget omits the shortfall.
    - `powered = false` declares the flyby unpowered: the periapsis burn is not counted (and `swing_by_unpowered` warns when the speeds differ by more than `1e-3 m/s`).
    - Total transfer delta-v = departure burn (unless `departure_by = "launcher"`) + the flyby burns + the capture burn. The flyby burns are burns of the maneuver between departure and capture (central body = the flyby body, `v_inf` = the incoming excess speed), counted by the budget, propellant, thruster usage and mass analyses like any other burn;
      a finite-burn transfer time ignores them (they are in the middle of the flight). The note `swing_by` says the flybys are patched conics. The flyby is **instantaneous**: the time inside the flyby body's sphere of influence and the hyperbolic arc are not modelled.
    - The result (`dated_transfer.flybys` of `propulsion.maneuvers`, `dated_transfers[].flybys` of `propulsion.dv_budget`) has per flyby: the body and date, v∞ in/out, the turn angle, the required periapsis radius and altitude, the minimum altitude, the maximum turn, the periapsis burn, the missing-turn delta-v, whether it is counted (`powered`) and `feasible`.
    - Checks: `maneuver.flyby_date`, `maneuver.flyby_altitude` (model); `maneuver.flyby_epoch`, `maneuver.flyby_ephemeris`, `maneuver.flyby_order` (flyby dates strictly increasing between the departure and arrival dates), `maneuver.flyby_bodies` (`fune_projection::maneuver_dates`).
    - Edit with the repeatable flag `--flyby "venus@2029-01-10T00:00:00Z,min_altitude=400 km,powered=false"` (`BODY@DATE`, the options optional; needs `--depart` and `--arrive`; `fune maneuver add|set`, HTTP `maneuver_add|maneuver_set` with `flybys`, the text form `ManeuverFlyby::{to_text, from_text}`).
      The GUI maneuver dialog has a list editor for them (and the maneuver table shows them), and sends the written flybys back unchanged when other fields are edited.
    - `propulsion.launch_window` searches such a transfer too (see the launch window entry below): the flyby dates are searched with the departure and arrival dates.
    - `source = "transfer"` for such a maneuver is the **chain of arcs** of §1 (one Kepler arc per leg, position continuous and velocity jumping at each flyby date). Modelled: the heliocentric flight between the departure and arrival spheres of influence, with an instantaneous change of velocity at each flyby date; **not modelled**: the flight through the flyby body's sphere of influence (the time spent inside it, the hyperbolic arc, the offset of the aim point from the body's centre) and any perturbation.
    - `propulsion.transfer_check` runs **leg by leg** (`leg` 1, 2, … on each result, note `legs_not_chained`): each leg is propagated from its own Lambert velocity, so the arrival miss of a leg is the aim error at that leg's end body; what is not verified is the flight through the flyby body's sphere of influence and a propagation chained across the flyby (the cruise orbit above is the ideal chain of Kepler arcs, not that propagation).
  - `propulsion.transfer_check` re-propagates each dated transfer and reports the arrival miss (against the arrival body's sphere of influence), the closest approach (distance and time), the difference of
    the arrival excess speed from Lambert's, the bodies used as third bodies, and a coarse trajectory (heliocentric ecliptic x and y of the spacecraft and both bodies, and the distance to the arrival body, in the `series`).
    The cruise starts at the centre of the departure body on the departure date with Lambert's heliocentric velocity and runs under the point-mass gravity of the Sun and the other planets (Earth too, unless it is an end).
    **The departure and arrival bodies' own gravity is not modelled**: inside their spheres of influence the patched-conic burns stand in, and a point mass at the aim point would make the aimed trajectory singular.
    So the miss is "how far the other planets push a trajectory aimed at the body's centre", not a flyby design. The search for the closest approach runs 10 days past the arrival date (`closest_approach_at_end` marks a minimum still outside that).
    Only with DE440 is the result judged: the miss within the arrival body's sphere of influence is `ok`, outside it is a warning that targeting or trajectory correction is needed; a closest approach outside the sphere of influence is also a warning.
    With the analytic ephemeris the numbers are shown but not judged (the miss is of the order of the ephemeris error, 10⁵ km for Mars), and the note `analytic_ephemeris_not_judged` says so. Without a dated transfer the result is an empty list.
  - `propulsion.launch_window` searches the dates: for each maneuver whose target body orbits the same parent as the departure body (with or without `[transfer]`, with or without flybys), it solves a grid of departure dates × arrival dates
    and reports, per grid point, C3, the two excess speeds, the departure declination and the maneuver ΔV (departure burn from the parking orbit + capture burn into the target orbit, without finite-burn losses:
    `ideal_delta_v` of `propulsion.maneuvers`), or no value where the transfer cannot be solved (a date outside the ephemeris, the two positions nearly opposite so the plane is undefined, no hyperbola).
    **Each grid point goes through the same code as a maneuver with those dates** (`sat_astro::transfer::dated_transfer` and the plan's burns), so writing a grid point's dates into the maneuver makes `propulsion.maneuvers` report the same numbers.
    The output has the axes and one array per quantity (`grid.departures`, `grid.arrivals`, `grid.layers`; row-major, departure by arrival; this is the data of a porkchop plot), the minimum-ΔV point and the minimum-C3 point (`minimum_delta_v`, `minimum_c3`),
    the point at the dates written in the maneuver and its excess over the grid minimum (`written`), the ephemeris used, notes (`analytic_ephemeris`, `minimum_at_grid_edge` when the minimum touches an axis end, a time-of-flight limit or an unsolved point, `declination_above_inclination`),
    and a flat `points` table with the same points. Maneuvers without an interplanetary transfer give an empty `windows`; if no grid point can be solved the first error is returned, as `propulsion.maneuvers` does.
    The settings are `[launch_window]` in `analysis/propulsion.toml`, all optional: `departure_start` (ISO 8601), `departure_span`, `time_of_flight_min`, `time_of_flight_max` (times) and `departure_steps`, `arrival_steps` (at least 2).
    The defaults are derived from the two bodies: the departure window is one synodic period starting at the first orbit's epoch (centred on the written departure date when the maneuver has dates),
    the time of flight runs from 0.5 to 1.5 times the Hohmann transfer time, and each axis has 100 points; only the grid points whose time of flight is in range are solved.
    `fune maneuver set-window <ID> --min dv|c3` (HTTP `POST /ops/maneuver_window`) writes the dates of the minimum-ΔV or minimum-C3 point into the maneuver through the existing maneuver Op (the same file as `fune maneuver set … --depart … --arrive …`).
    The window is centred on the written departure date, so running the search again after writing re-centres the grid and can find a slightly different minimum.
    **A transfer with swing-bys is the same search with more dates** (a direct transfer is the chain with zero flybys; `sat_analysis::propulsion::launch_window::chain`). The scan variables are `[departure, flyby 1 … k, arrival]` (k ≤ 3; more is an error),
    and every date goes through the same solver as the dv budget (`plan::plan` with the dates written into a copy of the maneuver: the Lambert chain, the flyby geometry and the burns; no second Lambert or flyby routine), so writing the dates of any reported point into the maneuver makes `propulsion.maneuvers` and `propulsion.dv_budget` report the same numbers (departure burn + flyby periapsis burns + capture burn, without finite-burn losses).
    The **grid is still departure × arrival** with the same axes and layers (so the output of a direct transfer is unchanged byte for byte: the new fields below are omitted when there are no flybys); for a transfer with flybys each grid cell holds the values **at the flyby dates that minimise the delta-V for that departure and arrival**:
    - *Cell*: the flyby dates are seeded on an even lattice between the departure and arrival dates (24 points for one flyby, 14 for two taken in order, 10 for three) plus the written flyby dates, then a compass search over the flyby dates alone refines the best feasible seed (four halvings of the step). Only the feasible dates are kept.
    - *Feasible*: every flyby must be able to turn the excess velocity at its minimum altitude (`feasible` of the flyby result; the search excludes infeasible dates for both powered and unpowered flybys). A cell with no feasible flyby date has no value; the result counts the solves excluded (`flyby_search.infeasible_solves`), the cells without any feasible date (`infeasible_cells`; `evaluated_cells = solved_cells + infeasible_cells` unless a solve failed) and all chain solves (`chain_solves`). A flyby declared `powered = false` does not count its periapsis burn in delta-V (as in the budget), and the reported delta-V stays exactly what the budget counts; but the search **chooses** dates with that burn (`FlybyPass::powered_dv_m_s`, the quantity the budget's `swing_by_unpowered` check reads) added to its objective, so it is driven to ballistic dates (in and out excess speeds equal) instead of dates where the burn is simply not paid for. With an unpowered flyby the refinement continues on that objective with date steps down to 1 s (the resolution of the dates `set-window` writes; the dates are whole seconds throughout, so the written file reproduces the reported minimum and residual exactly), within 3000 evaluations per refinement start. `flyby_search.unpowered_residual` is the remaining uncounted burn at the minimum; the note `unpowered_flyby_not_ballistic` appears only when even the best point exceeds the ballistic threshold (`BALLISTIC_DV_M_S`, the budget's), and then `propulsion.maneuvers` warns `swing_by_unpowered` for the written dates. Test case: the minimum went from 6.92 km/s with a 3.4 km/s uncounted burn (delta-V only) to 7.95 km/s with 5.5e-5 m/s left (about 2 500 more chain solves, 57 000 in total), so after `set-window` the budget raises no `swing_by_unpowered`. Powered flybys and direct transfers are unaffected (the objective is the delta-V). The note `written_flyby_infeasible` marks written dates whose flybys cannot turn enough.
    - *Minimum*: from the (up to 6) local minima of the grid with the least delta-V, a search over **all** dates (compass over the 3ⁿ−1 neighbours with steps from the grid spacing down to 1 hour, then a seeded random polish, then a final compass) refines each, inside the departure window and the time-of-flight range. `minimum_delta_v` is the best result (never above the grid minimum, with its `flyby_dates`); `minimum_c3` is the least C3 among the grid cells (not refined); `written` is evaluated at the written dates including the written flyby dates. The search is deterministic (fixed seed). The note `refinement_incomplete` appears if a refinement hit its evaluation limit.
    - *Defaults*: the axis steps are 60 (one flyby), 36 (two) or 20 (three) instead of 100 because each cell runs an inner search (the settings `departure_steps` and `arrival_steps` still override; the cap on grid points is 10 000 instead of 250 000); the time-of-flight range is 0.5 to 1.5 times the **written** time of flight (the Hohmann time of the two end bodies says nothing about a flight through other planets); the departure window is as before (one synodic period of the two end bodies, centred on the written departure date).
    - *Cost* (measured on the test case Earth, Venus, Mars with the analytic ephemeris, debug build): one flyby at the default 60 × 60 grid is about 55 000 chain solves (1.6 s; 0.8 s in release), two flybys (Venus, Earth) at 36 × 36 about 106 000 solves (4.4 s; 2.3 s in release). The cost scales with the number of cells inside the time-of-flight range times about 40 (one flyby) to 130 (two) solves per cell, plus about 12 000 to 20 000 solves for the refinement.
    - *Limits*: the result is a **local** optimum of a rough function (the feasibility limit of each flyby makes narrow valleys), not a proof of the global minimum: the grid fixes which basins are found (the test case gives 8.26, 7.95 and 7.97 km/s for 24, 60 and 100 steps), so raise the steps to look harder, and the refinement is within about 0.1 % of the best of thousands of random neighbours (checked in the tests). The flybys are the bodies and options written in the maneuver (the search does not choose bodies or add flybys), and each flyby is instantaneous as in the chain model (§7.7).
    `fune maneuver set-window` writes the departure, arrival **and flyby dates** of the minimum point (the flyby bodies, minimum altitudes and `powered` as written).
- The execution order is linked by `after`. The source of truth is `Design::ordered_maneuvers` (those with no `after` start in ID order, followed by the ones linked after them).
  A cycle is a `check` error (`maneuver.cycle`).
- A cruise orbit can be taken from a dated transfer: `source = "transfer"` and `maneuver = "<ID>"` in `conditions/orbit.toml` or in a phase's `[orbit]` (§1 and §7.10). Maneuver renames rewrite those references.
- The first orbit is the conditions' orbit (`conditions/orbit.toml`). The dry mass is `dry_mass` in `analysis/propulsion.toml`, or if absent, the total mass of the parts' mass properties.
- `dv_margin` (default 10 %) and `residual_fraction` (remaining propellant, default 3 %) in `analysis/propulsion.toml`. The defaults are held by sat-analysis (`propulsion::input`).
- Reference checks: the thruster is a part (an error if absent, a warning if its role is not `propulsion_thruster` or `thruster`), and the constraint's mode is a mode.
  They are rewritten together by renames (RenamePart, RenameMode). When a maneuver is deleted, the maneuvers after it are relinked to the one before the deleted maneuver.
- `propagated` propagates the orbit with thrust applied (`sat_astro::orbit::propagate_powered`; the force matches the propagation method of the first orbit,
  and the mass decreases with the propellant flow). Integration stops at the target observable or the time limit and outputs ΔV, duration, firing time, propellant and the final orbit
  (the `propagation` of `propulsion.maneuvers`). `propulsion.thruster_usage` uses this firing time and propellant to compare with the ratings. A thruster is required (otherwise a missing input). Perigee and apogee targets are approximated by a semi-major-axis circle, as with low thrust. Omitted elements in the next target come from the actual ending orbit even if the previous maneuver reaches its time limit.
- A maneuver starts at the epoch of the first orbit, and the next maneuver starts right after the end of the previous one (waiting time will be added in phase #9).
  "When and in which orbit" for this order is given by `propulsion.orbit_history`. When there is a numerically propagated maneuver, `orbit.eclipse_season`
  (and `power.sizing`, which uses it) looks up the orbit for each sample day from this history (if there is none, the first orbit is kept).
- `propulsion.mass_properties` gives mass and center of mass with propellant loaded (beginning of life) and after use (end of life) (the propellant is a point mass at each tank part's center of mass, each tank with its own amount, see below).
- **A written propellant load.** A `propellant_tank` part may carry the optional scalar attribute `propellant_mass` (a mass; `fune set XE_TANK.propellant_mass "112 g"`, `POST /ops/from_text`; no new Op). Without it, nothing changes: the load of the tank is what the maneuver sequence needs (back-computed from the delta-v with the margin and the residual fraction).
  With it on any tank, the maneuver sequence starts from the dry mass plus the written loads, and each maneuver draws its propellant from the tanks, so `propulsion.propellant` reports what is used and left per tank and per maneuver (`load_basis`, `fill_ratio`, `used_propellant`, `remaining_propellant`, `residual_propellant`, `usable_surplus`, `surplus_delta_v`, `maneuver_draws`).
  A tank that has no `propellant_mass` counts as empty then (write `0 kg` for an empty tank): `propulsion.propellant` reports the violation `load_unwritten` for a tank that needs propellant. The written load above the capacity (`tank_volume` × `propellant_density`) is a violation of `tank_volume`, and a load the sequence exhausts is the violation `propellant_exhausted`.
  `loaded_propellant`, `wet_mass`, the mass budget's propellant row, the launch fit and `propulsion.mass_properties` all use the written load. Details: [propulsion analyses](analyses/propulsion.md).
- **Which tank a thruster draws from.** A thruster part (role `propulsion_thruster`, or the AOCS `thruster` used as an RCS) may name the tank part it draws propellant from with the optional text attribute `tank`
  (`fune set MAIN_ENGINE.tank MAIN_TANK`, `POST /ops/from_text`; the value is a part with the role `propellant_tank`, e.g. `[attr.tank] value = "MAIN_TANK"`). A renamed tank is rewritten in `tank`, and a tank that is still named cannot be deleted
  (`ref.part`). Not writing `tank` keeps the results exactly as before: the propellant of the thrusters of one propellant (the `propellant` names, §7.7) is shared among that propellant's tanks by volume, and the RCS propellant of
  `propulsion.dv_budget` stays in no tank. Writing it changes only what it names:
  - Propellant a thruster uses in maneuvers (with the ΔV margin, plus the remaining fraction) goes entirely into its tank. A thruster without `tank` draws from the tanks of its propellant that no thruster names
    (all of that propellant's tanks, by volume, when every one is named). An RCS thruster that names a tank brings the unloading propellant of the phases (`m = m_day · T` above, split between the thrusters firing
    in the worst direction by their propellant flow `F / (Isp · g₀)`, `sat_astro::rocket`, because they fire together for the same time; plus the remaining fraction) into that tank. No tank is named: it stays outside every tank, as in 0.9.0.
  - `propulsion.propellant` gains `tanks` (one row per tank, in the order of the tank parts): `maneuver_propellant`, `unloading_propellant`, `loaded` (their sum), `volume`, `required_volume`, `capacity` (volume × density), `volume_margin`, the
    thrusters that draw from it (`thrusters`), whether a thruster names it (`named`), and, for the propellants where some tank is named, a `tank_volume` check per tank. The per-propellant-kind `tank_volume` check also includes the unloading propellant assigned to the tanks. `loaded_propellant` and `wet_mass` stay the totals; they grow by
    `unloading_propellant` (0 unless an RCS thruster names a tank). `usable_propellant` and `residual_propellant` stay the maneuvers' amounts. The unloading propellant is added after the maneuver sequence (the rocket equation does not carry it as mass).
  - The mass budget's propellant row (`BudgetView.propellant.tanks`, `fune budget mass`) lists the same loaded propellant and volume margin per tank; `propulsion.mass_properties` puts each tank's loaded propellant at that tank part's center of mass
    (after use: the remaining fraction of it).
  - Checks: `ref.part` (the tank part is not defined, error), `propulsion.tank_role` (the part is not a `propellant_tank`, warning), `propulsion.tank_propellant` (the thruster's `propellant` and the tank's differ, warning; both must be written),
    and in `propulsion.propellant` the warning `tank_unused` (a tank no thruster draws from, while other tanks are named) and `unloading_tank` (an RCS thruster names a tank, but its unloading propellant cannot be computed, and then `uncounted_load` or `uncounted_use` says why, or no phase unloads with the RCS, which is a known 0 without those fields). A named part that is not a tank
    is a missing input on `<thruster>.tank`, with the tanks as the choices of the fix (`PickRef`).
- How to write: after the top-level values, `[target]`, `[constraints]` and `[transfer]` are written as heading tables, and quantities inside are `{ value, unit }`
  (`fune_store::write::records::MANEUVER_SECTIONS`). Edits use `fune maneuver add|set|rm` (the GUI sends the same arguments to `POST /ops/from_command`).

### 7.8 sources/: the ledger of sources, and the source of a value

Materials, tests, analyses and judgements that form the basis of a value are written one per file, and are pointed to by ID from a value's `from.source` and from a catalog item's `source` and `datasheet`.

```toml
# sources/ds_rw10.toml
kind         = "datasheet"
label        = "RW 10 mNms datasheet"
ref          = "https://example.com/datasheets/rw-10.pdf"
revision     = "Rev. C"
retrieved    = "2026-10-15"
sha256       = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
distribution = "on_request"
by           = "system-lead"
```

| Key | Contents | Check (`fune check`) |
|---|---|---|
| `kind` | `placeholder` / `judgement` / `analysis` / `datasheet` / `measured` (in order of strength of evidence) | the spelling is checked when read |
| `label` | display name | — |
| `ref` | the reference (URL, path in the repository, document number). If it starts with `http://` or `https://`, the GUI makes it a link that opens in a new tab (decided only by `Source::web_link`) | — |
| `revision` | version of the document (as written, such as `Rev. C` or `v1.4`) | — |
| `retrieved` | the date the document was retrieved | a day that exists in the `YYYY-MM-DD` calendar (`source.date`) |
| `sha256` | SHA-256 of the retrieved file (a PDF, etc.). To notice when a vendor replaced it without changing the version number | 64 hexadecimal digits (`source.sha256`; uppercase is also accepted) |
| `distribution` | distribution category: `public` (anyone can get it) / `on_request` (distributed on request to the vendor) / `restricted` (cannot be made public; NDA, etc.) | an item in a non-writable catalog (a shared catalog) that uses a `restricted` source is an error (`source.restricted`) |
| `date` | the date of the test, analysis or judgement | a day that exists in the `YYYY-MM-DD` calendar (`source.date`) |
| `by` | author | — |
| `note` | memo | — |

A new file is written in the order of the table. When adding a field to an existing file, as with other records (cases, harnesses, configurations, maneuvers, phases, requirements), the new key goes right after the
key that precedes it in that order (at the top of the key lines if none of the earlier keys is in the file), so an added key ends up where a freshly written file has it; the current lines, their order and their comments do not move
(to keep diffs small; `fune fmt` does not reorder keys, so a file whose keys were ordered by hand stays as it is and only the added key is placed). `fune source set` and the GUI's sources page write with the same Op `set_source`. The material itself (the PDF) is not placed in the repository;
it is referenced by the URL in `ref`, and the SHA-256 of what was retrieved is kept.

- **The source of a value**, `from`, has three keys: `source` (a source ID), `at` (the position within the material, such as page, table or section like `p.12 Table 3`, as written), and `note`.
  A value with a source is written one element per line, in the order `from.source`, `from.at`, `from.note` (§10.2 item 3). The CLI is `fune set … --source … --at … --note …`.
- **A catalog item's `datasheet` points to a source ID** (no URL or path is written directly). The datasheet's location, version, retrieval date, SHA-256 and distribution category are
  written in one place only, on the source side, and catalog items refer to it by ID. Previously a URL or path was written in `datasheet`, but that duplicated the same information with the source's `ref`, so it was dropped.
  Pointing to a source ID that does not exist is a `ref.source` error. The old form (a URL or path written directly in `datasheet`) is still readable but is made a
  `source.datasheet_location` warning urging a move to a source (so as not to break existing catalogs). It may point to the same source as `source` (the default
  source applied to values with no source written). If the pointed source's `ref` is a Web URL, the GUI shows a link that opens it next to the datasheet field (the API's `datasheet_link`).
- Sources in a shared catalog (§12) are referred to as `<catalog name>/<ID>` (`lab/ds_rw10`). References inside a shared catalog item get their origin attached when read.
- Values from materials that cannot be made public (`restricted`) are not put into catalogs shared across satellites. If an item of a shared catalog (§12; `[[catalog]] git = …`)
  points to a `restricted` source through `source`, `datasheet` or a value's `from.source`, it is an error. Whether a catalog is writable is decided in one place,
  `CatalogSource::local_dir` (only origins of the form `path = …` are writable). Items of catalogs inside this project (`path = …`) are not covered.

### 7.9 requirements/: one file per requirement, and the compliance table

A requirement is a flat list with an optional parent link (`derives_from`; there is no allocation). The ID is the file name. A requirement says
what it constrains, how, for which cases, where it comes from, and what verifies it. **The verdict is not decided here**: it is the verdict of the
analysis check or the budget that the requirement points to, and the compliance table collects them.

```toml
# requirements/R_BAT_TEMP.toml
label     = "Battery operating temperature"
statement = "The battery shall stay above 0 degC in every analysis case."
quantity  = "Temperature"           # the dimension of the constrained quantity (the unit of the constraint must have it)
source    = "ds_vendor"             # a source ID (sources/). A missing source is a warning
derives_from = ["R_MISSION"]        # optional: the parent requirements (a child points to its parents)

[constraint]
kind  = "at_least"                  # at_most / at_least / equal / range
value = { value = 0.0, unit = "degC" }

[quantify]                          # for which cases it must hold. Omitted: the analysis's default case
all_cases = true                    # every case in cases/. Or `cases = ["hot_imaging", "cold_safe"]` (not both)

[verify]                            # what verifies it: an analysis check, or a budget (not both)
analysis = "thermal.steady"
check    = "range_low:BAT:operating"
```

- `statement_en` holds an English statement (the GUI shows it in English; `label` is an optional short name).
- **Constraint**: `at_most` and `at_least` use `value`; `equal` uses `value` and an optional `tolerance` (`value ± tolerance`, 0 or more); `range` uses `min` and `max`
  (`min` ≤ `max`). A field the direction does not use is an error. Every quantity must have the dimension named by `quantity` (`unit.dimension`).
- **Quantification**: `all_cases = true` means every analysis case in `cases/`; `cases = [...]` names them (an unknown case is `ref.case`). Without either, the verifying analysis picks its own default case.
- **What verifies it** (`[verify]`): `analysis` (an analysis ID, or `tools.<ID>` for your own, §7.14; an unknown ID is `ref.analysis`) with an optional `check` (the key of one of that analysis's `checks`),
  or `budget` (`mass` / `power` / `data`; its dimension must match `quantity`, `requirement.verify_dimension`). A `check` without an `analysis`, or a `budget` together with an `analysis`, is an error.
  Without `check`, the verdict of the analysis as a whole (the worst of its checks) counts. If several checks share the key (per mode, per component), the worst one counts.
  A `check` matches a produced key by prefix at a separator (`margin` covers `margin:s_down@TOKYO_GS`), so one requirement can cover every link and station.
- **Parent and child** (`derives_from`, optional): a list of requirement IDs, the requirements this one is derived from (mission requirement → system requirement). A child points to its parents. The check reports
  a requirement that names itself (`requirement.derives_self`), an ID that does not exist (`ref.requirement`), a repeated ID (`requirement.derives_duplicate`) and a cycle (`requirement.derives_cycle`, reported on every requirement on the cycle).
  The link only organizes the requirements (the GUI graph tab shows source → requirement → verification); verdicts are not inherited. Edit it with `--derives-from R_A,R_B` or `fune set requirements.<ID>.derives_from R_A,R_B`.
- `input` (top level, optional): the analysis input the requirement gives (`mission_duration`); see "Criteria live in requirements" below. It is not part of `[verify]`.
- **Where the check keys are validated**: a check key is a string the analysis builds each run (`dod`, `margin:s_down@TOKYO_GS`, `range_low:BAT:operating`), so the set of keys cannot be known without
  running the analysis. `fune check` therefore validates only what is static (the analysis ID against the registered analyses, the budget kind, the dimension, the references and the ID),
  and the compliance table validates the key when it runs the analysis: a key the analysis did not produce makes the row "not verified" with the keys that were produced.
  (`fune_model::design::ANALYSIS_IDS` mirrors the analysis registry because fune-model cannot depend on sat-analysis; a fune-projection test checks that they agree.)
- Unlike the maneuver, there is no rename. Removing a requirement drops its ID from the `derives_from` of its children. Removing a source or a case that a requirement points to is refused by the edit check (`ref.source`, `ref.case`).
- How to write: after the top-level values, `[constraint]`, `[quantify]` and `[verify]` are heading tables, and quantities inside are `{ value, unit }`
  (`fune_store::write::records::REQUIREMENT_SECTIONS`). Edits use `fune requirement add|set|rm` (the GUI sends the same arguments to `POST /ops/from_command`).

**Compliance table** (`fune requirement compliance`, `GET /requirements/compliance`, the Requirements page): for each requirement, the statement, the constraint, the source, what verifies it, the cases it was
evaluated for, the evaluated value (a budget's total; analysis checks carry a message but no value), and the verdict. Each quantified case is judged on its own (an analysis or budget runs once per case and is reused across requirements).
The row's verdict is the worst case, ranked **violation > not verified > warning > ok** (a requirement is not "ok" if any of its cases could not be verified). Not verified has a reason:
`no_link` (nothing to verify it), `design_input` (the requirement gives an analysis input, so there is nothing to verify), `missing_inputs` (the analysis or budget lacks inputs, listed in `detail`), `failed`, `key_not_produced`, `unknown_target` (the analysis, budget or case does not exist), `criterion_not_applied` (the check takes its criterion from requirements but this requirement is not used as one because its direction or dimension does not match, so a same-named check that ran on defaults is not its evidence), `not_run` (an analysis of your own has no usable result and its code was not run, §7.14), `unreadable_file` (the requirement file itself cannot be read; `detail` gives the file name and line, and `constraint` is null).

A budget case with uncounted parts is not verified and lists the part IDs in `detail`. For power, this includes unassigned parts and parts without a calculable average in the mode the budget uses for that case. A mass case also reports missing propellant inputs or a failed propellant analysis. A design without propulsion is evaluated on dry mass. A known budget violation takes precedence, also when an unreadable power consumption, mass or data rate leaves its budget without a total: the values that can be read already exceed the limit, and `detail` lists the missing inputs.

**Which check and which case the row shows.** A check that compares a value against a criterion carries an optional `margin` (JSON `margin`, omitted when absent): the number the analysis derived its verdict from — smaller is tighter and negative means the criterion is violated (a ratio margin `capability / demand − 1`, a dB or temperature difference, or a budget's usable amount minus its total; `sat_analysis::spec::Check::with_margin`). The unit differs by kind of check, so margins are only ever compared among the checks one requirement key covers (for example `margin` covers every `margin:<link>@<station>`), which are of one kind. Facts and "not verified" warnings carry no margin. Among the checks a requirement covers, the row takes the worst verdict and, among those, the smallest margin; a check without a margin comes after those with one, and between checks without margins the first stays (the earlier behaviour). Across cases the row takes the worst rank (violation > not verified > warning > ok), then the smallest margin, then the first case. The row names the check (`check`: key, label, owner such as the mode) and the case (`decisive_case`, and `decisive` on the case) its message and value come from; a budget row names only the case (its margin is the budget's own: usable amount minus total). The margin is shown as the check and case, not as a number (its unit differs by kind); it is in `--json` as `margin`.
The counts (`summary`) and the verdicts are computed in `fune_service::requirements`; the Web only lays them out. The exit code of `fune requirement compliance` is 1 when any requirement is violated or its file cannot be read (`--deny-unverified` adds the not verified ones; warnings never fail it).

#### Criteria live in requirements (#10 stage 2)

A **verdict criterion** (a limit or threshold a verdict compares against) is held **only** in the `constraint` of a requirement. Budgets and analyses read it from the requirement(s) that point at them.
Design values and modelling inputs stay settings or part attributes (see the table below). One mechanism serves all of it, in `fune_model::design::criteria`:

- **Budget limit**: `verify.budget = "<kind>"` with an `at_most` constraint is the limit of that budget (`Design::budget_limit`). The limit applies to the budget view in every case (`quantify` only selects the cases the compliance table judges).
- **Analysis criterion**: a requirement whose `verify.analysis` and `verify.check` match a declared check supplies its criterion. The declared table `CRITERIA` (the single table) says which check takes its criterion from a requirement,
  the constraint direction it expects and its dimension, and which input of the analysis it feeds (`fune_projection` calls `Context::criterion`). The check key is a prefix that stops at a separator (`:` or `@`):
  `margin` covers every `margin:<link>@<station>`, `margin:s_down` covers that link at every station, and a full key covers one pair (`key_covers`).

| Check (analysis / key) | Direction, dimension | Feeds |
|---|---|---|
| `power.energy_balance` / `dod` | `at_most`, Dimensionless | the allowed DoD of the batteries (also `power.sizing`). **Required**: without it the analyses report a missing input |
| `comm.link_budget` / `margin` | `at_least`, Dimensionless (dB) | the required margin per link × station (`comm.data_throughput` takes the tightest of its downlink's stations); without one the analysis default (3 dB) applies |
| `comm.link_budget` / `pfd` | `at_most`, Dimensionless (dB) | the PFD limit of a downlink; without one no PFD check is made |
| `aocs.sensor_fov` / `intrusion:<sensor>` | `at_most`, Dimensionless | the maximum intrusion fraction of all bodies together for the sensor (0 to 1). `intrusion` applies to every sensor. Without a limit, positive intrusion warns |
| `aocs.sensor_fov` / `intrusion:<sensor>:<body>` | `at_most`, Dimensionless | the same for one body (`sun`, `earth_limb`, `moon`) alone. A requirement on `intrusion:<sensor>` also limits each body |
| `aocs.slew_time` / `slew_time` | `at_most`, Time | the required slew time; without one no check is made |
| `orbit.decay` / `max_lifetime` | `at_most`, Time | the lifetime limit; without one no check is made |
| `structure.modal_estimate` / `lateral`, `axial` and `structure.launch_fit` / `frequency:lateral`, `frequency:axial` | `at_least`, Frequency | the required natural frequency. A requirement may verify against either analysis; its value is a limit candidate of **both** (it only tightens the minimum of the selected launcher and dispenser; §5.6; the larger applies, and `structure.launch_fit` names which one). The demo has no beams, so its requirements verify against `structure.launch_fit` (judged with the finite-element mode, §5.6); against `structure.modal_estimate` they would stay "not verified" |
| `thermal.steady`, `thermal.transient` / `range_low`, `range_high` | `at_least` / `at_most`, Temperature | a node's lower or upper temperature limit (see below) |

- **Several requirements on one criterion**: the tightest applies (`at_most` the smallest, `at_least` the largest). The compliance table still judges **each row against its own constraint**:
  it re-runs the analysis or budget without the other requirements that share the criterion (a draft with `RemoveRequirement` ops; nothing is saved), so a looser requirement is met when the tighter one is, and a violated tighter one does not fail the looser one.
- **Wrong direction or dimension**: a requirement whose constraint kind or dimension does not match the declared check (or a budget requirement that is not `at_most`) is not a criterion, and `fune check` reports
  `requirement.criterion_kind` / `requirement.criterion_dimension` as an error. A `check` that names a family (the axis-less `frequency` of `structure.launch_fit`) is checked against the declarations it covers. The declarations of one family share the direction and the dimension (`frequency:lateral` and `frequency:axial`), so any of them gives the same result.
- **No requirement**: the analysis or budget runs as it did when the setting was absent (no verdict for that check, the analysis default, or a missing input for the DoD limit).
- **Part temperature ranges stay part attributes** (`temp_op`, `temp_survival`, `temp_perf`). A temperature requirement (`range_low:<node>:<kind>`, `range_high:<node>:<kind>`) may only **tighten** the node's range for that check
  (the stricter of the part range and the requirement applies). A requirement looser than the part range does not widen it: the check message says it has no effect (a requirement equal to the part range adds nothing).
  The requirement is recorded in the analysis input (`network.nodes[].required`) and the message says "tightened by requirement R…".
- **Mission duration** is an input, not a criterion, so it has its own field: `input = "mission_duration"` on an `at_least` requirement of dimension Time (one per design; a second one is `requirement.input_duplicate`).
  The compliance row of such a requirement is "not verified" with the reason `design_input`.
- **Moved settings** (`design::moved_settings`): the keys `budget.<kind>.limit`, `analysis.power.dod_max`, `analysis.comm.min_margin`, `analysis.comm.link.<name>.pfd_limit`, `analysis.aocs.max_slew_time`,
  `conditions.orbit.decay.max_lifetime`, `conditions.launch.min_frequency_axial|lateral` and `conditions.orbit.duration` are no longer read. A file that still has one gets the error
  `setting.moved_to_requirement` naming the key and the requirement to write; `fune setting set` refuses them; `fune setting unset <path>` removes them.
- **Stays a setting or attribute** (design values and modelling inputs): `ebn0_required`, `system_margin`, `alloc`, growth/uncertainty/harness allowance, `storage_margin`, `usable_momentum_fraction`, `unload_dipole_fraction`,
  `slew_angle`, `dv_margin`, `residual_fraction`, `safety_factor_*` (factors applied to loads, like `system_margin`), `fastener_allowable`, `interference_tolerance`, `cone_clearance_range`, the thermal `[margin]`, ground station `min_elevation`, mode `max_duration`, and the part temperature ranges.

### 7.10 phases/: one file per mission phase

A phase is a stage of the mission (commissioning, nominal operations, disposal). The ID is the file name, and phases are listed by `(order, ID)` (`Design::ordered_phases` is the only place that decides the order).

```toml
# phases/LEOP.toml
label    = "Launch and early operations"
order    = 1                                         # an integer (kept as an integer by the TOML profile, like `count`). Omitted = 0
start    = "Separation from the launcher"            # free text: the condition that starts the phase (optional)
end      = "All subsystems checked out"              # free text (optional)
duration = { value = 30.0, unit = "d" }              # optional, a time
modes    = ["SAFE", "NOMINAL"]                       # the modes used in this phase (optional; references to modes/)
configuration = "STOWED"                            # optional; placement for analyses using this phase (§7.11)

[orbit]                # optional. Same keys as conditions/orbit.toml. If present it REPLACES the design's orbit as a whole for the cases that name this phase (no per-key merge)
label    = "Disposal orbit (250 km)"
altitude = { value = 250.0, unit = "km" }
# ...

[law.NOMINAL]          # optional. Same keys as analysis/aocs.toml [law.<mode>]. Replaces that mode's attitude law for the cases that name this phase
law = "nadir_pointing"
```

- **How a case uses a phase.** A case with `phase = "<ID>"` (§5.1) reads the phase's `[orbit]` in place of `conditions/orbit.toml` as a whole (the epoch, the propagator, the `[decay]` and `[eclipse_season]` settings and so on come
  from the phase's table too, so a phase orbit has to be complete) and the phase's `[law.<mode>]` in place of the design's law for that mode (modes the phase does not list keep the design's law). Its optional `configuration` selects the placement according to §7.11.
  The existing orbit and attitude-law code reads them (the orbit builder takes "the orbit settings in effect"); there is no second orbit builder. A missing input in a phase orbit names the phase file
  (`phases.<ID>.orbit.<key>`, not `conditions.orbit.<key>`), and so does a read of a phase law (`phases.<ID>.law.<mode>`).
- **Orbit from a dated transfer.** The phase's `[orbit]` can set `source = "transfer"` and `maneuver = "<ID>"` instead of Kepler elements (see the orbit settings in §1; no other key is needed), so a cruise phase takes its orbit from the maneuver's dates. The phases page then says "Orbit from <maneuver>" (`PhaseView.orbit_from`).
- **Checks** (`fune check`): the ID rules (`id.invalid`, `id.duplicate`); every entry of `modes` and every key of `[law]` must be a mode (`ref.mode`); `duration` has the Time dimension (`unit.dimension`);
  the `[orbit]` table gets the same checks as the design's orbit (dimensions of the quantities, eccentricity range, `ltdn` format; the targets are `phases.<ID>.orbit.<key>`);
  a case's `phase` must exist (`ref.phase`); a phase's `configuration` must exist (`ref.configuration`); and `case.mode_not_in_phase` (warning) when a case with a phase names a mode that the phase's non-empty `modes` does not list.
- **References.** Phases refer to modes (`modes`, the keys of `[law]`) and cases refer to phases (`phase`); both are in the reference index (`RefSite::PhaseMode`, `PhaseLaw`, `CasePhase`); a phase orbit's `maneuver` refers to a maneuver (`RefSite::PhaseOrbitManeuver`).
  Renaming a mode rewrites the phases, and renaming a phase rewrites the cases. Removing a phase that a case names is rejected by the check (`ref.phase`), as removing a mode that a case names is.
- **Ops**: `CreatePhase`, `SetPhase`, `RemovePhase`, `RenamePhase`, `SetPhaseField` (one value of `orbit.<key>` or `law.<mode>.<key>`; no value removes it, and an emptied table disappears), `CopyPhaseOrbit` (writes the design's current orbit into the phase's `[orbit]` in one step, replacing the current one; it is the starting point of an orbit override), `UnsetPhaseOrbit` and `UnsetPhaseLaw` (remove the whole `[orbit]`, or the whole `[law.<mode>]` of one mode) and `SetCasePhase`.
  An attitude law override is started by writing its kind (`law.<mode>.law`) with `SetPhaseField`, because `AttitudeLawSetting` requires `law` whenever `[law.<mode>]` exists; the file stays loadable at every step.
  `SetPhase` replaces the heading fields (`label`, `order`, `start`, `end`, `duration`, `modes`, `configuration`) and keeps the current `[orbit]` and `[law.*]` when the Op carries none.
- **CLI** (the GUI sends the same arguments to `POST /ops/from_command`): `fune phase ls|show|add|set|rm|rename`, `fune phase set-field <ID> orbit.altitude "550 km"`, `fune phase unset-field <ID> <path>`, `fune phase copy-orbit <ID>`, `fune phase unset-orbit <ID>`, `fune phase unset-law <ID> [<mode>]` (without a mode: every mode),
  `fune phase set <ID> --configuration STOWED` (omit the flag or pass an empty value to clear it, as for other optional heading fields),
  `fune case set-phase <case> <phase>`, `fune case unset-phase <case>` and `fune case set --phase <ID>`. How to write: after the top-level values, `[orbit]` and `[law.<mode>]` are heading tables
  (`fune_store::write::records::PHASE_SECTIONS`).
- **GUI.** The phases page edits the heading fields in a dialog and the overrides in an "Edit overrides" dialog: the orbit override is the same settings table as the design orbit (`SettingsTable`) and the attitude law override is the same fields as the AOCS mode's law (`Attitude`); both take only where the values are written (`FieldEdit`: `usePhaseFieldEdit` sends `phase_field`, the design's own editors use `useSettingEdit`). "Copy the design orbit", "Remove override" and adding or removing a law override send `phase_copy_orbit`, `phase_unset_orbit`, `phase_unset_law` and `phase_field` to `POST /ops/from_command`. Not editable in the GUI: adding an orbit field that is not already in the file (as for the design orbit; use `fune phase set-field`), and removing a single field (`fune phase unset-field`).
- **Duration in analyses.** The `duration` of a phase is read by `orbit.geometry` (the length of each leg) and by the RCS unloading term of `propulsion.dv_budget` (below). The order and the other fields do not drive any analysis, and maneuvers do not read phases (`after` still names a maneuver; §7.7).
- **Attitude-control propellant over the phases** (`propulsion.dv_budget`, row `unloading`). When the design has thrusters of the AOCS role `thruster` (the RCS; not the `propulsion_thruster` of the maneuvers), momentum dumped by thrusters is added to the ΔV budget:
  for every phase with a `duration` (in phase order) `aocs.rw_unloading` is evaluated **once** over its usual representative span in that phase's orbit, attitude law and configuration, and its daily result (secular momentum per orbit × orbits per day, the largest propellant estimate sampled along the signed body axes and body diagonals by the simultaneous-firing rule of `aocs.unload_time`,
  and the ΔV conversion with the spacecraft mass) is multiplied by the phase's days: dumped momentum `ΔH = H_day · T`, propellant `m = m_day · T` (one thruster: `m = ΔH / (L · Isp · g₀)` for the moment arm `L = |r − r_cm|` about the dumped axis),
  ΔV `Δv_day · T`, and the sum over the phases is added to the budget row `unloading` (so the total and the margin include it; `unloading.legs` lists every phase with its duration, `dumped_momentum`, `propellant`, `delta_v` and `worst_direction`).
  A **written** `unloading` maneuver (§7.7) is not replaced: its ΔV and the computed ΔV are both in the row (the row's `includes_rcs_unloading` says so). The attitude-law mode of a phase is the case's mode when a case is selected, else the only mode listed in the phase's `modes` that has an attitude law, else the only law of the design;
  if none of these is unique, the input is missing (note `unloading_inputs_missing`). A phase without a `duration` is listed with `counted = false` and adds nothing; if no phase has a duration, the mission duration (`input = "mission_duration"`) is one leg in the design's orbit.
  The budget excludes a phase if no thruster produces torque opposing momentum along a sampled direction. It reports `unloading_direction` and, when no phase can be counted, `not_unloadable`. For a daily dump that requires more than one day of firing, the estimate still contributes to the budget and `aocs.rw_unloading` reports `rcs_daily_time`.
  Without thrusters (unloading by magnetorquers) nothing is added (note `no_rcs`) and the output is unchanged. Magnetorquers are not used for unloading in this term; for a central body without a magnetic field model `aocs.unload_time` already reports that only the RCS can unload (`mtq_field_gap`).

### 7.11 configurations/: named overlays of part poses

A configuration is a named variant of the placement (stowed, deployed, a cruise arrangement). The placement written in the part files (`mount`, `pose`) is the unnamed **base**; a configuration is a sparse overlay on it, and the ID is the file name (as for modes and phases).

```toml
# configurations/STOWED.toml
label       = "Stowed"
label_en    = "Stowed"                    # optional English name
description = "Paddle folded onto the +X face"

[pose.SAP_PY]          # REPLACES SAP_PY's [pose] as a whole in this configuration (no per-key merge), relative to its unchanged mount point
position    = { x = 2.6, y = -1.5, z = 0.0, unit = "mm" }
orientation = { w = 0.707107, x = 0.0, y = 0.0, z = -0.707107 }
```

- **Names.** `label` is the display name as written (users usually write it in their own language) and the optional `label_en` is the English one. The GUI shows `label_en` in English and, when there is none, the ID (the same rule as for other records with a `label_en`: `nodeName` / `idWithName`); in Japanese it shows the ID with `label`. The keys are written in the order `label`, `label_en`, `description`; a file without `label_en` is unchanged.
- **What it overrides.** The joint law of a part (`[joint.<PART>]`, §7.12) and the pose (`position` and `orientation`) of a part, relative to the mount point written in the part file (for a root, which has no mount, the pose in the body frame, §7.1). The mount target and mount point are not overridable. A part that the file does not list keeps its base pose, and the children of an overridden part follow it through the mount chain.
  Because the table is replaced as a whole, a key that the configuration does not write is the default (a missing `orientation` is the identity), not the base value. A design with no `configurations/` directory has the same files and the same numbers as before.
- **One place decides.** `Design::pose_in(part, configuration)` returns the written pose in effect (the configuration's row, otherwise the part's own `pose`; an unknown configuration is the base). The mount resolution calls it, and nothing else does
  (`cargo xtask check` enforces it); there is no second pose composition. `resolve` also builds a resolved design per configuration (only the mounts and the joint laws differ from the base), and `Resolved::in_configuration(Some(id))` returns it
  (`None` and an unknown ID return the base). These per-configuration designs are not part of any API output. Analyses read the effective resolved placement through the projection context.
- **Checks** (`fune check`): the ID rules (`id.invalid`, `id.duplicate`); a key of `[pose]` must be a part (`ref.part`); a pose gets the same checks as a part's `pose` (`unit.dimension`, `unit.parse`, `pose.quaternion_norm`; the targets are `configurations.<ID>.pose.<PART>`);
  and nothing is special for a root (the warning `configuration.pose_without_mount` of the first version is gone: a root's override is its body-frame pose in that configuration). `outline.root_pose` (warning, §5.3) is also given for a configuration that overrides the outline root's pose.
- **References.** The keys of `[pose]` are part references in the reference index (`RefSite::ConfigurationPose`). Renaming a part rewrites the key, and removing a part removes its row (and an emptied `[pose]`), the same policy as a mode's part rows. The launch and phase selections are indexed as `RefSite::LaunchConfiguration` and `RefSite::PhaseConfiguration`. Renaming a configuration rewrites both selections. Removing it while either site names it is rejected with `ref.configuration`.
- **How to write.** After the top-level values, `[pose.<PART>]` are heading tables with inline `position` and `orientation`, followed by the `[joint.<PART>]` tables (`fune_store::write::records::CONFIGURATION_SECTIONS`). `fune fmt` keeps this form.
- **Ops**: `CreateConfiguration` (refused if the ID exists), `SetConfiguration` (writes `label`, `label_en` and `description`; an empty `label_en` removes the key, creates the file if missing, keeps the `[pose.*]` and `[joint.*]` rows), `RemoveConfiguration`, `RenameConfiguration` (moves the file and follows the reference index to rewrite launch and phase selections),
  and `UnsetConfigurationPose` (removes one part's override; an emptied `[pose]` table disappears and the heading stays; refused if the part has no override there, so a repeated reset is an error and not a silent no-op).
  **Placing a part in a configuration is the same `Place` Op as placing a part**, with one more optional `configuration`: the pose (`position`, `orientation`) is written to `[pose.<PART>]` of that configuration's file as a whole instead of the part's own `[pose]`, which is left untouched.
  The rules: `on` and `point` may be omitted, and if given must equal the part's mount (re-mounting per configuration is not possible, and `--root` is refused; for a root, giving a mount target is a re-mount and is refused too); the pose of a part with no mount is its body-frame pose; at least one of `position` and `orientation` is required (to go back to the base pose, remove the override); an unknown configuration or part is refused.
  The Op JSON is unchanged when `configuration` is absent.
- **Placing in vehicle coordinates** (`fune part place --body-pos`, the GUI's 3-D drag, `POST /parts/{id}/place_body`) takes the configuration too. The body position is read in the resolved design of that configuration (`Resolved::in_configuration`), because the parents' poses may be overridden there, and converted to the mount-local pose by the same `fune_projection::pose::body_to_mount_local` as in the base; the result is a `Place` with `configuration`.
- **Reading.** `PartRow.mount` and `PartRow.body` (part listings and the part detail) take an optional configuration (`GET /parts?configuration=`, `GET /parts/{id}?configuration=`, `PartViewRequest.configuration`, `fune part ls|show --configuration <ID>`) and return the poses in that configuration; an unknown configuration is an error (it is not read as the base).
  `MountView.overridden` tells whether the configuration overrides the part's pose (the written `authored_*` values and `relative` are then the override). `GET /configurations` and `GET /design` (`configurations`) list the configurations: ID, label (the label, or the ID when there is none), `label_en` (or null), description, the overridden part IDs, and the initial values of the editing fields.
- **Diagnostic when the base mount changes.** `[pose.<PART>]` is relative to the part's base mount point, so `Place` on a part's own mount (without `configuration`) that changes `on` or `point` while a configuration overrides that part returns the warning `configuration.mount_changed` for each such configuration (the warning follows a rename of the part or the configuration in the same plan, and is not given when the same plan removes the override)
  (target `configurations.<ID>.pose.<PART>`, with the location of the row). It is a warning of the edit (in the Op result's diagnostics), not of a stored design, because the check of a stored design cannot know that the mount changed. Moving a mount point of the parent (`SetMountPoint`) is not detected.
- **CLI** (the GUI sends the same arguments to `POST /ops/from_command`): `fune configuration ls|show|add|set|rm|rename` (`add` and `set` take `--label`, `--label-en` and `--description`; `ls` adds an "English name" column only when some configuration has one), `fune configuration unset-pose <ID> <PART>`,
  `fune part place <PART> --configuration <ID> --position "…" --rotation "…"` (`--on`/`--point` optional; `--body-pos "x y z mm"` reads vehicle coordinates in that configuration), and `fune part ls|show --configuration <ID>`.
- The Layout page switches between Base and named configurations using the `configuration` URL parameter. In a named configuration, 3-D dragging and the placement fields write pose overrides (a root part's pose can be overridden too), the mount controls are disabled, and **Reset to base** removes the selected part's override. The configuration menu manages the records, and component detail lists the part's overrides and mount-relative poses.
  The center-of-mass marker is the structure mass-properties analysis requested with the selected configuration, so it follows the configuration being viewed.
- **Analysis selection.** `fune analyze <id> --configuration <ID>` and the `configuration` field of `POST /analyses/{id}` select a configuration explicitly when the input is built from a design. The request rejects an unknown ID.
  Otherwise `structure.launch_fit`, `structure.static_load`, `structure.modal_estimate`, and `structure.modal_fem` use the launch selection. Other analyses use the configuration of the effective case's phase. A case can name a phase.
  If the applicable selection is absent, the analysis uses the base placement. A saved selection that names an unknown ID is an error in `fune check` and appears as a missing input with configuration candidates when projected.
  The result includes `configuration` and `configuration_source` (`explicit`, `launch`, or `phase`) when a named configuration is selected. Base results omit both fields. A nested case context resolves from the base again and carries any explicit request selection.
- **Launch fit from the parts.** When the launch selection (or an explicit one) is in effect, `structure.launch_fit` measures the envelope from the boxes of all parts in that configuration (§5.6). The demo is the worked example: `configurations/STOWED.toml` folds the deployable paddle `SAP_PY` (2 × 226 × 366 mm, hinged on the +Y face at its +X edge, cells facing +X when deployed) flat onto the +X face:

  ```toml
  [pose.SAP_PY]   # relative to the hinge point of PANEL_PY (50, 114.5, 0) mm, which stays as it is
  position    = { x = 9.2, y = -111.5, z = 0.0, unit = "mm" }
  orientation = { w = 0.0, x = 0.0, y = 0.0, z = 1.0 }   # 180 degrees about the hinge line (body z)
  ```

  Hand calculation (mm). The deployed paddle centre is the hinge + (0, 111.5, 0) = (50, 226, 0). Turning it 180 degrees about the hinge line (z) puts the centre at the hinge + (0, -111.5, 0) in y, so y = 3.0 and the box spans y = -110 to 116, covering the face (y = ±113); z is unchanged (±183).
  Its x is set by the hinge bracket offset: the paddle plane is moved 9.2 mm out of the hinge's plane to x = 59.2 (58.2 to 60.2), so that it clears the +X panel: the solar panel `SP_PX` reaches 52.8, and the sun sensor `SS_PX`, which sticks out of the panel, reaches 56.5.
  The turn puts the cells (0.3 mm thick, 2 mm from the paddle plane on the cell side) on the body side, at 57.05 to 57.35: the gap to `SS_PX` is 57.05 - 56.5 = 0.55 mm and to `SP_PX` 57.05 - 52.8 = 4.25 mm (the paddle plate itself is 1.7 mm and 5.4 mm away). The cells face the body in this configuration.
  `structure.interference` in `STOWED` has no overlap that the base placement does not have; the 1 mm hinge-edge overlap of `SAP_PY` and `SP_PY` in the base disappears.
  The sun sensors `SS_MX`, `SS_PX`, `SS_MY` and `SS_MZ` protrude from their panels by about the same amount (the box centre is one panel thickness beyond the panel's mount plane, 1.5 mm on the ±X and −Y panels and 2 mm on the −Z panel, and the box is 10 mm thick: on the ±X panels the outer face is at 56.5 mm from the centre and the inner face at 46.5 mm). `SS_MX`, `SS_PX` and `SS_MY` are on the −X, +X and −Y faces, and `SS_MZ` is on the −Z face (it was on the +Y face beside the paddle hinge, where the paddle's swept region reaches the sensor and the paddle is in its field of view at every angle, so the joint sweeps of `structure.interference` and `structure.cone_clearance` found it overlapped). `SS_MX` and `SS_PX`, on the ±X panels, are placed at y = −80 mm, z = −150 mm, away from the paddle and clear of the camera, where the nearest internal box (`RW_Y`, at the −X sensor) leaves a 1.5 mm gap.
  The stowed extent (every box that has a `size`): x from -56.5 (`SS_MX`) to 60.2 (`SAP_PY`) = 116.7 mm against the dispenser's 125 mm (margin 7.1 %); y from -119.5 (`SS_MY`) to 116 (`SAP_PY`) = 235.5 mm against 245 mm (4.0 %); z from -190 (`SS_MZ`) to 184 (`PANEL_PZ`) = 374 mm against 380 mm (1.6 %).
  `LEOP` selects `STOWED` (cases on that phase are judged stowed), and so does the launch selection (`conditions/launch.toml`, `configuration = "STOWED"`), so `structure.launch_fit` measures the stowed assembly.
- The phase dialog on the Phases page sets the phase's `configuration` (a select of the existing configurations; blank means the base placement).
- The GUI sets and clears the launch selection in the "Conditions" table of the Settings page, with a select of the existing configurations (the API returns them as the setting's `choices`, as for `conditions.orbit.source`). The key is listed even when it is not written. The empty choice is "Not set", which means the base placement. Choosing one sends the Op of `fune set conditions.launch.configuration <ID>`, and the empty choice sends the Op of `fune setting unset conditions.launch.configuration`, so the files are the same as those the CLI writes. A saved ID that is not in the design stays in the select marked "not in the design", and choosing another entry fixes it.

### 7.12 [joint]: a part that moves during operation

A part may move relative to the spacecraft body while it operates. The main case is a solar array paddle on a drive mechanism: the body keeps its attitude law (nadir pointing, say) while the paddle turns about a drive axis to follow the Sun. The general form is **one optional one-axis joint on a part, with a law that gives its angle at each time**. Two axes are two jointed parts chained through the mount chain (there is no second type). A configuration (§7.11) replaces a pose; a joint is a time-varying rotation on top of the pose in effect. A configuration or a mode can replace the law of a joint.

```toml
# parts/SAP_PY.toml (after [pose]; keys are written in this order)
[joint]
axis  = { x = 0.0, y = 1.0, z = 0.0 }                   # rotation axis in the part's own frame, through the origin of the part's pose
law   = "sun_tracking"                                  # sun_tracking / fixed
track = { x = 1.0, y = 0.0, z = 0.0 }                   # the part-frame direction to turn toward the Sun (sun_tracking)
angle = { value = 0.0, unit = "deg" }                   # the fixed angle (fixed; sun_tracking does not use it)
range = { min = -180.0, max = 180.0, unit = "deg" }     # optional travel limits (the form of a range value)
max_rate = { value = 0.5, unit = "deg/s" }              # optional upper limit of the drive rate
```

- **Angle convention.** The joint angle θ is a right-handed rotation about `axis` (a direction in the part's own frame; its length does not matter). θ = 0 is the pose in effect: the written `[pose]`, or the pose a configuration puts in its place (the joint rotates whichever pose is in effect). Children mounted on the part follow through the mount chain, so the cells of the demo's paddle (separate parts mounted on `SAP_PY`) turn with it.
- **`sun_tracking`.** θ(t) brings `R(axis, θ)·track` closest to the body-frame Sun direction `s(t)`. With the unit axis `a`, project both onto the plane perpendicular to the axis, `t⊥ = t − (t·a)a` and `s⊥ = s − (s·a)a`, and take `θ = atan2( a·(t⊥ × s⊥), t⊥·s⊥ )`. What is left is the part of the Sun that lies along the axis: the incidence angle on a surface whose normal is `track` is the Sun's angle out of the plane of rotation. If the Sun is along the axis (a projection shorter than 1e-9 of a unit vector) the angle is undefined: the angle of the previous sample is held (the first sample holds 0, inside the range). With `range`, the angle is the one inside `[min, max]` nearest to the ideal one, measured with wrap-around (an equivalent angle a full turn away is accepted; otherwise the nearer end, `min` on a tie). The angle follows the geometry during eclipse too.
- **`max_rate`, the drive rate limit.** Without it, a tracking joint is at the angle of its law at every sample. With it, the angle moves from the one of the previous sample toward that target by at most `max_rate` times the time between the samples, and stays behind until it catches up: when the Sun moves faster than the drive, and when the target jumps to the other end of the `range`. A joint with a `range` turns only through its range, so it goes the long way round; a joint without one turns the short way. When the range is wider than a full turn, the joint turns to the nearest angle inside it that points the same way, so it can go on past half a turn. The first sample of a series is at the target. During eclipse the joint keeps turning, so a slow drive uses the eclipse to come back. The limit belongs to the mechanism: it applies to whichever `sun_tracking` law is in effect and does nothing to a `fixed` one (a change of mode or configuration has no transition). Power, shadows, the thermal external heat and the sensor field of view compute the angle in the same way (`SolarJointLaw::step`), each at its own samples.
- **`fixed`.** θ = `angle` (default 0). An omitted `angle` is checked as 0, and an angle is compared with the range without a tolerance (the same comparison as the analysis).
- **A law for a configuration or a mode.** A `[joint.<PART>]` table in `configurations/<ID>.toml` or `modes/<ID>.toml` replaces the `law`, `track` and `angle` of that part's `[joint]` as a whole while the configuration or the mode is in effect (no per-key merge). `axis`, `range` and `max_rate` belong to the mechanism, so they stay in the part file and are not accepted here.

  ```toml
  # modes/SAFE.toml
  [joint.SAP_PY]
  law   = "fixed"
  angle = { value = 0.0, unit = "deg" }
  ```

  **The law in effect is the configuration's, otherwise the mode's, otherwise the part's.** A configuration is a mechanical state (a stowed paddle is held down whatever the mode asks for), so it wins. `Design::joint_in(part, configuration, mode)` is the only place that decides (`cargo xtask check` enforces it). A mission phase has no joint law of its own: it selects a configuration (§7.10), and with it that configuration's laws.
  Which mode is meant depends on the analysis. An analysis of one case uses the mode of the case; a case without a mode uses no mode law. `thermal.transient` uses the mode of the thermal condition it selects (`[case.*] mode` in `analysis/thermal.toml`), not the mode of the analysis case. The analyses that run several modes (`power.solar_sunlit`, `power.energy_balance`, `power.sizing`, `power.thrust_balance`, `thermal.steady`, the system mode views) use the law of each mode while that mode runs.
- **Checks** (`fune check`): `joint.axis_zero` (zero axis), `joint.track_missing` (a `sun_tracking` joint without `track`), `joint.track_zero`, `joint.track_parallel` (`track` parallel to the axis: turning about the axis cannot move it), `joint.direction` (an axis or `track` with a unit or frame), `joint.range` (`min >= max`, or a range wider than four turns, which is a unit mix-up and not a joint travel), `joint.angle_range` (a fixed angle outside the range), `joint.max_rate` (a rate that is not a positive number), `joint.unused` (a warning: `track` with `fixed`, `angle` with `sun_tracking`), `unit.dimension` / `unit.parse` (the angle and the range are in angle units, `max_rate` in an angular velocity unit), and unknown keys are read errors. A law written in a configuration or a mode gets the same checks against the axis and the range of the part; its key must be a part (`ref.part`) that has a `[joint]` (`joint.override`). Every part with a joint also gets the **information `joint.scope`**: how power, thermal, the sensor field of view, mass properties and the attitude analyses use the joint (below).
- **What uses it today.** The power analyses: every solar panel's normal at each sample is `R(axis, θ(t))·normal`, in `power.solar_sunlit`, `power.orbit_generation`, `power.energy_balance`, `power.sizing` and `power.thrust_balance` For shadows, the joint rotates the attached boxes and receiving faces about the axis through the part origin (`docs/analyses/power.md`). **The mass properties** (`structure.mass_properties`, `propulsion.mass_properties`) give their result at the written pose with every `fixed` joint at its `angle` (chained ones compose) and add, for each joint with a mass on it, the envelope of the centre of mass and the principal moments over the joint's range (`range`; a full turn without one; a `fixed` joint is not swept), with the part and everything mounted on it turned about the axis through the part origin (`docs/analyses/structure.md`). **The attitude analyses take the worst case from that envelope** (`aocs.slew_time`: the largest moment about each body axis; the gravity-gradient torque: the tensor at the largest difference of principal moments; the aerodynamic, solar-pressure and thrust-error arms: the centre of mass in the range that gives the largest torque), say which joint, angle and value they used in an information check, and use the per-joint envelopes independently (`docs/analyses/aocs.md`). **The thermal analyses** (`thermal.steady`, `thermal.transient`, the orbit heat series) turn the normal of every external surface of the part and of everything mounted on it to the joint angle in effect at each sample, for direct solar, albedo and planetary infrared, and, when part shadows are on, rotate the boxes and receiving faces for the direct-solar shadows and find the covering and facing boxes of each face again on the moved boxes, so the albedo, planetary infrared and emission to space follow the covered and facing fractions of the pose (`docs/analyses/thermal.md`). **The sensor field of view** (`aocs.sensor_fov`) turns the boresight of the part, and of every sensor mounted on it, to the joint angle in effect at each sample, before it measures the angles to the Sun, the limb and the other bright bodies (`docs/analyses/aocs.md`). **Interference and cone clearance** (`structure.interference`, `structure.cone_clearance`) keep the written pose as their result and add, for each joint, the pairs of boxes that overlap and the parts that enter a sensor, antenna or plume cone at some angle of the range, on the same grid of angles as the mass properties (a `fixed` joint at its written angle; the jointed part, everything mounted on it and a carrier on it turn about the axis through the part origin). They report the joint, the angle intervals and the worst value, state the step limit (a contact between two samples shallower than the stated margin can be missed), and keep acknowledged pairs acknowledged (`docs/analyses/structure.md`). **Everything else keeps the written pose**: thermal internal view factors, enclosure radiation, conduction and the thermal image, the launch analyses, `orbit.decay` and the 3-D view. The launch analyses (`structure.launch_fit`, `structure.static_load`, `structure.modal_estimate`, `structure.modal_fem`) do so on purpose: a deployable is held down at launch, so the pose of the launch configuration is the pose to analyse: they turn no part by a joint, and ignore a law written in a configuration or a mode (the one indirect path, the propellant for unloading, is described in `docs/analyses/structure.md`). The natural frequencies of the deployed spacecraft as a function of a joint angle are out of scope. RCS unloading takes the headline centre of mass and turns the thrusters by a `fixed` angle; a tracking joint stays at the written pose there. The power and thermal results say so (the check `joint_pose`). A design with no `[joint]` is unchanged in files and numbers.
- **Several joints on one chain.** A solar panel part uses the joint found on itself or on an ancestor in its mount chain. If more than one joint lies on the chain of a solar surface, this stage does not compute it: the power projection reports a missing input that names the panel and the joints, and never uses one of them silently. The thermal analyses and the sensor field of view compose the rotations from parent to child along the mount chain.
- **Resolution.** `ResolvedPart.joint` carries the part's own joint in SI (`axis` and `track` as written, the angle and the range in rad, the rate limit in rad/s). An angle, a range or a rate limit that cannot be read (its unit, or a rate that is not positive) is not taken as 0 or as no limit: every analysis that uses it reports the part as a missing input. An `angle` that is not written is 0, and a `range` or a `max_rate` that is not written is no limit. The projection expresses the axis and `track` in the body frame of the configuration in effect (`fune_projection::pose::to_body`, as for any direction).
- **Reading and editing.** `fune part joint <PART> --axis "0 1 0" --law sun_tracking --track "1 0 0" [--angle "0 deg"] [--range "-180 .. 180 deg"] [--max-rate "0.5 deg/s"]` replaces the joint as a whole; `fune part joint <PART> --rm` removes it. The range is written like a range value (`min .. max unit`). With `--configuration <ID>` or `--mode <ID>` the command writes that file's `[joint.<PART>]` instead (`--law` with `--track` or `--angle`; `--axis`, `--range` and `--max-rate` are refused), and `--rm` removes it. Removing the joint of a part also removes the laws written for it in configurations and modes; renaming or removing the part follows into them, and copying a mode copies them. The Ops are `SetJoint` and `SetJointOverride` (`POST /ops`), and the same typed text goes through `POST /ops/from_command` (`part_joint`); both produce the same file. The component page of the GUI has a Joint section with Add, Edit and Remove that sends exactly this text. `fune part show`, `PartRow.joint` and the Joint section show the joint with the laws of the configurations and modes; the GUI does not edit those laws. Undo and redo work as for any edit. The section is written after `[pose]` and before `[mount_points.*]`; `fune fmt` keeps this form.
- **In the demo** (`fixtures/demo-6u`). The deployable paddle `SAP_PY` has a `sun_tracking` joint: the axis `0 1 0` is the paddle's length (the hinge-to-tip direction, through the part origin), `track` is `1 0 0` (the direction the cells face) and the range is `-90 .. 90 deg`. The modes `NOMINAL` and `SAFE` point +X at the Sun, so the joint stays at 0° there; `MISSION` and `DOWNLINK` point the nadir, and the paddle follows the Sun's component in the body X-Z plane (the Sun's component along the axis cannot be followed by a turn about it). The folded `STOWED` configuration replaces the pose, and θ = 0 is that pose, so the headline results of the launch analyses are unchanged (the range sweeps of `structure.interference` and `structure.cone_clearance` still turn the folded paddle over its range, since the demo's `STOWED` writes no `[joint.SAP_PY]`; a `fixed` law there would leave only its angle). The demo's sun sensors stay out of the paddle's swept region and field of view as far as the faces allow: `SS_MZ` is on the −Z face, and `SS_PX` and `SS_MX` are at the −Y end of the ±X faces.

### 7.13 tables/: tables of states

A trajectory designed elsewhere (a low-thrust arc, an external ephemeris) goes in `tables/`: `tables/<ID>.csv` holds the numbers and `tables/<ID>.toml` says what they mean.

```toml
# tables/CRUISE.toml
label   = "Low-thrust cruise"
type    = "states"                  # positions and velocities over time (the only type for now)
central = "sun"                     # the origin of the positions and velocities
frame   = "ecliptic"                # "equatorial" (J2000 mean equator, EME2000) or "ecliptic" (J2000 mean ecliptic)
epoch   = "2030-01-01T00:00:00Z"    # the date of time 0; only with units.time

[units]
time     = "d"                      # omit it when the time column holds dates
position = "au"
velocity = "km/s"
```

```csv
time,x,y,z,vx,vy,vz
0,-0.1757,0.9672,0.0,-29.78,-5.35,0.0
5,-0.2598,0.9489,0.0,-29.19,-7.96,0.0
```

- **The meaning has no defaults.** `type`, `central`, `frame`, `units.position` and `units.velocity` are required, because a forgotten one would silently give another orbit.
- **Times** are either numbers with `units.time`, counted from `epoch`, or, without `units.time`, dates in ISO 8601 UTC (`2030-01-01T00:00:00Z`; `epoch` is then not written). Leap seconds and the difference between UTC and TDB (about 69 s) are ignored, as everywhere in fune.
- **The CSV** has a header row. The columns are found by name (`time`, `x`, `y`, `z`, `vx`, `vy`, `vz`), in any order, and other columns (a mass, a thrust) are not read. Empty lines and lines that start with `#` are skipped. Quotation marks are not supported. At most 100 000 rows.
- **The rows** need increasing times, at least two of them. Between the rows the state is interpolated from the positions and velocities (cubic Hermite); on a circular orbit the relative position error is `(2π/n)⁴/384` for `n` rows per revolution (4e-8 at 100, 3e-5 at 20). A velocity that jumps between two rows (an impulsive burn) is smoothed over that interval.
- Both files are part of the design: they are tracked in git and are in the revision.

`fune check` reports, with the file and the line:

| Code | Severity | When |
|---|---|---|
| `table.no_data` | error | there is no CSV of the same name |
| `table.undeclared` | warning | a CSV directly under `tables/` has no TOML, so it is not read |
| `table.syntax` | error | the header lacks a column, or a row cannot be read. One such row makes the whole table unusable |
| `table.unusable` | error | a unit has the wrong dimension, `epoch` or a date cannot be read, or the times do not increase |
| `table.velocity_mismatch` | warning | the change of position between two rows differs by more than 10% from what the velocities give: a wrong unit or column of the velocity, or rows too far apart |

**Import.** `fune table import <ID> <file> [--label …] [--segment N] [--replace]` converts a CCSDS OEM file (Orbit Ephemeris Message, KVN text) into this CSV and TOML (Op `import_table`; over HTTP, `table_import` in `POST /ops/from_command` with the text of the file returns that Op without writing anything, and `POST /ops` applies it). Analyses never read the OEM file. What a table cannot hold is refused with the reason, never replaced by something close:

- **Frame**: `EME2000`, `J2000`, `ICRF` or `GCRF`, all taken as the J2000 mean equator (they differ by less than 0.03 arcseconds).
- **Origin** (`CENTER_NAME`): the Sun, the Moon or a planet. Barycentres are refused.
- **Time system**: `UTC`, or `TAI`, `TT`, `TDB` and `GPS`, which are converted to UTC with TAI − UTC = 37 s. That holds from 2017-01-01, so earlier dates in the systems other than UTC are refused; dates in UTC have no such limit.
- **Segments**: a table is one segment, because the states must not be interpolated across the boundary. A file with several needs `--segment`; without it the command lists them.
- Rows outside `USEABLE_START_TIME` and `USEABLE_STOP_TIME` are dropped. Accelerations, covariances and the interpolation method named in the file are not used. The XML form is not read.

An orbit takes a table with `source = "table"` and `table = "<ID>"`, in `conditions/orbit.toml` or in a phase's `[orbit]` (§1).

### 7.14 tools/: your own analyses

A calculation of your own goes in a folder `tools/<ID>/`, with the code and a settings file `tool.toml`. `fune tool new <ID>` creates one with an example, `fune tool add <FILE>` takes code you already have, and `fune tool ls` lists them; [Write your own analysis](guide/custom-analyses.md) goes through it step by step. `fune analyze tools.<ID>` runs it, after you have approved the code. How the code gets the inputs and gives the result is in [tool-protocol.md](tool-protocol.md).

```toml
# tools/drag/tool.toml
label       = "Drag"
description = "Drag force on the bus"
script      = "drag.py"                             # Python, or: bin = "bin/drag" (an executable)
timeout     = { value = 2.0, unit = "min" }         # optional

[inputs]                                            # the name in the code = the value to pass
altitude = "conditions.orbit.altitude"
mass     = "CAM.mass"
power    = "CAM.power.on"
total    = { analysis = "structure.mass_properties", value = "total_mass" }

[outputs]
force = { dimension = "Force", label = "Drag force" }
```

- **The program** is one file inside the folder, written relative to it with `/`: `script` for Python (`.py`) or `bin` for an executable, not both.
- **An input** is a path of the design, written as in `fune set` (an attribute or a field of a part, or a setting), or a value that fune computes, written as `{ analysis = "…", value = "…" }`. `structure.mass_properties` offers `total_mass`, `center_of_mass`, `inertia` (about the center of mass) and `principal_moments`, in the body frame. The unit is not written: the value carries its own. An attribute with a value per state needs the state (`CAM.power.on`).
- **Input and output names** follow the rules of attribute names, and cannot be reserved words of Python.
- **The quantity of an attribute** has to be clear, so that a torque is not taken for an energy: when the units of its definition fit two quantities (`K` is a temperature or a temperature difference), write `dimension` in the definition.
- **An output** declares its dimension (`Mass`, `Force`, `Dimensionless`, …). `label` is optional.
- **Only `tool.toml` is design data.** fune does not read the other files and directories in the folder (`pyproject.toml`, a CSV of the code), and does not warn about them.
- **Renaming** a part, an attribute definition, a ground station or a communication link rewrites the inputs that name it. Another name inside a path of a setting (a thermal node, for example) is not followed: the renaming is refused by the check `ref.setting`, and the input has to be changed first.

`fune check` reports, with the file and the line:

| Code | When |
|---|---|
| `tool.program` | `script` and `bin` are both written or both missing, or the path is outside the folder or not a `.py` file |
| `tool.timeout` | the time limit is not a time, or not positive |
| `tool.name` | the name of an input or an output cannot be used |
| `tool.input` | the path of an input cannot be read, the state is missing or unknown, or the analysis does not offer the value |
| `tool.dimension` | the dimension of an output is unknown, or the units of an input's attribute do not tell which quantity it is |
| `ref.part`, `ref.attribute`, `ref.setting` | an input names a part, an attribute or a setting that does not exist |

All are errors. A value that is not written in the design is not an error here, because a design in progress has such values.

#### Approving and running

The code of an analysis runs with your permissions, so opening a design of someone else must not run it. fune starts it only for the command `fune analyze tools.<ID>`, and only when you have approved the code on this computer.
`fune check`, the other analyses and the GUI never start it, and the compliance table of the requirements starts it only with `--run-tools` (see below).

```bash
fune tool approve drag                # after reading the code: allow it as it is now
fune analyze tools.drag               # run it
fune analyze tools.drag --approve     # both at once, handy while you are writing the code
```

- **An approval covers the contents of the folder at that moment**, for this place of the project. After any change to the settings file, the code or another file of the folder, it has to be given again; the message says which files differ.
- **It is recorded for you on this computer, outside the project**: in `$IWAFUNE_STATE_DIR`, otherwise `$XDG_STATE_HOME/iwafune`, otherwise `~/.local/state/iwafune`. An approval cannot come with a design.
- Names starting with `.` and `__pycache__` are not part of the approval, nor is `target` when the analysis is an executable. fune keeps Python from using a planted `__pycache__` or `.python-version`. The executable itself always counts, wherever it is. A link to a file outside the folder is refused.
- `fune tool new` and `fune tool add` create a folder and never write into one that exists. They do not approve or run the code. To make the lock file they use uv without building packages, because that would run code of the package.
- The packages of a Python analysis are those of its lock file. fune does not notice when someone edits the environment that uv made from it.

**Python** runs with [uv](https://docs.astral.sh/uv/), which has to be installed. Write the packages at the top of the script ([inline script metadata](https://docs.astral.sh/uv/guides/scripts/)) and create the lock file next to it with `uv lock --script drag.py`; without a lock file that matches, the code does not run.
uv first prepares the environment, which may download packages. The code then runs without uv using the network. **An executable** (`bin`) is run as it is; fune does not build it.

- The inputs are read for the case (`--case`) and the configuration (`--configuration`) of the run, as for the built-in analyses: the side of the uncertainty, and the orbit and attitude laws of the phase. The mass properties use the same case and configuration, and parts without a mass are listed because they are left out.
- When an input has no value in the design, the code does not run and the missing paths are listed.
- The code runs in its folder. After the time limit (`timeout`, 60 s unless written) it is stopped, together with the processes it started. A result can have up to 16 MiB, and the last 64 KiB of what the code printed are kept as the log.
- **The result is kept** in `.fune/runs/` and is given again while the inputs, the settings file and the code are the same (`--rerun` runs the code anyway). When one of them changes, the earlier result is not used. A failed run is not kept. If the code reads something else, such as a file outside the folder or the time, fune does not notice that it changed.
- The exit code is 1 when an input is missing, the run fails or a check is a violation, and 3 when the code is not approved.

**Requirements** can name one of your analyses in `[verify]`: `analysis = "tools.<ID>"`, with the `key` of a check that the code returns (§7.9). The verdict is the one the code gives; the value of the requirement is not passed to the code or compared with an output.
The compliance table uses the kept result of approved code for the present inputs. Without one, the requirement is not verified (`not_run`), and the reason names the command to run.
`fune requirement compliance --run-tools` runs the code that the requirements name, for this table only: it neither asks for an approval nor records one, and it uses a kept result only when the code is approved. It is for CI ([example](guide/custom-analyses.md#in-ci)) and for code you trust.

## 8. Allocations and margin policy (budget/)

Allocations are gathered in a single file rather than scattered across subsystem directories.

- The system lead decides allocations, while the AOCS lead touches `parts/aocs/`; the owners differ. `CODEOWNERS` can assign review owners separately.
- Allocations move together. A change such as "shift 0.2 kg to AOCS and reduce PAYLOAD" takes one file and two lines of diff.
- The total can be checked in one file. `check()` verifies "total of allocations ≤ limit × (1 − system margin)" and emits a warning if exceeded.

```toml
# budget/allocation.toml (the limits are requirements with `verify.budget`, §7.9, not keys here)
[mass]
system_margin = 0.10

[mass.alloc]
aocs      = { value = 2.0, unit = "kg" }
cdh       = { value = 0.8, unit = "kg" }
comm       = { value = 1.0, unit = "kg" }
power       = { value = 3.2, unit = "kg" }
payload   = { value = 1.5, unit = "kg" }
structure = { value = 2.3, unit = "kg" }

[power]
system_margin = 0.15

[power.alloc]
aocs    = { value = 8.0, unit = "W" }
cdh     = { value = 2.5, unit = "W" }
comm     = { value = 4.0, unit = "W" }
power     = { value = 1.5, unit = "W" }
payload = { value = 5.0, unit = "W" }
```

```toml
# budget/policy.toml
[growth]                 # growth margin per maturity (multiplied onto mass and power)
off_the_shelf = 0.05
modified      = 0.10
new           = 0.20

[uncertainty]            # default width (±) applied to values with no uncertainty written
off_the_shelf = 0.03
modified      = 0.10
new           = 0.20

[harness]
allowance = 0.05         # fraction of bare dry parts mass; the recorded harnesses replace it when they are heavier
```

An allocation key is a subsystem ID or a part ID. Allocation is possible even if the subsystem directory does not exist yet. Parts such as assemblies (`SAP_PX`) can also be allocated to, but IDs of arbitrary folders are not accepted.
Aggregation gives priority to parts with an explicit allocation and to the nearest ancestor assembly, and otherwise gathers into the part's subsystem (including subsystems determined by role). Those without a subsystem go in the "Other" row. Only allocations of the same budget kind are used, and allocation targets of other kinds have no effect. The budget reports an input error for any allocation whose unit it cannot convert to SI in the budget kind’s dimension.
**The limit of a budget is held by a requirement**: the `at_most` requirement with `verify.budget = "<kind>"` (§7.9; several → the smallest applies). The old `limit` key is no longer read and `fune check` reports it (`setting.moved_to_requirement`).
For a kind with no such requirement, `fune check` emits the warning "limit not set" (`budget.limit_unset`), does not judge against a limit, and returns the current total. The budget view names the requirement that decided the limit (`limit_requirement`). `fune init` does not set a mass limit and does not embed a display name in the SAFE mode.

**Stored data in the data budget.** Both the data budget and `cdh.data_budget` compute the volume generated over `analysis.cdh.retention` in `analysis/cdh.toml`. Set it with `fune set analysis.cdh.retention "2 d"`. The default is one day. The budget reports the effective `retention` and applies its system reserve when comparing stored data with the requirement. Compliance uses the budget total for each quantified case.

**Propellant in the mass budget**: the mass budget (`fune budget mass`, `GET /budgets/mass`, and the mass budget in the overview) outputs a "Propellant" row
after the rows of the parts' dry mass. Its value is taken only from the propellant loaded according to the propulsion analysis `propulsion.propellant` (the portion used with margin + the remaining portion), without applying growth margin,
and is not made an allocation row. The totals give both dry (`total`; parts and the harness) and with propellant (`propellant.wet.total` = dry + propellant), and both are compared with
limit × (1 − system margin) (the verdict uses the same `budget_rollup`). If there is no propulsion subsystem (maneuvers, or parts with the role `propulsion_thruster` or `propellant_tank`), the row is not output and the reason `no_propulsion` is returned;
if propulsion inputs are insufficient, `missing` (with the missing inputs); if the analysis fails, `failed` (the wording is in the CLI and Web). `fune budget mass` exits with code 1 for `missing` or `failed`, when the propellant lacks RCS unloading propellant that cannot be computed (`propellant.uncounted_unloading`; the wet total is then never `ok`, and a mass requirement stays violated if the counted mass already exceeds the limit, otherwise it is not verified), or when either the dry or the wet total violates the limit. The overview's mass margin card, when propellant is counted, shows the with-propellant
margin, verdict and fill, and adds both the dry and with-propellant totals in the footer. The dry mass in the propulsion analysis (`analysis.propulsion.dry_mass`, or the parts' total if absent)
does not include growth margin, so the with-propellant total is larger than `propulsion.propellant`'s `wet_mass` by the growth margin and the harness mass.

## 9. Output destinations for Derived

The basic rule for Derived is "do not save". Output destinations differ by purpose. Some are implemented and some are planned; the status column says which.

| Output | Location | Tracked in git | Purpose | Status |
|---|---|---|---|---|
| Things that can be computed immediately, such as budgets and mass properties | none (in memory) | — | GUI and CLI display. Recomputed every time | implemented |
| The edit history for undo and redo | `.fune/history.jsonl` | no | `fune history`, `fune undo` and `fune redo` (the files each edit changed, before and after) | implemented |
| Tables and figures for a design report | `exports/report/` (`fune report export`, [report.md](report.md)) | your choice | files you include from your own Typst document. `exports/` is not read as design data | implemented |
| Run results of analyses and SIM | `.fune/runs/<analysis>/<case>/<fingerprint>/` | no | cache, and manual re-runs | implemented for your own analyses (§7.14; the latest results of each case) |
| Results to keep | `results/<name>/` | yes | only those chosen with `fune results pin`. Shown at reviews and design reviews | planned (no `fune results` command yet; `results/` is already skipped when the design is read) |
| Summaries for reviews (PDF, etc.) | attachments to a GitHub Release | not put in the repository | `git tag pdr-2026-12` and the output of `fune report` | planned |

The layout planned for a pinned result is as follows.

```
results/thermal-hot/
├── manifest.toml        analysis ID, case, input fingerprint, source commit, tool version, who pinned and when
├── result.json          scalar values and declarations of series (fune-tool/1)
└── series/temperature.csv
```

```toml
# results/thermal-hot/manifest.toml
analysis    = "thermal.case"
version     = 1
case        = "hot"
fingerprint = "sha256:9f3c2a1e"
source_rev  = "a1b2c3d"
tool        = "git:example-org/thermal-tool@1e9af19"
pinned_by   = "system-lead"
pinned_at   = 2026-11-06T10:30:00+09:00
```

The reasons for not committing all computed results are as follows.

- Even when inputs merge cleanly, the result files conflict (if two branches each add a part, the total mass changes in both).
- Stale results that disagree with the inputs remain.
- Diffs are filled with numerical changes, making review difficult.

The plan is that CI recomputes on both revisions of a PR and comments the changes, so differences can be seen without committing results.
Only the results of time-consuming thermal analyses and of external tools that CI cannot run would be pinned in `results/`. A pinned result has the input fingerprint,
so if the inputs change, `fune check` would warn "this result is stale". Large series files would be placed in Git LFS.

## 10. File formats

### 10.1 Comparison of formats


| Format | git diff and merge | Hand editing | Format-preserving writes from the GUI (Rust) | Nesting and trees | Schema and editor support | Verdict |
|---|---|---|---|---|---|---|
| **TOML** | ◎ one value per line | ○ | ◎ toml_edit 0.25 (used by cargo) | △ deep nesting is hard to read | ○ JSON Schema (Tombi / Taplo, `#:schema`) | **Adopted.** Expressing the tree with directories avoids the weakness |
| KDL v2 | ◎ | ○ | ◎ kdl 6.7 (format-preserving) | ◎ the node tree becomes the product tree as is | △ JSON Schema is unavailable and editor support is thin. Readers on the Python side are not mature | Runner-up. Reconsider if we want to write the tree by nesting |
| YAML | ○ | ○ (traps in indentation and type inference) | ✗ serde_yaml is deprecated, and there is no format-preserving way to write | ◎ | ○ | Not adopted |
| JSON | △ commas and brackets make diffs noisy | ✗ no comments | ○ | ◎ | ◎ | For machine exchange and export only |
| Custom DSL (SysML v2 style) | ◎ | ◎ | ✗ parser, formatter, LSP and format-preserving writing would all be built in-house | ◎ | ✗ built in-house | Not adopted. Only as a future export target |
| CSV | ○ line-based | ○ opens in Excel | ○ | ✗ | △ | For tabular data only |
| SQLite / Dolt | ✗ / △ | ✗ | — | — | — | Not adopted (reasons in [architecture.md](architecture.md) §2.2) |

### 10.2 TOML profile

Writing rules enforced by `fune fmt` and `fune check`.

1. One entity per file. The ID is the file name's stem and is unique overall (case-insensitive, Windows reserved names not allowed, must not start with `_`). A part or group ID must also not be `LV` (any case): the load analyses use `LV` for the launch vehicle, so `fune check` reports a part with that ID as an error and the ID must be renamed (`fune part rename LV <NEW>`); creating, renaming or moving to that ID is refused.
   Attribute IDs must not use the field names of parts and catalog items (`label`, `count`, `maturity` and so on; `fune_model::field_names::{PartFieldName, CatalogFieldName}`)
   (because the path notation `RW_X.label` could not tell an attribute from a field. `def.reserved` in `fune check`, and `fune attr add` also refuses them).
2. Nesting is at most two levels. Trees are expressed by directories, and relationships between entities by ID references.
   The only exception is the dotted keys of the value rows with a source (3) (`from.*` under `[attr.<name>]`, and `<state>.*` in a per-state value's cells).
3. Inline tables are only for `{ value, unit }`, short vectors (`{ x, y, z, unit }`), ranges (`{ min, max, unit }`), curves (`{ at, at_unit, values, unit }`, §5.6), and references that fit on one line.
   Values with states or uncertainty go one cell per line under `[attr.<name>]`.
   **A value with a source (`from`) is written one element per line.** A value with no source stays a one-line inline table.
   The switch is decided only by whether a source exists, not by line length (to avoid the form changing and the diff getting noisy just because a short `note` was added).
   - Attributes (rows of `[attr]`) and values at the top level of a file (such as a harness's `length`) are written under a heading table for the value (`[attr.<name>]`, `[length]`) with
     `value` and `unit` (`min` and `max` for ranges, `x`, `y` and `z` for vectors) one per line, and the source in the dotted keys `from.source`, `from.at` and `from.note`.
   - When a source is attached to a per-state value's cell, it is written under `[attr.<name>]` with dotted keys named after the cell (`on.value`, `on.unit`, `on.from.source`)
     (`[attr.power.on]` would be three levels, so it is not used). Cells with no source stay as the current one-liners and sit in the same table.
   - A heading table is placed after the value rows of its parent table (a TOML rule). If no value rows remain in the parent table, the parent's heading (`[attr]`) is not written.
   - The `=` signs are aligned per table, including the dotted-key rows.
   - A heading table with value rows comes before its sub-tables: the value rows of `[attr]` (the attributes without a source) are written first, then the `[attr.<name>]` tables.
     A file with `[attr]` after `[attr.<name>]` is valid TOML but not canonical; `fune fmt` moves it and `fmt --check` reports it.
   - Order of attributes: a file written from scratch lists attributes in ID order. An attribute added to an existing file goes right after its predecessor in ID order
     (the first one if there is none); the attributes already in the file are never reordered, so a hand-ordered file stays as it is. Rows without a source and `[attr.<name>]` tables are ordered separately.
   - Reading gives the same value from either form (the old one-line inline table, or heading tables and dotted keys). `fune fmt` rewrites to the current form.

   ```toml
   [attr]
   specific_heat = { value = 1100.0, unit = "J/(kg*K)" }

   [attr.mass]
   value       = 115.0
   unit        = "g"
   from.source = "ds_example"
   from.at     = "p.3 Technical Specifications"
   from.note   = "Mass [g]: 115."

   [attr.power]
   off            = { value = 0.0, unit = "W" }
   on.value       = 1.0
   on.unit        = "W"
   on.from.source = "sys_judgement"
   ```

   A state may have any name the kind declares, including `x`, `w`, `m`, `at`, `table`, `min`, `max`, `value` and `from`: for an attribute of the `scalar` type, a table that is not a plain `{ value, unit, … }` scalar is read as a per-state value, so these names are not mistaken for the keys of a vector, quaternion, range or curve. (A state named `value` with a bare number is written as `{ value = …, unit = "" }` so that it cannot be taken for a scalar.)
4. Numerical values of physical quantities are always written as floats (`0.0`, not `0`). Integers are only for IDs, counts (`count`, `active`) and numbers of times.
   The keys kept as integers are the list `fune_store::profile::INTEGER_KEYS` (`view/` has its own list), which `fune fmt` and `fune check` (`toml.integer`) share with the writer. An integer typed for any other key (`fune set conditions.orbit.eccentricity 0`) is written as a float (`0.0`) by the writer, so a file the tool wrote is always one it accepts: `fune fmt --check` passes immediately after every edit, and a header with only sub-tables (`[attr]` above `[attr.mass]`) is never left behind.
5. Output stays within TOML 1.0 (§10.3).
6. Curves, characteristic tables and time series go in CSV, and the units of the columns are declared in the paired TOML.
7. Computed results are not written (§9).
8. Put `#:schema` at the top so that completion and validation work in VS Code (Even Better TOML / Tombi).
9. A renamed key is also read from its old name with the same value, and a `toml.renamed_key` warning urges migration. `fune fmt` (and `fune set` on that file) rewrites it to
   the new name (the line position, value and comments are kept; `=` is realigned). Typing the old name into `fune set` also writes the new name. The mapping is in one place, `fune_store::profile::renamed`. At present the only entry is
   `[case.*] earth_ir` → `planet_ir` in `analysis/thermal.toml` (§5.2).
10. **List settings.** A setting whose value is a list of strings is written with `fune set` / `fune setting set` / `POST /ops/from_text` as comma-separated words
   (`fune set analysis.thermal.nodes.BUS "OBC, PCDU, BAT"`) or as a TOML array of strings (`fune set analysis.thermal.nodes.BUS '["OBC", "PCDU", "BAT"]'`; the array may be empty).
   Which keys are lists is decided by the key alone, from the one table `fune_model::design::setting_lists::LIST_SETTINGS` (at present `analysis.thermal.nodes.<NODE>` and `analysis.comm.stations`), never guessed from the text;
   an unset key is typed the same way, and `fune unset` removes the key. The words are checked like the same references written in the file (`ref.*`), and `fune part rename` / `fune ground rename` rewrite them.
   `to_cli` prints the comma-separated form.

### 10.3 TOML versions

TOML 1.1.0 was finalized in December 2025, but **output is kept within TOML 1.0**. This is not a decision never to use 1.1; we wait until readers catch up.

**Reason 1: readers have not caught up yet.** Design data is also read by things other than the app (external verification tools, Python scripts and notebooks, editors).
If even one reader supports only 1.0, writing 1.1 syntax makes the data unreadable for that reader.

| Reader | TOML 1.1 | How confirmed (2026-11-06) |
|---|---|---|
| Rust (`toml` 1.2.0, `toml_edit` 0.25.18) | supported | the crate's version notation `+spec-1.1.0` |
| Python 3.15 `tomllib` | supported (added in 3.15) | Python documentation |
| Python 3.14 and earlier `tomllib` | **not supported** | confirmed on Python 3.14.4 that a multi-line inline table is an error |
| `tomli` | supported from 2.4.0 | CHANGELOG |
| `tomlkit` | readable from 0.15.0. 0.15.2 keeps its output within 1.0 so that 1.0 parsers can read it | CHANGELOG |
| Taplo (used by VS Code's Even Better TOML) | probably not supported (the latest 0.10.0 was published in 2025-05, before 1.1 was finalized) | the version on crates.io |

Tools that read in Python often run on `tomllib` of 3.14 or earlier, and 3.14's `tomllib` can read only 1.0.

**Reason 2: with the current way of writing, 1.1 brings little.**

| New feature in 1.1 | Effect on this file format |
|---|---|
| Inline tables can be split across lines (trailing commas also allowed) | In 1.0 too, sub-tables let us write one item per line, so the readability of diffs does not change. If the same content can be written two ways, the formatter's canonical form wobbles |
| `\e` and `\xHH` escapes | Not used in design data |
| Seconds can be omitted from times | Not being able to omit them is no problem |

**Operation:**

- When writing: the app and `fune fmt` output only within 1.0.
- When reading: the app can also read 1.1, but if someone writes 1.1 syntax by hand, readers on Python 3.14 can no longer read it. `fune check` warns, and `fune fmt` rewrites it to the 1.0 form.
- When to switch: when the runtime environments of Python-based tools (including CI images) are all 3.15 or later and editors support 1.1.
  We keep it so that output can be switched by changing `[project] toml = "1.0"` in `fune.toml` to `"1.1"`.

### 10.4 Display data for the system diagram

`view/electrical.toml` does not affect analyses. `[nodes]` is a table from part and group IDs to integer coordinates relative to the parent
(`x`, `y`, and optional `w`, `h`). `[edge]` is the route of hand-drawn lines, a table from keys that point to a line to `ViewEdge`.
`points` is an array of integer `[x, y]` absolute screen coordinates (two or more points), and adjacent points are aligned horizontally or vertically.
`source_side` and `target_side` (optional; `left` / `right` / `top` / `bottom`) say on which side of the card the terminal comes out, and
`source_offset` and `target_offset` (optional; integer [px]) give the position along that side (the distance from the left or top corner; if omitted, the position
determined by the order of terminals). All of them change only the display, and the inputs of parts, nets and analyses do not change. Coordinates and positions are written as integers
(`fune fmt` does not turn them into decimals either). In the GUI, selecting a line and dragging the circle at either end lets you reattach that end to any position on the card's edge.
When a card at the end of a hand-drawn route is moved afterwards, drawing adds a short leg out of that end, beyond the side, to reconnect to the continuation of the route
(the saved route is not changed).

```toml
[nodes]
power = { x = 20, y = 20 }

[edge]
"P12V:PCDU.OUT3>RW_X.PWR" = { points = [[100, 80], [400, 80], [400, 200]], target_side = "top", target_offset = 40 }
```

The key that points to a line is `net:start terminal>end terminal`. A terminal is `part.port`, a junction (a branch of a net that has no center) is
`(net)`, and a line that bundles the same two cards joins the nets with `+` (`P5V+P12V:…`). The direction is the direction of the line in the diagram
(for power, from the source; for data, from the master; a power bus with no source written goes toward distribution).
The key is determined only by the nets and terminals and contains neither the order of the automatic layout nor coordinates, so it points to the same line even after reordering.
For terminals of a card that groups items of the same kind, the name of the part with the smallest ID among the grouped parts is used.

A diagram follows the parts and nets it names (the reference index; the key format has one home, `fune_model::design::ViewEdgeKey`).
**Renaming** a part or a net rewrites every key in the view files that contains the old ID: the `[nodes]` key and the keys in `[edge]` (the `part.port` ends of a part,
the nets and the `(net)` junction ends of a net; the nets of a bundled line are put back in ID order), so a renamed card keeps its position and its hand-drawn routes.
**Deleting** a part or a net removes its `[nodes]` entry and every `[edge]` line that passes through it (a bundled line that includes a deleted net goes too),
without refusing, because the layout is derived presentation: `fune check` shows no `view.unknown_node` afterwards. The pruned keys are listed in the plan's `removed`
(`POST /ops` with `dry_run`, `fune … --dry-run`), and undo restores the view file byte for byte. An emptied `[nodes]` or `[edge]` table is dropped and the file itself stays.
A key that does not have the form above is not read and is left as it is.

Saved positions and routes take priority over the automatic layout. `SetViewEdge` / `UnsetViewEdge` write and delete a single route, and
`ResetView` deletes both `[nodes]` and `[edge]` for that diagram. The CLI commands are
`fune view edge-set electrical <key> --points "x,y x,y …" [--source-side …] [--target-side …] [--source-offset …] [--target-offset …]`,
`fune view edge-reset electrical <key>`, and `fune view reset electrical`.

The conditions for the automatic layout are as follows (`web/src/features/diagram/layout/`; part IDs, names and roles are not looked at).

- A frame's heading is only the name in the display language (for subsystems, the Japanese and English names from the API's built-in vocabulary; for assemblies and nested ones, the design's display name; if absent, the ID).
- No columns or layers are fixed (and no rule such as placing the Power frame at the left edge). The outermost frames (subsystems) are placed in the cells of a
  vertical and horizontal grid, and cards in a grid inside the frame. The gaps inside a frame are 56 px horizontally and 48 px vertically, wide enough for lines to pass. Arrangements that line the cards in a frame
  in a single column (rows > columns + 1) or a single row (columns > 2 × rows + 1) are not used (the whole diagram would look like columns).
- Positions are decided with the lines of all layers (power, signal, GND), regardless of the layer being displayed. Switching layers does not change the positions of frames, cards and terminals;
  only the lines of the displayed layer are redrawn.
- The placement is decided by search. Starting from the frame most strongly connected by lines, each is placed in the cell with the smallest estimate, and then swapping cells,
  swapping cards within a frame and changing the number of columns in a frame are repeated until the estimate stops decreasing. The estimate is
  "(sum over lines of the distance between the centers of the cards at both ends (vertical + horizontal) + 300 px × expected crossings + 200 px × expected passes across other cards) × (1 + deviation of the whole's aspect ratio + 0.8 × mean deviation of the frames'
  aspect ratios)". "The whole" in the formula is the shape after placing frames with no lines below or to the right. The expected crossings are the sum of the number of pairs that cross another net's line
  when the card centers are joined by straight lines, and the number of tangles around a card among the counterparts of different nets leaving one card (the number of runs of the same
  net − the number of nets). The expected passes across other cards is the number of lines that pass over a card other than the two ends in both of the two vertical-and-horizontal routes joining the centers of the end cards (go out horizontally and then
  vertically, or vertically and then horizontally) (this dislikes arrangements in which the line of a card behind in a horizontal row has to go around the card in front). One candidate is made for each grid shape (1 to 4 rows) (`estimate.ts`).
- Compaction: frames placed in cells are pulled toward their line counterparts, horizontally and then vertically (the median of positions aligned with the counterparts). Frames in the same band keep their
  order and leave a gap of at least 64 px. Extra gaps left by the cell sizes and line lengths shrink, and frames do not come too close to each other.
- The side (top, bottom, left, right) of a terminal is chosen by where the counterpart (average) of its lines lies farthest outside the card. Terminals on the same side are lined up in the order of their counterparts' positions
  (when the counterparts stand in one line as seen from the card, that is, their positions along the side differ by less than half a card, the lines to the far ones go around the near ones, so the far ones are put on the outer side of the row; the reverse is also tried, and the cheaper diagram is used. Terminals joined to the same card follow the order of that card's terminals)
  (24 px on left and right sides; on top and bottom sides, a spacing at which the terminal names do not overlap), and the card is enlarged to fit the number of terminals that have a line. Ports without a line are not lined up and do not affect the card's size: the card shows "+N" at its corner, and pressing it lists their names, from which a connection can be started. While a connection is being dragged from another card, dots appear for them on the free part of the card's edge (and for the ports merged into another port's line). The length of the card's name does not enlarge it: a long name wraps inside the card (the heading of an assembly, and a card whose saved height is too low for it, does not wrap), and the part that does not fit is cut off with "…", so that saved positions and routes stay valid.
  For a terminal from which many lines come out (a bus), lines whose counterpart is on the opposite side of the card (behind it) get a branch point on the counterpart's side
  and come out from there (it is the same terminal, so the end name is the same. This avoids lines that go around the card to return to a terminal behind it). Branch points are lined up
  on the side like terminals, and for lines whose ends were reattached by hand, the manually chosen position takes priority.
- Lines are drawn with orthogonal route search (A*) on an 8 px grid. They do not pass through cards or the text of frame headings, and a line passing beside a card stays at least
  16 px from its edge (only the terminal's exit is passed by that terminal's line). The costs are 1 per grid cell, 10 per bend, 30 for crossing another net's line, 400 where it runs overlapping another net's line in parallel (in practice never taken),
  1.5 where it runs right beside another net's line in parallel, 40 where it bends on another net's line, 0.4 inside a frame containing neither end, and
  3 where it runs along a frame's edge (and one grid cell inside and outside it). On a line of the same net it is 0.9, so branches share a trunk. After drawing all lines,
  they are removed and redrawn one at a time. The route's ends are the terminal points (the outward edge of the terminal, where React Flow connects lines).
- A net of three or more terminals without a center gets a branch point: a dot in the color of the line. It is first placed at the median of the terminals; once the lines are drawn, it moves along them to the place where
  they actually branch (lines leave in three or more directions), without changing the drawn lines (`branch.ts`).
- Lines (of all layers) are drawn for the 6 candidates with the smallest estimates, and the one with the smallest "20 × number of lines with no route found + 1 × number of line crossings + 4 ×
  number of overlaps + 2 × number of pairs of terminal names that overlap + 1 × number of lines passing through a frame of neither end + 8 × aspect-ratio deviation (difference of the log of the ratio) + 0.4 × number of bends + total line length / the diagram's diagonal" is used
  (lines of the same terminal or the same net are not counted as crossings or overlaps). The result is the same every time. Fewer crossings are better, but they are weighed less than overlaps and unreadable names (crossings are drawn with hops, so they remain readable).
- Reselecting terminals: with all lines of the chosen candidate drawn, the next proposal is made for each terminal, and those that lower the cost of redrawing only that terminal's lines (other
  lines unchanged) are kept (`refine.ts`).
  - Side: from the other three sides, the terminal comes out at the position closest to its line counterpart that does not overlap other terminals of the same card (if none is free,
    just outside the lined-up terminals; the card grows as terminals increase, so this is anticipated)
  - Position: a line that leaves the terminal, shifts sideways and heads outward again (a step) is straightened by shifting the terminal along the side by the step
  - Swap: neighbouring terminals on a side trade places, where a line of either crosses another line
  Proposals are tried one at a time, up to 6, in order of largest gain, and only those that lower the total cost are adopted. If any were adopted, proposals are generated again, repeating up to 4 times
  (because moving one terminal can open space for another to move. Example: moving the OBC's SPW1 down lets LVDS1 move left).
  The side of a terminal is decided by the direction of the counterpart's center, but actual lines go around cards in between and around the trunk of the same net, so reselecting can make lines shorter
  with fewer bends.
- The layout runs in a Web Worker so that the page stays responsive, and its result (frame and card positions and terminals, before the lines of the shown layers are drawn) is kept in memory and in the browser (IndexedDB) under a key made from the layout input and `LAYOUT_VERSION`. The same input always gives the same diagram, so a kept result is used as is. Positions and routes saved in `view/electrical.toml` are applied on top and never enter the key.
- Frames with no lines (such as the structure) are made a 3-column grid and placed below or to the right of the diagram, whichever brings the whole closer to 16:10.
- A line's label (protocol name) is attached only once to lines of the same protocol coming from the same terminal, and is placed beside the line where it does not overlap cards, frame headings,
  terminal names (also the name of a single line), other labels or lines. The label is left out if there is no such place.
- Terminal names are placed beside the line outside the card (to the right of the line for top and bottom sides, above the line for left and right sides). Terminals on the top and bottom sides are lined up at a spacing at which the longest name
  does not reach the adjacent line (and are not brought closer than this spacing when the position along the side is reselected). Where a name is longer than the gap to the next card, the gap is widened to fit it; names that face each other in the same frame share the gap.
- Crossings are drawn with hops (semicircles), placed where a horizontal line passes over another net's vertical line. They are also put on hand-drawn lines and on lines reconnected after moving a card
  (the route each line draws is shared through `line-store.ts`).
- Positions saved by manual moves take priority over the automatic layout (if a saved frame's size is smaller than its contents arranged automatically, it is widened to fit the contents).
  The "Reset positions to automatic" button erases the saved frame and card positions and returns them to the automatically arranged positions (the routes of hand-drawn lines are
  kept, and their ends follow the cards). "Reset positions and lines to automatic" erases both positions and line routes (`ResetView`).
- Zoom is 10% to 1000%. The box at the lower left shows the current scale (clicking it gives 100%), fit to view, focus on the selected card or line, and an overview map
  (minimap); by key, + / − zoom in and out, 0 fits the whole, 1 gives 100%, and F focuses on the selection (`DiagramZoom.tsx`).
  With the mouse, the wheel scrolls vertically, Shift + wheel scrolls horizontally, and Ctrl / ⌘ + wheel zooms in and out around the cursor position by 1.2 times per notch
  (a trackpad pinch zooms in and out directly).
- Layout edits (positions, line routes, reattaching ends, and the two buttons above) can be undone with ⌘Z / Ctrl+Z and redone with ⇧⌘Z / Ctrl+Y
  (also with the toolbar buttons). The Op that restores from the layout before the edit (`SetViewLayout` / `SetViewEdge` / `UnsetViewEdge`) is built and
  remembered, and undoing sends it as an ordinary edit. Only the most recent 100 operations made in that tab are remembered.
- A copy of the demo's display model (`web/src/test/diagram-model.ts`) is used to test that cards do not overlap, that frames do not come too close to each other,
  that they are not lined up in columns, that routes are orthogonal with both ends at terminal points, that they do not overlap other nets' lines, that a line does not go around directly behind its own card,
  that positions are the same when layers are switched, and that results are the same every time.

## 11. Directory layout (schema v2)

```
my-sat-design/
├── fune.toml                    # project settings, shared catalogs, TOML version
├── catalog.lock                 # pinned commits of shared catalogs (§12.2. Tracked in git)
├── budget/
│   ├── allocation.toml          # allocations (system lead)
│   └── policy.toml              # growth margin, default width of uncertainty, harness allowance
├── defs/
│   ├── attribute/<id>.toml
│   └── kind/<id>.toml
├── catalog/<id>.toml            # catalog specific to this project (subdirectories allowed: catalog/<dir>/<id>.toml, §11.1)
├── parts/                       # product tree = directories
│   ├── aocs/
│   │   ├── RW_X.toml
│   │   ├── RW_Y.toml
│   │   ├── RW_Z.toml
│   │   └── STT.toml
│   ├── power/
│   │   ├── BAT.toml
│   │   ├── PCDU.toml
│   │   ├── SAP_PX.toml          # physical assembly
│   │   └── SAP_PX/
│   │       ├── CELLS.toml
│   │       └── HINGE.toml
│   └── structure/
│       ├── BUS_FRAME.toml
│       └── PANEL_MZ.toml        # structure part with mount points
├── modes/<ID>.toml
├── nets/<ID>.toml
├── harness/<ID>.toml
├── conditions/                  # conditions
│   ├── orbit.toml               # orbit and analysis settings for the orbit topic
│   ├── launch.toml              # launch conditions
│   └── ground/<ID>.toml         # ground stations
├── analysis/<subsystem>.toml    # analysis settings per subsystem (no files for topics)
├── analysis/common.toml         # common analysis settings
├── mission/                     # reserved directory for #9 (mission and success criteria; not read for now)
├── phases/<ID>.toml             # mission phases (§7.10)
├── configurations/<ID>.toml     # named overlays of part poses (§7.11)
├── cases/<ID>.toml
├── maneuvers/<ID>.toml          # maneuvers (§7.7)
├── sources/<ID>.toml            # subdirectories allowed: sources/<dir>/<ID>.toml (§11.1)
├── requirements/<ID>.toml       # requirements (§7.9)
├── tables/<ID>.csv  tables/<ID>.toml   # tables of states (§7.13)
├── tools/<ID>/tool.toml                # your own analyses (§7.14)
├── view/
├── shapes/<name>.glb            # shape files of parts, for the 3D view only (`shape_file`)
├── results/<name>/               # planned: pinned analysis results (§9; not read)
├── exports/                     # output files such as the report tables (§9; not read)
├── .github/CODEOWNERS
└── .fune/                       # gitignored: shared catalogs in .fune/catalogs/ (§12.3), the edit history (history.jsonl), the results of your own analyses in .fune/runs/ (§7.14), the write lock
```

### 11.1 Subdirectories of the catalog and of sources

Items of this project's catalog (`[[catalog]] path = …`) can be placed in subdirectories (for example `catalog/vendor_a/rw_10mNms.toml`) to keep a large catalog tidy.
Sources (`sources/`) follow exactly the same rules (below, "item" also reads "source", and the catalog directory is `sources/`).
The directories are read recursively, and the rules are:

- **A directory is only a location.** The item ID stays the file name: `catalog/vendor_a/rw_10mNms.toml` is `local/rw_10mNms`, and a part still writes `catalog = "local/rw_10mNms"`.
  Moving a file between directories changes no reference and no resolved value.
- The same ID in two files of one catalog is an error `id.duplicate` that points at the second file (files are read in path order).
- Directory names follow the ID rules (`validate_entity_id`: a letter first, then letters, digits, `_` and `-`; otherwise `id.invalid`). Unlike `parts/`, a directory has no meaning of its own (no group, no assembly).
- Editing an existing item (`fune catalog set`, `unset`, `rm`) writes to the file where it is, and `fune catalog rename` renames the file within its directory.
  A directory that becomes empty is removed on write (git does not keep empty directories), as for `parts/`.
- `fune catalog add <item> --kind <kind> [--subdir <DIR>]` creates the file under `<DIR>` (relative to the catalog directory; nested as `a/b`; omitted means the catalog root, the same output as before).
  The option is `--subdir` because `--dir` is already the global project location (`-C`). In the Op it is `create_catalog_item.dir`.
- `fune catalog mv <item> <DIR>` (Op `move_catalog_item`, `POST /ops`) moves an item to another directory of the same catalog; `.` is the catalog root.
  It is refused if the item is already there, the name is invalid, or the item is in a shared catalog.
- `fune source set <ID> … [--subdir <DIR>]` creates a new source under `<DIR>` (relative to `sources/`; omitted means `sources/` itself, the same output as before; Op `set_source.dir`).
  An existing source is written where it is: `--subdir` naming a different directory than the source's current one is refused with a message that points to `fune source mv` (the same directory is accepted).
  `fune source rm` removes the file where the source is. `fune source mv <ID> <DIR>` (Op `move_source`, `POST /ops`) moves it; `.` is `sources/` itself.
  It is refused if the source is already there, the name is invalid, or the source is in a shared catalog (read-only). The ID and every reference (`from.source`, `source`, `datasheet`) stay the same.
- The API exposes the directory as structure: `CatalogItemView.dir` is the list of directory names below the catalog directory (empty at the root).
  For an item of a shared catalog it is the list below the repository's `catalog/` (§12.1). `SourceView.dir` is the same for sources (below `sources/`).
- Diagnostics (`fune check`, `fune fmt --check`) point at the real file path.

An example of `CODEOWNERS` (the owner names are placeholders):

```
/budget/        @system-lead
/modes/         @system-lead @power-lead
/parts/aocs/    @aocs-lead
/parts/power/     @power-lead
```

### Samples

`fune.toml`

```toml
[project]
name   = "my-sat"
schema = 2
toml   = "1.0"              # TOML version to write

[modes]
order = ["NOMINAL", "MISSION", "DOWNLINK", "SAFE"]  # ID order if omitted

[[catalog]]
name = "lab"
git  = "https://example.com/catalog.git"   # a fictional example (§12)
rev  = "v2026.11"

[[catalog]]
name = "local"
path = "catalog"
```

`[project]` holds `name` (required), `label` (the display name, optional), `schema` and `toml`. `name` and `label` are written with `fune project set name|label <value>` and `fune project unset label`
(Op `set_project_field`; the GUI sends `{ "command": "project_set", "field": …, "value": … }` to `POST /ops/from_command`). A value must be one line of text, and `name` cannot be empty or removed.
`schema` and `toml` are not set by commands. Comments and the order of keys stay as they are (`label` is put back in its place after `name` when it was removed).
The `[[catalog]]` entries are edited with `fune catalog source add|add-local|rm` (§12.3). A `path` must stay inside the project: an absolute path or one with `..` is the error `catalog.path_outside`.

`parts/aocs/RW_X.toml`

```toml
#:schema ../../.fune/schema/part.json
catalog    = "lab/rw_18mNms"
candidates = ["lab/rw_18mNms", "lab/rw_30mNms"]

[mount]
on    = "PANEL_MZ"
point = "RW_SLOT_1"

[pose]
position    = { x = 0.0, y = 0.0, z = 12.0, unit = "mm" }
orientation = { w = 1.0, x = 0.0, y = 0.0, z = 0.0 }

[attr.mass]
value       = 0.62
unit        = "kg"
from.source = "em_test_2026_10"
from.note   = "EM measurement"

[ports.PWR]
net = "P12V_AOCS"

[ports.DATA]
net = "CAN_BUS"
```

`parts/structure/PANEL_MZ.toml`

```toml
kind     = "panel"
maturity = "new"

[attr.mass]
value       = 0.35
unit        = "kg"
from.source = "cad_2026_09"

[mount]
on    = "BUS_FRAME"
point = "FACE_MZ"

[mount_points.RW_SLOT_1]
position    = { x = 30.0, y = 0.0, z = 5.0, unit = "mm" }
orientation = { w = 1.0, x = 0.0, y = 0.0, z = 0.0 }
```

`parts/power/SAP_PX.toml` (a physical assembly)

```toml
kind     = "solar_wing"
maturity = "new"

[attr.mass]
value       = 0.18
unit        = "kg"
from.source = "cad_2026_09"
from.note   = "Substrate and structure only"

[mount]
on    = "PANEL_PX"
point = "HINGE"

[pose]
position    = { x = 0.0, y = 0.0, z = 0.0, unit = "mm" }
orientation = { w = 1.0, x = 0.0, y = 0.0, z = 0.0 }

[mount_points.CELL_AREA]
position    = { x = 0.0, y = 120.0, z = 2.0, unit = "mm" }
orientation = { w = 1.0, x = 0.0, y = 0.0, z = 0.0 }
```

`parts/power/SAP_PX/CELLS.toml` (a child part of the assembly)

```toml
catalog = "lab/triple_junction_cell"
count   = 24

[mount]
on    = "SAP_PX"
point = "CELL_AREA"
```

## 12. Shared catalogs

Catalogs are assets reused across satellites, so they are placed in a repository shared by the team (for example, `example-org/parts-catalog`),
and each satellite's repository references them read-only with the version pinned (the commit is recorded in `catalog.lock`).
References are written with an origin, such as `lab/rw_18mNms`, to prevent clashes between identical names.
To correct a catalog value, either open a PR to the shared repository or override it in that satellite's Part (the override is kept with its provenance).

### 12.1 The shared catalog repository

The shared catalog repository's `catalog/` (items; subdirectories are read too, `catalog/<dir>/…/<ID>.toml`, and the ID is the file name, §11.1) and `sources/` (sources; subdirectories are read too, `sources/<dir>/…/<ID>.toml`, and the ID is the file name, §11.1) directly under its root are read. Their shape is the same as this project's
`catalog/` and `sources/` (§7.8). Other files (`fune.toml`, README and so on) are not read. The shared catalog repository itself can be made
a fune project (`[[catalog]] name = "local" path = "catalog"`), and `fune check` and `fune fmt --check` can be run there.
The attributes and kinds that items use must be built-in ones (or ones in this project's `defs/`) (the shared catalog's `defs/` is not read).

### 12.2 fune.toml and catalog.lock

```toml
# fune.toml
[[catalog]]
name = "lab"
git  = "https://example.com/catalog.git"   # a URL git can fetch (https, ssh, file://)
rev  = "main"                              # branch, tag or commit. If omitted, the default branch
```

```toml
# catalog.lock (written by fune catalog fetch and fune catalog update. Tracked in git)
[[catalog]]
name   = "lab"
git    = "https://example.com/catalog.git"
rev    = "main"
commit = "0123456789abcdef0123456789abcdef01234567"
```

For each shared catalog (`git = …`) in fune.toml, the lock holds the `git` and `rev` at the time of fetching, and the commit that `rev` resolved to.
Loading looks only at the lock's commit (even if `rev` is a branch, the contents do not change until the lock is advanced).

### 12.3 Adding, removing, fetching, updating, and the cache

| Command (HTTP) | What it does |
|---|---|
| `fune catalog source add <name> --git <URL> [--rev <rev>]` (`POST /ops/from_command` `{ "command": "catalog_source_add", … }` → `POST /ops`. The Op is `create_catalog_source`) | Adds one shared catalog after the `[[catalog]]` entries in fune.toml (written in canonical form). The name follows the ID rules and must not collide with an existing catalog (including `local` with `path`; even a difference only in letter case collides). `git` cannot be empty. **It does not fetch** (follow with `fune catalog fetch`; until then, `catalog.not_locked`). In the GUI it is "Add shared catalog" on the catalog page |
| `fune catalog source add-local <name> --path <dir>` (`{ "command": "catalog_local_add", … }` → `POST /ops`. The Op is `create_local_catalog`) | Adds a catalog of this project (`[[catalog]] name = … path = …`) after the existing entries. The name follows the same rules as for a shared catalog (including no collision with any existing catalog). The directory (inside the project, `a/b`; each name follows the ID rules) must not be the project root, must not start with a directory the project layout uses (`parts`, `sources`, `modes`, `nets`, `harness`, `cases`, `maneuvers`, `requirements`, `conditions`, `analysis`, `view`, `budget`, `defs`, …), and must not contain or be inside another catalog's directory (`fune_store::layout::parse_local_catalog_path`). The directory is not created; adding the first item creates it |
| `fune catalog source rm <name>` (`remove_catalog_source` via `POST /ops`) | Removes a catalog from fune.toml. A shared catalog (`git = …`) is removed unless a part's `catalog` or `candidates`, or a harness's `wire`, refers to an item of it (`<name>/…`; refused, listing the referring parts and harnesses). catalog.lock is not rewritten, and the next `fune catalog fetch` removes the record (until then, a `catalog.lock_unused` warning). The cache under `.fune/` remains. A catalog of this project (`path = …`) is removed only while it holds no items (their files would otherwise stay unread), after the same check of users |
| `fune catalog fetch` (`POST /catalog/fetch`) | If the lock matches fune.toml, fetches the lock's commit (the commit is not moved). For a shared catalog absent from the lock or whose `git` or `rev` differs, it resolves `rev` and writes it to the lock. Lock records absent from fune.toml are removed |
| `fune catalog fetch --locked` (`{ "locked": true }`) | Does not rewrite the lock. Fails if there is no lock or it differs from fune.toml (for CI) |
| `fune catalog update <name>` (`POST /catalog/update`) | Advances that shared catalog's lock to the current commit of `rev`. Returns the items and values that changed (`attr.mass: 150 g → 160 g`) |

Fetching is done with git commands, and authentication is left to the local git configuration (credential storage, SSH keys) (no prompting on a terminal).
What is fetched is placed in the project's `.fune/catalogs/` (`.fune/` is not tracked in git; `fune init` writes it to `.gitignore`).

```
.fune/catalogs/<name>/repo.git/        # copy of the fetch source (bare)
.fune/catalogs/<name>/<commit>/catalog/[<dir>/…]<ID>.toml
.fune/catalogs/<name>/<commit>/sources/[<dir>/…]<ID>.toml
```

The directory for each commit is put in place only after its contents are complete (temporary directory → rename), so one that exists is read as complete.
If the lock's commit is in the cache, it can be read even without a connection to the fetch source. In the CI of a satellite's repository,
run `fune catalog fetch --locked` followed by `fune check` (README's "Shared catalogs").

If a git command times out during a fetch or update, the operation returns an error and releases the project lock. See the [CLI guide](guide/cli.md) for the limit.

### 12.4 Loading and references

- Items come in as `<name>/<ID>` (`lab/rw_18mNms`). Parts' `catalog` and `candidates` refer to them by this ID.
- **A shared catalog's sources are referred to as `<name>/<ID>` (`lab/ds_rw10`).** The project's source IDs do not contain `/`, so they do not collide.
  References inside a shared catalog item (`source`, `datasheet`, and a value's `from.source`) are written with the ID within that repository (`ds_rw10`) as is,
  and the origin is attached when loading (`lab/ds_rw10`). The values of this project's parts can also refer to it with `from.source = "lab/ds_rw10"`.
  The old form with a URL or path written directly in `datasheet` is kept without an origin attached (a `source.datasheet_location` warning).
- Shared items and sources are read-only (`CatalogItemView.editable` and `SourceView.editable` are false; fune-ops also refuses writes).
  Whether something is writable is decided in one place, `CatalogSource::editable_dir` (a `path = …` that stays inside the project, judged by the written path; a path outside it is read-only too). The write itself is checked again against the real path when it is committed (`fune_store::write::commit` refuses a directory that is a link leading outside the project) (whether a catalog is shared is `CatalogSource::shared_git` and `Design::shared_catalog_of`).
- If a shared item uses a source that cannot be made public (`distribution = "restricted"`), it is an error (`source.restricted`; §7.8).
- A diagnostic's location is the file in the cache (`.fune/catalogs/lab/<commit>/catalog/rw_18mNms.toml`).

### 12.5 Checks

| Code | Severity | Case | Next step (written in the message) |
|---|---|---|---|
| `catalog.not_locked` | error | the shared catalog is not in catalog.lock | `fune catalog fetch` |
| `catalog.lock_mismatch` | error | the lock's `git` or `rev` differs from fune.toml | `fune catalog update <name>` |
| `catalog.not_fetched` | error | the lock's commit is not in the cache | `fune catalog fetch` |
| `catalog.lock_unused` | warning | a lock record is not among fune.toml's shared catalogs | `fune catalog fetch` (removes it from the lock) |

The status (`ready`, `not_locked`, `lock_mismatch`, `not_fetched`) is determined only by `Design::shared_catalog_statuses`, and is used by the checks and by
the GUI's catalog page (the lock's commit and status, and the fetch button; `ProjectInfo.catalogs[].shared`).

## 13. Open questions

| # | Question | Default proposal |
|---|---|---|
| M1 | Is the rule of expressing a physical assembly as "a file plus a directory of the same name" acceptable? | Yes. No special file name (`_assembly.toml`) is used |
| M2 | Should shared catalogs be separated from the start? | Initially place them in `catalog/`, and split them out into a shared repository when a second spacecraft appears (loading is in §12) |
| M3 | When to use count versus individual Parts | Those needing individual attitude or wiring are individual Parts. A set of equipment operating in the same state is a count; the number of units split against spares is active and redundancy |
| M4 | The distinction between Range and Uncertain | A "specification range", like an operating temperature range, is a Range; scatter in a value is Uncertain |
| M5 | Handling of parts not written in a mode's table | An "unspecified" warning. A kind does not carry a default state (so as not to create an implicit 0 W) |
| M6 | When to switch to TOML 1.1 | When Python runtime environments are all 3.15 or later and editors support it |

## 14. Differences from the implementation

The implementation (fune-model / fune-store / fune-ops) follows this document, but differs in the following points. The exact shape of the API is in each crate's types and `///` documentation.

| This document | Implementation | Reason |
|---|---|---|
| `Authored<Quantity>` and `Quantity { number, unit }` | `Quantity { value, unit, from }` | To match the shape of files and the API |
| The `Value` enum | A tagged enum of the form `{ type, data }` | To suit TS type generation |
| Entities held in `Arc`, with locations in the values | Held in plain maps, with row locations kept in a separate `SourceMap` | For simplicity |
| Kinds have no inheritance | Built-in kinds inherit from the base kind `component` | To write common attributes (mass, outer shape, temperature range) only once |
| Editing is impossible while there are error diagnostics | Only Ops that add **new** errors through the edit are rejected | So that edits fixing things remain possible even when existing errors are present |
| The mount chain is composed in model | model passes the chain on uncomposed, and projection composes it with sat-astro's Quat | So that fune-model does not depend on sat-astro |
| The ID comes from the file name (not written in the file) | Same. In addition, a JSON Op accepts the payload's `id`, and if the file has an `id` that differs from the file name, `id.mismatch` | So that new items can be created from the GUI and `fune apply` |
| `Part.def: PartDef` (`Catalog` or `Kind`) | `Part` has the optional fields `catalog` and `kind` | To match the keys of the part file (`kind` can also override the catalog item's kind) |
| `Resolved` holds `tree`, `mounts` and `diagnostics` | `Resolved` holds the parts (each with its product-tree `parent` and its `mount`) and the designs resolved per configuration; diagnostics come from `fune_model::check` | The trees are read off the parts, and checking is a separate step from resolving |
| Attribute default values | Built-in attributes can have a `default` (for example, specific heat 900 J/(kg·K)). A value resolved from a default has origin `kind_default` and evidence `placeholder` | To show on screen that it is a provisional value |

Not yet loaded: `mission/` for #9 (the directory is recognized). The `#:schema` heading line is not yet written out.
