# Orbit analyses

These analyses describe where the spacecraft is relative to the Sun and the Earth, how long it spends in eclipse over the mission, and how long an orbit survives atmospheric drag.
They also define the orbit, time and shadow conventions that the power, thermal, AOCS, communication and radiation pages rely on (see [Common ground](#common-ground)).

| ID | Purpose | Main inputs | Main outputs |
|---|---|---|---|
| `orbit.geometry` | Find mission geometry extremes | Phase trajectories and durations | Sun and Earth ranges, angles, light time |
| `orbit.eclipse_season` | Find the longest eclipse and beta range | Element orbit, mission duration | Umbra and penumbra times, beta extremes |
| `orbit.decay` | Estimate decay and station keeping | Earth orbit, drag area and mass | Lifetime, altitude history, annual delta-v |

## Common ground

### Time and epochs

`Epoch` stores seconds since J2000.0 (2000-01-01T12:00:00) as a floating-point number. Text is read as ISO 8601 (`YYYY-MM-DD`, optionally `Thh:mm:ss[.fff]` and `Z`; a date alone means 00:00).
The model does not distinguish UTC, Terrestrial Time (TT) and Barycentric Dynamical Time (TDB) and ignores leap seconds. Greenwich mean sidereal time (GMST) uses the IAU 1982 polynomial, with UT1 taken as UTC.

### Reference frames

- Earth-centred inertial (ECI) axes are the J2000 mean equator and equinox. Every orbit state uses them, including those about other bodies, where only the origin moves to that body's centre.
- Earth-centred Earth-fixed (ECEF) coordinates rotate about the ECI $z$ axis by GMST, without precession, nutation or polar motion. Geodetic coordinates use WGS84. Body axes follow the attitude ([AOCS page](aocs.md)).

### Orbit definitions

![Elements of an inclined ellipse](../assets/figures/orbit-elements.svg)

*$\Omega$ measures the ascending node from the reference direction, and $\omega$ measures periapsis from that node in the orbit plane.*

| Symbols | Meaning | Units |
|---|---|---|
| $a,p,R$ | Semi-major axis, semi-latus rectum, body reference radius | m |
| $e,J_2$ | Eccentricity, second zonal gravity coefficient | 1 |
| $i,\Omega,\omega,M,E$ | Inclination, right ascension of the ascending node (RAAN), argument of periapsis, mean and eccentric anomaly | rad |
| $\mu,n$ | Gravitational parameter, mean motion | m³/s², rad/s |

The orbit comes from `conditions/orbit.toml`, or from a phase's `[orbit]` table, which replaces the design orbit as a whole. The key `source` selects `elements` (the default), `state`, `libration`, `transfer` or `table`.

- **`elements`.** Mean elements at `epoch` about `central` (Earth by default): `semi_major_axis` or `altitude`, `inclination` or `sun_synchronous = true`; an unwritten `eccentricity`, `raan`, `arg_perigee` or `mean_anomaly` is 0, and an explicit `inclination` or `raan` wins over a derived value.
- **Sun-synchronous.** For Earth, the inclination is the one at which the $J_2$ nodal rate $\dot\Omega$ of (1) equals $n_\odot=2\pi/(365.2422\ \mathrm{d})$, that is $\cos i=-n_\odot/\bigl(\tfrac32\,nJ_2(R/p)^2\bigr)$ (no solution if $|\cos i|>1$). For another body write `inclination`.
- **Local time.** For Earth element orbits, `ltdn` (`"HH:MM"`) sets the RAAN from the apparent solar time of the descending node at the epoch when `raan` is omitted. For element orbits about other bodies, the analysis ignores `ltdn` and uses the written RAAN or the default of 0°.
- **`state`.** `position` and `velocity` (centre-relative, ECI axes) at `epoch`, with a one-off `span`; no elements or altitude.
  When a state orbit needs an interpolation table, the run returns an error if the grid would exceed one million samples. An element conversion requires nonzero angular momentum and an eccentricity below one.
- **`libration`.** A periodic CR3BP orbit (`primary`, `secondary`, `point`, and for a halo `amplitude_z`, `branch`) carried on the ephemeris, not a force-model propagation.
  Halo correction rejects a period more than 25% from the Richardson estimate. Case-epoch changes preserve the original plane used to measure the halo phase.
- **`transfer`.** The cruise arc of the `maneuver` that has a dated `[transfer]` (see [`propulsion.maneuvers`](propulsion.md#propulsionmaneuvers--maneuvers) and the [design model](../model.md)).
- **`table`.** The rows of `tables/<table>` (time, position, velocity) designed elsewhere, one-off, with cubic Hermite interpolation between the rows and no propagation. A time outside the rows is an error. The format and the interpolation error are in the [design model](../model.md) §7.13.

`orbit.eclipse_season` and `orbit.decay` need elements and report a missing input on `source` for every other source. So does `power.sizing`, which sizes the arrays and the battery from the eclipse season. The eclipses along the orbit itself come from `power.orbit_generation`, for every source. `orbit.decay` also covers Earth orbits only: for an orbit around another body it reports the missing input `central` with the reason "Not applicable: the decay model covers orbits around the Earth only" instead of running.

### Propagators

The key `propagator` selects `kepler`, `j2` (the default) or `numerical`.
`kepler` advances the mean anomaly as $M=M_0+nt$. `j2` keeps $a$, $e$ and $i$ fixed and drifts $\Omega$, $\omega$ and $M$ at the secular rates (Vallado, eq. 9-41; no short-period terms):

```math
\begin{aligned}
n&=\sqrt{\mu/a^3},\quad p=a(1-e^2),\quad k=nJ_2(R/p)^2\\
\dot\Omega&=-\tfrac32 k\cos i,\qquad
\dot\omega=\tfrac34 k(5\cos^2i-1)\\
\dot M&=n+\tfrac34 k\sqrt{1-e^2}(3\cos^2i-1)
\end{aligned}\tag{1}
```

The period used for sampling is the Kepler period $2\pi/n$, not that of the drifting mean anomaly (below 0.1 % apart at 550 km).
`numerical` is Cowell's method with the DOP853 integrator, summing point-mass, $J_2$ and third-body accelerations (see the [force model](../../crates/lib/astro/src/force.rs)). The force model can also hold EGM96, solar radiation pressure, drag, tides, relativity and thrust, but the analyses do not expose these. A state orbit uses point mass and $J_2$ of its central body with the Sun and the Moon or Earth as third bodies (about the Sun, point masses of the Sun, the planets and the Earth).

The analyses use only part of the numerical propagator:

- An orbit written as elements is propagated analytically, as `kepler` or `j2` (`j2` if omitted), unless it says `propagator = "numerical"`. Then the **time-series analyses** (power, thermal, ground-station visibility and throughput, AOCS series, trapped-particle environment over a day) sample a numerically integrated trajectory. The written elements are read as $J_2$ **mean elements** and converted to the osculating state at the epoch (first-order short-period terms, `sat_astro::orbit::short_period`), then integrated with the forces of an element orbit: $J_2$ gravity, the Sun and the Moon as third bodies, and atmospheric drag and solar radiation pressure from the spacecraft values of the design ([forces of an element orbit](#forces-of-the-numerical-propagator-of-an-element-orbit)). The analyses never add a force model on their own. The trajectory is integrated once per analysis run into a table (grid step of at most 1/100 of the period, cubic Hermite interpolation between the grid points), so a numerical run costs about the same as an analytic one.
- **What stays analytic.** Everything read from the written elements keeps the mean elements and the analytic model: the beta angle, the period used for sampling, the altitude and the semi-major axis, `orbit.eclipse_season`, `orbit.decay`, `orbit.sun_distance`, `orbit.geometry`, and the maneuver and orbit-history chain of the propulsion analyses. The analyses that run over a long span and read the elements say so in a check (`orbit_propagation`, "This analysis reads the orbit from its elements and propagates the written mean elements analytically…"). A case's `beta` still sets the RAAN of the mean elements before they are converted.
- **Nothing switches silently.** Every analysis that sampled the numerical trajectory carries an `ok` check `orbit_propagation` that names the propagator, the forces used and the forces left out with the reason. An orbit that the mean to osculating conversion rejects (near the equatorial plane, near the critical inclination, or eccentricity of 0.5 or more) falls back to `j2`: `fune check` warns (`setting.not_applied`) with the reason, and the analyses carry the same reason in a `warning` check. No analysis fails because of the request. A phase's own `[orbit]` is handled the same way.
- A $J_2$ mean orbit and the numerical orbit differ by the short-period terms, about $J_2 (R/a)^2 a$ (6.3 km at 550 km), mostly radially (the orbit-averaged radius is a few kilometres larger than the mean semi-major axis). This moves the eclipse entry and exit by seconds, more at high beta where the shadow edge is crossed at a shallow angle.
- A state orbit, a maneuver with `method = "propagated"` and `propulsion.transfer_check` use the numerical propagator with the default forces of an orbit about its central body only (no drag, no solar radiation pressure). In their own input the elements of `Propagator::Numerical` are read as osculating, so the same numbers would give a different orbit (an element orbit with `propagator = "numerical"` reads them as mean elements, above).

#### Forces of the numerical propagator of an element orbit

| Force | Needs | When a value is missing |
|---|---|---|
| Central gravity ($J_2$) and third bodies (Sun and Moon about the Earth) | nothing | always on |
| Atmospheric drag (Earth orbits only) | mass, drag area, $C_d$ | this force is left out |
| Solar radiation pressure | mass, area, reflectivity coefficient $C_r$ | this force is left out |

The propagation report lists the third bodies for the actual central body. For example, a lunar orbit includes the automatic Earth term and excludes the Moon from the third bodies. The $J_2$ mean-to-osculating conversion includes the long-period $\sin(2\omega)$ terms in the angles and the $\cos(2\omega)$ terms in eccentricity and inclination.

The values come from the same places as `orbit.decay`, with no second rule for any of them:

- **Mass** is the total mass of the parts (the `structure.mass_properties` total).
- **Drag area** is `drag_area` of `[decay]` in `conditions/orbit.toml` if written, else the projected area of the part boxes averaged over all directions, with the joints at their angles (the rule of `orbit.decay`, `area_source`).
- **$C_d$** is `drag_coefficient` of `analysis/aocs.toml`, else 2.2 (the default of `orbit.decay`).
- **$C_r$** is `srp_coefficient` of `analysis/aocs.toml`, else 1.3. $C_r$ is 1 for a perfectly absorbing surface and 2 for a perfect specular reflector (Montenbruck and Gill, *Satellite Orbits*, section 3.4); 1.3 is the conventional value for a box-shaped spacecraft.
- **Solar-pressure area** is `srp_area` of `analysis/aocs.toml` if written, else the drag area (the design has no other single area; the note does not say which, so write `srp_area` when the two differ).

Drag is the cannonball model, $\mathbf{a}=-\tfrac12\rho\,C_d\,(A/m)\,|\mathbf{v}_{rel}|\,\mathbf{v}_{rel}$ with the velocity relative to the co-rotating atmosphere and the exponential atmosphere (Vallado, 4th ed., Table 8-4). The density depends on altitude only, not on solar activity; `orbit.decay` has the solar-activity conditions. The table of the model ends at 1000 km and the top layer continues above it, so no altitude limit is added (the density there is negligible). Solar radiation pressure is the cannonball model, $a=P\,C_r\,(A/m)$ with $P=S/c$ scaled to the distance from the Sun and switched off in the conical shadow of the central body. Neither is applied about a body without an atmosphere model (drag) or about the Sun (solar pressure).

**Left out, never silently.** A force whose values are missing is dropped alone and the rest are applied. The `orbit_propagation` check names the forces used and the forces left out with the reason ("atmospheric drag left out: no drag area"), and `fune check` reports the same as an information (`propagation.force_left_out`), not a warning, because the design is valid.

**Limits.**

- The written elements stay the mean elements at the epoch. A case `epoch` moves them with the $J_2$ secular terms only; drag does not act on that step, so the altitude lost to drag between the design epoch and a distant case epoch is not carried. `orbit.decay` remains the analysis for that.
- The long-span analyses (`orbit.eclipse_season`, `orbit.decay`, ...) stay analytic.
- The drag is not an input of the conversion from mean to osculating elements, and the area is constant (no attitude dependence).

**Worked comparison (the 6U demo, 550 km sun-synchronous orbit; `propagator` set to `numerical` on a scratch copy with `fune set conditions.orbit.propagator numerical`).** The demo has mass 5.55 kg, drag area 0.108 m² (area-to-mass ratio 0.0195 m²/kg), $C_d$ 2.2, $C_r$ 1.3, so all three forces apply. Drag decelerates the satellite by $a_d=\tfrac12\rho C_d (A/m) v^2\approx 4\times10^{-7}$ m/s² ($\rho=3.19\times10^{-13}$ kg/m³ at 550 km, $v=7.59$ km/s). A constant tangential deceleration moves the satellite along track by $\tfrac32 a_d t^2$ (the energy loss shortens the period; the direct displacement $\tfrac12 a_d t^2$ is a third of that), about 4 km after one day, or 0.6 s of eclipse timing; the oblateness of the Earth puts the orbit at a higher altitude near the poles, so the orbit average is 0.8 to 0.85 of this. The effect on the analyses is correspondingly small, while the short-period terms of the numerical orbit against the analytic $J_2$ orbit shift the eclipse by seconds:

| KPI | analytic (`j2`) | numerical, gravity and third bodies | numerical, with drag and solar pressure |
|---|---|---|---|
| `power.orbit_generation` sunlit fraction | 78.441 % | 78.593 % | 78.592 % |
| `power.energy_balance` orbit balance | 12.995 W | 13.013 W | 13.012 W |
| `comm.visibility` contact per day | 1202.3 s | 1212.4 s | 1212.4 s |

At 550 km and a span of an orbit to a day, drag and solar pressure change the result less than the short-period terms do. Their along-track effect grows with the square of the span and with the area-to-mass ratio, so for a lower orbit or a span of days read it against `orbit.decay`.

### Positions of the Sun, Moon and planets

`sat_astro::ephem` is the only source of body positions (geometric, in ECI axes). The analytic model is always available (errors against DE440 at worst 0.0006° for the Sun and 0.005° for the Moon); the JPL DE440 ephemeris (data set `de440`, 1849–2150) is used inside its range when installed. `orbit.geometry` reports which one served each leg in `ephemeris`: DE440 only if the table covers every (body, date) pair the leg reads (`sat_astro::ephem::source_for_reads` decides by the pairs a calculation reads). The Sun is read at both ends of the leg, and every other body at both ends of the period of the orbit that reads it (a chain pairs each arc's bodies with that arc's own period, so a body only a later arc uses is not checked before that arc). A libration orbit also reads its two bodies at its phase reference epoch, which stays before the leg when the orbit's epoch is moved to a phase start, and takes the secondary's velocity from a finite difference of positions about 60 s either side of each read (`sat_astro::ephem::CentralBody::state_about_parent_reads`, the same rule as the dated transfers), so those dates count too. The bodies read are the Sun, the central body, and the bodies a numerical propagation reads (the third bodies of its force model, such as the Moon for the default Earth model, and the Moon again for solid tides; both bodies of a libration orbit; every arc of a chain). An analytic Earth orbit reads the Sun only, so a table that covers the Sun alone still gives `de440` for it.

### Eclipse model

![Beta angle and conical shadow](../assets/figures/orbit-shadow.svg)

*Beta is measured from the orbital plane. The inner and outer shadow boundaries delimit the umbra and penumbra.*

`sat_astro::shadow` is the only place that decides eclipse. The central body is a sphere of its equatorial radius (another body also shadows: the Moon for an Earth orbit, the Earth for a Moon orbit and for an Earth–Moon libration point).
The default is the **conical model**. Seen from the spacecraft, the Sun and the occulting body are discs of angular radii $\alpha$ and $\rho$ whose centres are $c$ apart:

```math
\alpha=\arcsin\frac{R_\odot}{d_\odot},\qquad
\rho=\arcsin\frac{R_b}{d_b},\qquad
c=\arccos\frac{\mathbf d_\odot\cdot\mathbf d_b}{d_\odot d_b}\tag{2}
```

$\mathbf d_\odot$, $\mathbf d_b$ point from the spacecraft to the Sun and to the body centre. The illumination fraction $f$ is the unobscured fraction of the solar disc, with $A_\cap$ the area where the discs overlap (Montenbruck and Gill, section 3.4.2):

```math
f=\begin{cases}
1, & c\ge\alpha+\rho\\
0, & c\le\rho-\alpha\\
1-\rho^2/\alpha^2, & c\le\alpha-\rho\\
1-A_\cap/(\pi\alpha^2), & \text{otherwise}
\end{cases}\tag{3}
```

The cases are full sunlight, umbra, annular eclipse and penumbra ($0<f<1$); about the Sun there is no shadow.
The **cylindrical model** is binary: $f=0$ on the night side ($\mathbf r\cdot\hat{\mathbf s}<0$) within $R_b$ of the Sun–body axis, and $f=1$ otherwise. For a circular orbit of radius $a$ it gives the eclipse half-angle $\varphi=\arcsin(R/a)$.

![Eclipse arc in the cylindrical model](../assets/figures/orbit-eclipse-arc.svg)

*View along the orbit normal for $\beta=0$: the orbit is in shadow within the half-angle $\varphi=\arcsin(R/a)$ on each side of the Sun–Earth axis.*

### Beta angle

The signed beta angle is the angle between the Sun direction and the orbit plane:

```math
\beta=\arcsin(\hat{\mathbf h}\cdot\hat{\mathbf s})\tag{4}
```

$\hat{\mathbf s}$ is the unit vector from the central body to the Sun and $\hat{\mathbf h}$ the unit orbit normal; a Sun-centred orbit has no beta.
A case's `beta` override (element orbits only) replaces the RAAN at the epoch so that the requested $\beta$ holds there; an unreachable beta is an input error that states the reachable range. A beta outside $\pm 90^\circ$ is an input error too. An equatorial orbit has no node to place: its beta is fixed by the Sun's declination, so only that value is accepted and the RAAN is left at 0.

### Orbit sampling

Time-series analyses share one grid description, `OrbitSampling` (orbit, span, step, optional beta), with defaults in `analysis::spec::sampling`. The grid $0,\Delta t,2\Delta t,\dots$ always ends exactly at the span.

The timeline adds samples around the shadow contacts of the central body and of the other shadowing body. Orbit-state sampling and ground station searches continue to use the base grid.

| Sampling | Span | Step $\Delta t$ |
|---|---|---|
| Series (the usual case) | Orbit count (default 3) times the period $P$; one-off orbits use the whole span | $\max(30\ \mathrm{s},P/200)$ |
| Orbit average | One period | The same |
| Daily (ground stations) | 86,400 s, or the one-off span if shorter | $\min(600\ \mathrm{s},\max(30\ \mathrm{s},P/200))$ |

$P$ is the Kepler period (the span for a one-off orbit). A case can pick a phase, impose a `beta`, set a start `epoch` (the elements advance to that date) or give a `sun_distance`; `orbit.eclipse_season` and `orbit.decay` ignore these overrides.

### Worst days

`fune case from-eclipse`, `fune case from-geometry` and `fune case from-sun-distance` turn the dates these analyses find (longest eclipse, extreme distances) into cases. 

### Worked example: nodal precession of the demo orbit

The demo orbit (`fixtures/demo-6u`) is circular at 550 km altitude with `sun_synchronous = true` and `ltdn = "10:30"` at 2027-04-01, so $a=6928137$ m and $p=a$.

| Quantity | Equation | Value |
|---|---|---|
| $n$, $P$, $k$ | (1) | $1.09482\times10^{-3}$ rad/s, $5738.99$ s, $1.00456\times10^{-6}$ rad/s |
| $\cos i$, $i$ | sun-synchronous condition | $-0.132134$, $i=97.5930^\circ$ (the program prints $1.703318$ rad, the same) |
| $\dot\Omega$ | (1) | $+1.99106\times10^{-7}$ rad/s, $0.985647^\circ$/day: $360.000^\circ$ over 365.2422 d, so the node keeps up with the mean Sun |

### Source files for the common ground

[Epoch](../../crates/lib/astro/src/time.rs), [secular rates](../../crates/lib/astro/src/orbit/analytic.rs), [beta](../../crates/lib/astro/src/orbit/beta.rs), [shadow](../../crates/lib/astro/src/shadow.rs), [default grids](../../crates/lib/analysis/src/spec/sampling.rs).

## orbit.geometry — Mission geometry

### What it answers

The extreme Earth and Sun distances, the minimum Sun–Earth–probe angle and the maximum one-way light time for each leg of the mission.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Phase trajectory, epoch | Geocentric positions | Earth and Sun distance extremes $d_\mathrm{Earth}$, $d_\mathrm{Sun}$ | — |
| Leg duration | Distances, angles, light time (5) | Minimum SEP angle $\theta_\mathrm{SEP}$ | |
| | Extremum refinement | Maximum light time $\tau$ | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Trajectory and epoch | $\mathbf r,t_0$ | m, date | Phase `[orbit]` or `conditions.orbit` | required |
| Leg duration | $T$ | s | Phase `duration` | one cycle of a periodic orbit |

### Equations

There is one leg per phase, in phase order (one for the design orbit if there are no phases), starting at the epoch of its trajectory. The span is the orbit's one-off span, else the phase `duration`, else one period (`span_basis`: `one_off`, `phase_duration`, `one_cycle`). Positions are in geocentric ECI axes, and the Earth distance uses the orbit radius directly to avoid subtracting two large positions.

Let $\mathbf x$ and $\mathbf s$ be the geocentric spacecraft and Sun positions (m), $\angle$ the angle between two vectors (rad), and $c=299792458$ m/s.
SEP is the angle at the Earth between the Sun and the probe. SPE is the angle at the probe between the Sun and the Earth. In the triangle Sun–Earth–probe, $\theta_\mathrm{SEP}+\theta_\mathrm{SPE}+\theta_\mathrm{S}=\pi$, where $\theta_\mathrm{S}$ is the angle at the Sun.

```math
d_\mathrm{Earth}=\|\mathbf x\|,\quad d_\mathrm{Sun}=\|\mathbf s-\mathbf x\|,\quad
\theta_\mathrm{SEP}=\angle(\mathbf s,\mathbf x),\quad
\theta_\mathrm{SPE}=\angle(\mathbf s-\mathbf x,-\mathbf x),\quad \tau=d_\mathrm{Earth}/c\tag{5}
```

For an orbit about the Sun, $d_\mathrm{Sun}$ is the orbit radius instead.

**Extremes.** The span is sampled at $T/720$ (`sample_step`) and (5) is evaluated at each sample. The smallest and largest sample of each quantity are refined by a golden-section search between the neighbouring samples (arc boundaries of a cruise chain are also candidates). The ephemeris is `de440` only if every (body, date) pair the leg reads is inside the table's range: each body at the start and the end of the period of the orbit that reads it (and, for a libration orbit, at its phase reference epoch and the dates its velocity difference reads).

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `sun_distance`, `earth_distance` | m | Minimum and maximum, each with its date |
| `sep_min` | rad | Smallest Sun–Earth–probe angle, with its date |
| `light_time_max` | s | Largest one-way light time, with its date |
| `series` | m, rad | Sun distance, Earth distance, SEP and SPE against time from the leg start |
| `span`, `span_basis`, `sample_step` | s | The leg's span, how it was chosen, and the step |
| `phase`, `central`, `start`, `ephemeris` | | Leg identity and the ephemeris used |

### Checks and verdicts

There are no verdict checks. An empty leg list or a non-positive span is an input error.

### Worked example

The demo's `LEOP` leg has a phase `duration` of 30 d = 2,592,000 s.

| Quantity | Equation | Value |
|---|---|---|
| `sample_step` | $T/720$ | $2592000/720=3600$ s |
| $d_\mathrm{Earth}$ | (5) | The orbit radius $6378137+550000=6928137$ m everywhere on the orbit, so the program prints equal minimum and maximum (to 2 nm) |
| $\tau$ | (5) | $6928137/299792458=0.02310978$ s, equal to `light_time_max` |
| $d_\mathrm{Sun}$ | (5) | $1.4945019\times10^{11}$ to $1.5070834\times10^{11}$ m, within $1\ \mathrm{AU}\,(1\pm0.0167)$ plus or minus the orbit radius |
| `sep_min` | (5) | 0.310826 rad on 2027-04-30T23:00:38Z. For a circular orbit this is $\lvert\beta\rvert$ |
| $\beta$ of `orbit.eclipse_season` | (4) | 0.31082 rad at that time, interpolated between 0.312526 rad (2027-04-30T00:00Z) and 0.310754 rad (2027-05-01T00:00Z). The two analyses agree |

### Limits

- The refinement assumes one extremum in the bracket around the extreme sample and cannot resolve variations faster than the sample step, so on a long leg in low Earth orbit the Earth–Sun angle is sampled coarsely.
- For an Earth orbit SEP is a geocentric direction difference that goes around once per revolution, so it is not a conjunction indicator there.

### Verification and source

`leo_one_cycle` in `orbit/geometry/tests.rs` checks the circular Earth radius, the light time and the bounds of the Sun distance; the geometry itself is tested in `timeline/geometry/tests.rs` (angle sum, law of cosines).
Source: [analysis](../../crates/lib/analysis/src/orbit/geometry.rs), [geometry evaluator](../../crates/lib/astro/src/timeline/geometry.rs), [extreme refinement](../../crates/lib/astro/src/timeline/geometry/extremes.rs).

## orbit.eclipse_season — Beta angle and eclipse seasons

### What it answers

How the beta angle and the time in umbra and penumbra change over the mission, and the date of the longest eclipse.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Element orbit | Beta angle (4) | Beta extremes $\beta_\mathrm{min}$, $\beta_\mathrm{max}$ | — |
| Mission duration | Illumination fraction (3) | Longest eclipse $T_\mathrm{eclipse}$ | |
| Season step | Time per orbit (6) | Eclipse-free duration | |
| | Cylindrical check (7) | Eclipses by another body | |
| | Search for the other body | | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Element orbit | — | — | Effective `[orbit]` | required |
| Mission duration | $T$ | s | `at_least` requirement with `input = "mission_duration"` | required |
| Season step | $\Delta t$ | s | `conditions.orbit.eclipse_season.step` | 86,400 s |
| Orbit history | — | — | Propagated maneuvers when present | the constant orbit |

### Equations

On each sampled date the Sun is held fixed in space for one revolution, and the shadow of a spherical central body follows from (3). The calculation uses the model's own orbit (a case's `beta` and `epoch` are ignored). The per-date table counts the shadow of the central body only; the shadow of another body (the Earth for a Moon orbit, the Moon for an Earth orbit) is searched separately ("Eclipses by another body"). An orbit about a planet other than the Earth has no other shadowing body.

The season is sampled at $\Delta t$ from 0 to $T$. On each date, $\beta$ comes from (4) using the orbit in effect. The in-orbit search scans the signed disc-overlap margins from (3) and refines their extrema and contacts. The nominal scan interval is $\max(5\ \mathrm{s},P/1200)$, reduced for a fast periapsis. Bisection narrows each contact to a 1 µs time bracket.

```math
T_\mathrm{eclipse}=\sum_i (t_{\mathrm{out},i}-t_{\mathrm{in},i})=T_\mathrm{umbra}+T_\mathrm{penumbra}\tag{6}
```

Umbra is the interval of full occultation. Penumbra is the interval between the outer contacts less the umbra, including annular cases. The longest eclipse and the beta extrema are selected across the sampled dates, and eclipse-free duration is the trapezoid integral of the no-eclipse indicator on the season grid.

For a circular orbit of radius $a$ with the Sun fixed, the cylindrical model has the closed form (figure above; Montenbruck and Gill, section 3.4.1):

```math
T_\mathrm{cyl}=\frac{P}{\pi}\arccos\frac{\sqrt{a^2-R^2}}{a\cos\beta}\tag{7}
```

It is zero for $|\beta|\ge\arcsin(R/a)$. The conical result is 0 to 30 s from this for a 550 km orbit.

**Eclipses by another body.** A body other than the central one can also hide the Sun (`Trajectory::extra_shadow_caster`): the Earth for an orbit about the Moon (a lunar eclipse), and the Moon for an orbit about the Earth (a solar eclipse seen from orbit). These events are rare (a few a year). The Earth's shadow covers a Moon orbit for hours; the Moon's shadow is narrower, mostly penumbra, and crosses an Earth orbit in minutes (low orbits) to about an hour or more (high orbits). One orbit per date would miss them, and they are not periodic, so they are kept out of the per-date table (and out of `longest` and `max_eclipse_duration`, which the power sizing reads as a repeating eclipse). They are found in two steps:

1. Scan the whole season every 300 s with the geometry only (no orbit). Seen from the central body's centre, the Sun and the other body are disks of angular radii $a$ and $b$ at angular separation $c$, at distances $d_\odot$ and $d_\mathrm{p}$. The shadow reaches a point within the apoapsis radius $r_\mathrm{max}$ of the centre only if the gap $g=c-(a+b)-\arcsin(r_\mathrm{max}/d_\mathrm{p})-\arcsin(r_\mathrm{max}/d_\odot)$ is not positive, with $a$ and $b$ taken at the closest distances $d_\odot-r_\mathrm{max}$ and $d_\mathrm{p}-r_\mathrm{max}$. An orbit that can reach the other body is a candidate at all times. A scan interval is a candidate when the smaller of its two end gaps is at most the change of the gap over the interval (the smooth gap cannot dip below its end values by more than that). Neighbouring candidates are joined, and each is widened by one orbit period on both sides so that an eclipse by the central body itself that joins the event is complete.
2. In each candidate window, use the same contact search as the timeline with moving positions of the Sun and the other body. Join overlapping or adjacent shadows into continuous eclipses. Report those that include the other body's shadow and clip them to the season. With propagated maneuvers, each part of a window uses the orbit in effect at that time, and eclipses that continue across a change of orbit are joined. $r_\mathrm{max}$ and the widening use the largest apoapsis radius and period among the orbits about the same body, so a shadow that only a raised orbit reaches is found. When a maneuver changes the central body, the search continues about the new one with the body that shadows it.

The cost includes the geometric scan over the season, orbit propagation in candidate windows and evaluations to refine the contacts.

**Candidate days.** An analysis that has to look at the worst of the season rather than a single day (`power.sizing`) takes its days from `EclipseSeasonOutput::candidates`, which is the only place that chooses them: the day of the longest eclipse (first), the days of the largest and the smallest signed beta, the day of the smallest $\lvert\beta\rvert$ (the largest $\lvert\beta\rvert$ is one of the two signed ends) and, when `parent_shadow` has an event, the longest eclipse that involves the other body. A day that fits several descriptions is one candidate that lists all its kinds. The candidate for the other body's eclipse starts at the eclipse's start, with the beta angle of the nearest sampled day. The list is a function of the output; it is not a field of it.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `points` | date, rad, s | Beta, umbra and penumbra per orbit at each date |
| `longest`, `max_eclipse_duration` | date, s | The sample with the longest umbra plus penumbra |
| `beta_min`, `beta_max` | rad | Smallest and largest signed beta, with dates |
| `eclipse_free_samples`, `eclipse_free_duration` | count, s | Dates with no eclipse, and the estimated eclipse-free time |
| `step`, `shadow_step`, `fixed_sun_per_orbit` | s | Season step, nominal in-orbit search interval, and the fixed-Sun approximation flag |
| `series` | rad, s | Beta, umbra, penumbra against time |
| `parent_shadow` | — | Only when a body other than the central one casts a shadow (an orbit about the Moon or the Earth). The name comes from the Moon orbit, where that body is the parent. `bodies` (the other bodies searched: `earth` for a Moon orbit, `moon` for an Earth orbit, in order when a maneuver changes the central body), `scan_step`, `windows`, `events`, `longest` |
| `parent_shadow.events[]` | date, s | `start`, `end`, `duration` (continuous eclipse, can exceed one orbit), `umbra`, `penumbra`, `parent_shadow` and `parent_umbra` (time inside the other body's shadow and umbra), `shadowed_by` (the bodies that shadowed it: the central body and the other body) |

### Checks and verdicts

There are no verdict checks. A Sun-centred orbit or a non-positive mission duration is an input error. Missing inputs are reported when there is no `mission_duration` requirement or the orbit is not an element orbit.

### Worked example

The 550 km sun-synchronous demo orbit with a mission of 31,557,600 s.

| Quantity | Equation | Value |
|---|---|---|
| $\beta$ range | (4) | 0.281730 rad (2027-06-02) to 0.454015 rad (2028-02-10) |
| Longest sample | (6) | 2027-06-02T00:00:00Z, $\beta=0.281730$ rad, 2099.02 s of umbra and 17.59 s of penumbra, totaling 2116.62 s |
| $\rho$, $\cos\rho$ | — | $\arcsin(6378137/6928137)=67.016^\circ$, $\sqrt{a^2-R^2}/a=0.390475$ |
| $\varphi$ | (7) | With $\cos\beta=0.960575$ the argument is $0.390475/0.960575=0.406501$, giving $66.015^\circ$ |
| $T_\mathrm{cyl}$ | (7) | $P\varphi/180^\circ=2104.8$ s with $P=5738.99$ s |
| Umbra, umbra plus penumbra | (7) | With the Sun's angular radius $\alpha=0.2633^\circ$ (at 1.012 AU) the umbra ends at $\rho-\alpha$ and the penumbra at $\rho+\alpha$. Replacing $\rho$ gives 2096.0 s and 2113.6 s |

The hand calculation uses a fixed circular orbit and an approximate solar angular radius. It differs by about 3 s from the contacts of (3) on the propagated orbit.

### Limits

- The other body's shadow is that of a sphere of its mean equatorial radius with no atmosphere enlargement (catalogued lunar eclipses use a slightly larger shadow, so their totality is a little longer). Only one extra shadow-casting body is counted, and when both bodies cover a part of the Sun at once the darker one is used, not their sum. The moons of other planets, and the Moon for a Sun–Earth libration orbit, are not counted.
- Eclipses by the other body are not in the per-date table, `longest`, `max_eclipse_duration` or the power sizing's periodic eclipse; they are in `parent_shadow`, and any time-series analysis run on a case whose `epoch` falls in one shows it through the timeline's sunlit fraction.
- The in-orbit search assumes that the scan resolves consecutive extrema of the shadow margin. The date of the longest eclipse is limited by the season step.
- The integration window uses the Kepler period $P$. With $J_2$, the secular change in mean anomaly shifts the time for one revolution by a few seconds at 550 km, so the window can differ from a full revolution by that amount.

### Verification and source

`cylindrical_shadow_matches_hand_calculation` in `orbit/eclipse_season/tests.rs` checks (7) for $\beta=0^\circ,30^\circ,60^\circ$ and that the conical umbra is within 30 s of it; `no_eclipse_above_critical_beta` checks that no eclipse is found for $|\beta|>\arcsin(R/a)$.
The parent-body search is verified in `orbit/eclipse_season/tests.rs`. `lunar_eclipse_umbra_time_is_within_the_hand_calculated_bounds` takes the total lunar eclipse of 2029-06-26 (greatest eclipse 03:23:22 TD, umbral magnitude 1.8436, total phase 101.9 min; NASA, [Five Millennium Catalog of Lunar Eclipses](https://eclipse.gsfc.nasa.gov/LEcat5/LE2001-2100.html), page LE2001-2100, read when this was written) and a 100 km polar lunar orbit. The umbra radius at the Moon's distance $x$ is $R_u=R_E-x(R_\odot-R_E)/D$ (4,658 km at $x=373{,}263$ km, about 4,600 km at the mean distance), the Moon crosses the axis at $v=982$ m/s, and the time inside the umbra lies between $2(R_u-r)/v=5{,}744$ s (the whole orbit of radius $r=R_M+h$ inside) and $2(R_u+r)/v=13{,}228$ s (any part inside; the central chord). The program gives 7,957 s, above the 101.9 min (6,114 s) totality and inside the bounds; the orbit's own motion (1.6 km/s) interleaves with the Moon's occultation, so no sharper bound exists without the pass geometry. `season_events_agree_with_the_timeline` cross-checks a year of events against the runs of eclipse longer than one orbit in an independent timeline. `windows_contain_the_catalogued_lunar_eclipses` in `shadow/parent/tests.rs` checks the search against the 2029 catalogue entries (2029-06-26 and 2029-12-20, 22:43:12 TD) and that the Moon's centre is sunlit outside every window.
Source: [analysis](../../crates/lib/analysis/src/orbit/eclipse_season.rs), [parent-body search](../../crates/lib/analysis/src/orbit/eclipse_season/parent.rs), [shadow](../../crates/lib/astro/src/shadow.rs), [parent shadow](../../crates/lib/astro/src/shadow/parent.rs), [beta](../../crates/lib/astro/src/orbit/beta.rs).

## orbit.decay — Drag decay and station keeping

### What it answers

How long the orbit lasts without thrust, how fast the altitude falls, and the delta-v needed to keep the altitude, for low, moderate and high solar activity and for the dated activity of a space weather table if one is installed.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Orbit, mass, drag area | Orbit-mean decay rate (8) | Lifetime, re-entry date | `near_circular` |
| Solar activity | Hold delta-v (8) | Decay rate $-\dot a$, altitude history | `lifetime_vs_mission` |
| Hold span, band | Hold life (9) | Annual delta-v $\Delta v_\mathrm{yr}$ | `propellant_life` |
| Propellant | | Hold life $T_\mathrm{hold,life}$ | `max_lifetime` |

### Inputs

The `decay` keys are in `conditions/orbit.toml`. $Y=31557600$ s is a Julian year.

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Earth element orbit; mass | $m$ | kg | Effective `[orbit]`; part mass properties | required |
| Drag area | $A$ | m² | `decay.drag_area` or sized part boxes | mean projected area of the boxes over all directions; also over the angles of a tracking joint |
| Drag coefficient | $C_\mathrm D$ | 1 | `analysis.aocs.drag_coefficient` | 2.2 |
| Span, re-entry altitude | $T_\mathrm{span}$, $h_\mathrm{entry}$ | s, m | `decay.span`, `decay.reentry_altitude` | 25 Julian years, 120,000 m |
| Band, hold span | $b$, $T_\mathrm{hold}$ | m, s | `decay.band`; `input = "mission_duration"` requirement | continuous hold, 1 Julian year |
| Disposal limit | $T_\mathrm{max}$ | s | `orbit.decay` criterion `max_lifetime` | optional |
| Propellant, thrusters | — | kg, s | [Propulsion](propulsion.md); with propulsion parts but no maneuver the delta-v is not computed (see below) | optional |
| Dated solar activity | — | sfu, 1 | Installed `space_weather` data set | presets always run |

### Equations

Drag shrinks the orbit. The model follows the semi-major axis $a$ through the loss of orbital energy, $\dot a=2a^2(\mathbf v\cdot\mathbf a_\mathrm D)/\mu$, averaged over one two-body revolution sampled at 12 points, and that revolution is averaged again over three phases of the Earth's rotation (see below). The velocity $\mathbf v$ is inertial, while the drag acceleration $\mathbf a_\mathrm D$ uses the velocity relative to the atmosphere, which rotates with the Earth (King-Hele's $\dot a=-\rho\sqrt{\mu a}/\mathcal B$ for a non-rotating, constant-density atmosphere).
Eccentricity, argument of perigee, inclination and the drag area are held fixed, and $\Omega$ drifts at the $J_2$ rate of (1). The model is for near-circular Earth orbits roughly 180–1,000 km high.

Drag uses the NRLMSISE-00 effective mass density (`gtd7d`), including anomalous oxygen. The density is evaluated with the 10.7 cm flux $F_{10.7}$, its 81-day average $\bar F_{10.7}$ (sfu) and the Ap index. The always-run presets are the ECSS-E-ST-10-04C table 6-3 values $(F_{10.7},\bar F_{10.7},\mathrm{Ap})=(65,65,0)$, $(140,140,15)$, $(250,250,45)$ for low, moderate and high activity.

With the data set `space_weather` installed (`fune data fetch space_weather`), the `dated` condition uses samples every 27 days from the effective orbit epoch through $\max(T_\mathrm{span},T_\mathrm{hold})$, including the end of that interval. The series is generated after any input patch. A patch that supplies `dated_weather` uses that series, and `dated_weather: null` disables the dated condition.

![Altitude decay and re-entry](../assets/figures/orbit-decay.svg)

*The passive trace falls to the re-entry altitude. Banded maintenance returns the orbit to its starting altitude every time it has fallen by the band $b$.*

With $\mathcal B$ the ballistic coefficient (kg/m²), $\rho$ the density, $\boldsymbol\omega_\mathrm{Earth}$ the Earth's angular velocity, $\mathbf v_\mathrm{rel}$ the velocity relative to the co-rotating atmosphere, angle brackets the average over one revolution and $\hat{\mathbf v}$ the unit velocity:

```math
\begin{aligned}
\mathcal B&=m/(C_\mathrm DA),&
\mathbf v_\mathrm{rel}&=\mathbf v-\boldsymbol\omega_\mathrm{Earth}\times\mathbf r,\\
\mathbf a_\mathrm D&=-\rho\|\mathbf v_\mathrm{rel}\|\mathbf v_\mathrm{rel}/(2\mathcal B),&
\dot a&=2a^2\langle\mathbf v\cdot\mathbf a_\mathrm D\rangle/\mu,\\
\dot V_\mathrm{hold}&=-\langle\hat{\mathbf v}\cdot\mathbf a_\mathrm D\rangle,&
\Delta v_\mathrm{yr}&=\Delta v_\mathrm{hold}\,Y/T_\mathrm{hold}
\end{aligned}\tag{8}
```

The density has a small dependence on the Earth's rotation phase (the longitude terms of NRLMSISE-00): for the same inertial orbit the revolution average swings by about 0.4 % over one day. A step of up to 10 days (the cap) is close to a whole number of sidereal days, so a step that sampled only one phase would pick nearly the same phase every time, and the swing would beat into a bias of about 1 km in the 25-year altitude. The average therefore takes the revolution mean at three phases spread evenly over the day centred on the step time, which cuts the swing to about 0.09 %, and the step cap stays at 10 days (the altitude and lifetime then change by only metres when the cap is halved).

The state $(a,\Omega,\Delta v)$ is integrated by fixed-step Runge–Kutta (the step is the drop of at most 1,000 m per step, between 10 minutes and the 10-day cap, and is cut at the dated weather samples), and the time at which the perigee altitude $a(1-e)-R$ reaches $h_\mathrm{entry}$ is the lifetime (absent if there is no re-entry within the span).
$\Delta v_\mathrm{hold}$ is the integral of $\dot V_\mathrm{hold}$, the delta-v rate that cancels the along-track drag, over the hold span; with a band, $a$ is reset to $a_0$ (an instantaneous reboost, counted as a burn) when $a\le a_0-b$.
The delta-v the propellant can give follows from the wet mass $m_0$ (the dry mass plus the load in effect of `propulsion.propellant`, a written `propellant_mass` if any), the usable propellant $m_\mathrm p$ and the specific impulse $I_\mathrm{sp}$ of the lowest-$I_\mathrm{sp}$ thruster named by `station_keeping` maneuvers (else the one propellant group with thrusters; otherwise `station_keeping_thruster` warns):

```math
\Delta v_\mathrm{avail}=I_\mathrm{sp}\,g_0\ln\frac{m_0}{m_0-m_\mathrm p},\qquad
T_\mathrm{hold,life}=\frac{\Delta v_\mathrm{avail}}{\Delta v_\mathrm{yr}}\,Y\tag{9}
```

### Outputs

Results are given per condition (`low`, `moderate`, `high`, and `dated` if available) in `cases`. `used` gives the values that went in: `drag_area` and its `area_source`, and, when the area comes from the part boxes and a joint moves one of them, the smallest and largest area over the angles of the joint (`drag_area_joint_range`).

| Output | Unit | Meaning |
|---|---|---|
| `lifetime`, `reentry_epoch` | s, date | Time and date at which the perigee reaches $h_\mathrm{entry}$, absent if not within the span |
| `decay_per_day`, `initial_decay_rate` | m, m/s | Initial altitude loss per day and the rate $-\dot a$ at the epoch |
| `station_keeping` | m/s, s | Annual and total delta-v, burn count, interval, delta-v per burn, propellant life |
| `weather_sources` | — | Dated series sample counts by source for F10.7 and Ap, with the first use of forecasts and presets |
| Other outputs | | `decay_first_year`, `final_altitude`, `initial_density`, `series`, `used` (see `fune analyze orbit.decay --json`) |

The analysis response includes `space_weather` when the run uses the series generated from the installed table.

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `near_circular` | — | — | $e>0.01$ |
| `lifetime_vs_mission` | Shortest lifetime (span if no re-entry) over the mission duration, minus 1 | — | Shortest below the mission duration, or no re-entry in a span shorter than it |
| `propellant_life` | Shortest hold life over the mission duration, minus 1 | — | Shortest hold life below the mission duration |
| `max_lifetime` | $T_\mathrm{max}$ over the lifetime, minus 1 | Lifetime above the limit | No re-entry in a span shorter than the limit |
| `station_keeping_unplanned` | — | — | Propulsion parts but no maneuver, and a tank without a written `propellant_mass` |
| `unloading_propellant` | — | — | The wet mass lacks [RCS unloading propellant that cannot be computed](propulsion.md#propulsionpropellant--propellant), so the real delta-v is lower. `propellant_life` is then a warning instead of `ok`. Without a propulsion thruster the decay does not use the propellant, so it is computed even if `propulsion.propellant` cannot be |

The drag mass $m$ is always the dry mass of the parts: it never includes the propellant, with or without maneuvers. A design with propulsion parts but no maneuver does not stop for a missing maneuver. The delta-v the propellant can give comes from the maneuvers, so it is not computed, and `station_keeping_unplanned` says so and states the propellant written on the tanks (a tank without a written load counts as 0 kg). It is a warning when a tank has neither a written load nor maneuvers (that tank is named), and otherwise informational. The tank loads are read by the same projection as the launch analyses (`LaunchMass`).

The lifetime checks need a mission duration, and `max_lifetime` uses `dated` if present, else `moderate`. A perigee at or below the re-entry altitude, or a body other than Earth, is an input error.

### Worked example

The demo has mass 5.548 kg, $C_\mathrm D=2.2$, drag area 0.107722 m² (0.107514 m² to 0.108376 m² over the angles of the joint of `SAP_PY`) and a 550 km sun-synchronous orbit at 2027-04-01.

| Quantity | Equation | Value |
|---|---|---|
| $\mathcal B$ | (8) | $5.548/(2.2\times0.107722)=23.410$ kg/m² |
| $\dot a$, high preset | (8) | With $\rho=1.833\times10^{-12}$ kg/m³ and the air-rotation factor $(1-\omega_\mathrm Ea\cos i/v)^2=1.0177$ the King-Hele form gives $-4.188\times10^{-3}$ m/s; the program prints $-4.1924\times10^{-3}$ m/s (0.12 % apart; the density is the revolution mean over the Earth's rotation phases, not the value at one phase) |
| `decay_per_day`, lifetime, high | — | 362.2 m; 21,101,296 s = 244.23 d. `lifetime_vs_mission` margin $244.23/365.25-1=-0.331$: warns |
| Lifetime, moderate | — | 94,083,714 s = 2.98 yr (re-entry on 2030-03-24), initial loss 66.54 m/day |
| $\Delta v_\mathrm{yr}$ | (8) | 11.5452 m/s (moderate), 62.9759 m/s (high; below the initial rate times a year, since the integral uses the density through the year) |
| $\Delta v_\mathrm{avail}$, $T_\mathrm{hold,life}$ | (9) | 137.570 m/s (thruster `EPT`, 0.06526 kg of propellant); $137.570/11.5452=11.916$ yr (moderate) |
| `max_lifetime` margin | — | $25.0/2.98-1=7.39$ (moderate preset; no dated data in this run) |

### Limits

- The drag model is for Earth orbits only; an orbit around another body is reported as not applicable (the missing input `conditions.orbit.central`, not an input error).
- The orbit average assumes a near-circular orbit of about 180–1,000 km, with eccentricity, perigee argument and drag area fixed (include tumbling in the area you write). The area from the part boxes is a mean over all directions, also when the attitude law keeps one face to the flow, and it counts every angle in the range of a tracking joint alike; several joints move together over their ranges. The last days before re-entry are coarse.
- Maintenance is integrated drag with instantaneous reboosts, not a thrust design; thruster limits are not checked.
- The solar activity is a constant preset or a table value held for 27 days.
- The integration step is capped at 10 days; the Earth-rotation phase average is what makes the result independent of that cap to about 0.1 % of the altitude lost (a 25-year case changes by metres when the cap is halved).
- The box area and $C_\mathrm D=2.2$ (Vallado §8.6.2) dominate the uncertainty together with the density model.

### Verification and source

`equatorial_rates_match_king_hele_by_hand` in `orbit/decay/tests.rs` compares density, $\dot a$ and the cancelling thrust for an equatorial circular orbit with the King-Hele form to $10^{-5}$; `step_cap_does_not_change_the_result` in `orbit/decay/step_tests.rs` halves the step cap and requires the final altitude and the lifetime to move by less than the measured residual swing ($\varepsilon$) times the altitude lost or the lifetime (`averaging_earth_phases_removes_most_of_the_daily_swing` measures $\varepsilon$); `structure/external_geometry/joint_mean.rs` checks the area with joints (a lone box keeps its mean area at every angle, a fixed joint gives the area of the turned box, and the 15° step agrees with a 5° step within 0.1 %); other tests check the area rules, published magnitudes, the dated lookup and the propellant selection.
Source: [analysis](../../crates/lib/analysis/src/orbit/decay.rs), [orbit averages](../../crates/lib/analysis/src/orbit/decay/rates.rs), [integration](../../crates/lib/analysis/src/orbit/decay/simulate.rs).

## References

- O. Montenbruck and E. Gill, *Satellite Orbits*, Springer, 2000.
- D. A. Vallado, *Fundamentals of Astrodynamics and Applications*, 4th ed., 2013.
- D. King-Hele, *Satellite Orbits in an Atmosphere*, Blackie, 1987.
- J. M. Picone et al., *NRLMSISE-00 empirical model of the atmosphere: Statistical comparisons and scientific issues*, 2002. [Paper](https://doi.org/10.1029/2002JA009430)
- R. S. Park et al., *The DE440 and DE441 Planetary and Lunar Ephemerides*, 2021. [Paper](https://ssd.jpl.nasa.gov/doc/Park.2021.AJ.DE440.pdf)
- J. Meeus, *Astronomical Algorithms*, 2nd ed., 1998.
- ECSS-E-ST-10-04C, *Space environment*, 2008.
- D. L. Richardson, *Analytic construction of periodic orbits about the collinear points*, Celestial Mechanics 22, 1980.
