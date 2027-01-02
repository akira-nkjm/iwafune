# Power analyses

The power analyses answer the questions of concept design about power. How much electrical load does each operating mode draw? How much power do the solar panels produce, in sunlight and over a whole orbit? Does the battery stay within its allowed depth of discharge? How large must the array and the battery be? Does the drive of a paddle that follows the Sun have enough power and life?

| ID | Purpose | Main inputs | Main outputs |
|---|---|---|---|
| `power.mode_load` | Mean and peak load of each mode | State powers, duty fractions, unit counts, growth margins | Load per mode, part and group |
| `power.solar_sunlit` | Panel output in sunlight for each attitude law | Panels, part boxes, orbit, attitude law | BOL and EOL power per panel and mode |
| `power.orbit_generation` | Generation through eclipse and partial shadow | Panels, orbit, attitude law, shadow model | Generation history, orbit average, eclipse length |
| `power.energy_balance` | Battery state of charge and energy margin | Generation, mode loads, battery, operating sequence | State of charge, depth of discharge, energy margin |
| `power.sizing` | Panel area and battery capacity needed | Longest eclipse, loads, panels, efficiencies, mission duration | Required area and capacity, margins |
| `power.thrust_balance` | Battery balance while a maneuver fires | Firing mode, duty, sunlit-only flag, battery | Balance per maneuver |
| `power.joint_drive` | Drive time and life of the tracking joints | Joints, orbit, attitude laws, mode states, mission duration, rated turns | Turns per day and over the mission, drive time per mode |

The analyses build on one another. All generation figures come from one panel model, and the battery model of the energy balance is reused by the sizing and the thrust balance.

```mermaid
flowchart LR
  SM["panel model"] --> SS["power.solar_sunlit"]
  SM --> OG["power.orbit_generation"]
  SM --> EB["power.energy_balance"]
  ML["power.mode_load"] --> EB
  ML --> SZ["power.sizing"]
  ES["orbit.eclipse_season"] --> SZ
  EB --> SZ
  EB --> TB["power.thrust_balance"]
  ML -. "state driving" .- JD["power.joint_drive"]
```

## Common ground

### Frames and attitude laws

Panel normals are given in the frame of their part and rotated into the spacecraft body frame by the selected configuration. An attitude law gives the rotation from the body frame to the inertial frame (ECI) at each sample. The Sun direction in the body frame, $\hat{\mathbf s}$, is the inertial Sun direction rotated back by it.

The laws are read from `analysis.aocs.law.<mode>`, and a phase's `[law.<mode>]` replaces the design entry for that mode. Four kinds exist.

- `sun_pointing` aligns the body axis `axis` with the Sun and the secondary axis `secondary` with the orbit normal (the velocity direction if the two are nearly parallel).
- `nadir_pointing` aligns `axis` with the direction to the central body and `along_track` with the velocity.
- `body_pointing` aligns `axis` with the direction to the body `target` (for example the Earth, for a lunar orbiter) and `secondary` with the velocity.
- `inertial` holds a fixed quaternion `orientation`.

The primary axis is aligned exactly and the secondary as closely as that allows. The direction the secondary axis is brought to can be chosen with `secondary_reference` (the Sun, the orbit normal, the velocity or a body); see [AOCS: attitude laws](aocs.md#attitude-laws). Without further input the primary axis is +Z, the secondary axis is +X, and the inertial quaternion is the identity. If no mode is named and the design does not hold exactly one law, the law is reported as a missing input.

### Beta angle

The solar beta angle $\beta$ is the signed angle between the Sun direction and the orbit plane, with $\sin\beta=\hat{\mathbf h}\cdot\hat{\mathbf s}$ for the unit orbit normal $\hat{\mathbf h}$. The incidence angle $\theta$ between a panel normal $\hat{\mathbf n}$ and the Sun has $\cos\theta=\hat{\mathbf n}\cdot\hat{\mathbf s}$.

![Panel incidence angle and solar beta angle](../assets/figures/power-incidence.svg)

*Left: the incidence angle $\theta$ between the panel normal and the Sun. Right: the beta angle $\beta$ between the Sun and the orbit plane.*

An analysis case can set `beta`. The right ascension of the ascending node is then replaced so that the orbit has that beta angle at its epoch. This works only for an orbit given by Kepler elements, and any other orbit source stops the analysis with an input error.

### Orbit sampling

The time-series analyses sample the orbit on a base grid at $0,\Delta t,2\Delta t,\dots$ up to the span, with the last sample exactly on the span end. The step is

```math
\Delta t=\max\left(30\ \mathrm{s},\ T/200\right)
\tag{1}
```

where $T$ is the orbital period in s. The span is $N$ orbits: the case's `orbits`, else `analysis.power.orbits`, else 3 (an orbit around the Sun uses 1; 0 counts as 1). An orbit that does not repeat is solved over its whole span, and $T$ is that span. `power.solar_sunlit` always uses one orbit.

### Illumination and eclipse

The illumination fraction $\nu$ is the smaller of the fractions from the central body and the other shadowing body (the Earth for a Moon orbit, the Moon for an Earth orbit). Power treats $\nu\ge0.5$ as sunlight (the threshold that switches the load can be set separately, see `power.energy_balance`). The timeline adds geometrically located umbra and penumbra contacts, penumbra quadrature points and samples on both sides of $\nu=0.5$ to the base grid. A short umbra also gets an interior sample. Eclipse windows use the samples just inside the contacts, and averages and energy integrals use the elapsed time between samples.

### Orbit averages

An orbit average covers the complete orbits of the span. It is the sum of the trapezoid integrals over those orbits divided by their total duration. Generation and energy balance add samples at the orbit boundaries. If the span holds no complete orbit, the whole span is averaged and the output carries a `span_fallback` marker. The service turns it into a `span` warning, or into an `ok` notice for an orbit that does not repeat.

### Signs

Generation and load are magnitudes in W. The net bus power is generation minus load. In the battery model a positive net power charges and a negative one discharges.

## power.mode_load — Mode power consumption

### What it answers

What does each mode draw on average, in sunlight and in eclipse, and what is the sum of the individual state peaks?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| State powers, shares | Mean part power (2) | Mean load $P_\mathrm{mode}$ | — |
| Unit counts, spares | Sum with growth (2) | Load with growth $P_\mathrm{g}$ | |
| Growth margins | Peak envelope (3) | Peak $P_\mathrm{peak}$ | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Power of one unit in a state | $p_{is}$ | W | Part attribute `power`, per state | required for states with a positive share |
| Time share of a state | $f_{is}$ | 1 | `modes/<ID>.toml`: `state`, `duty`, optional `[eclipse]` | base state takes the rest |
| Units in a state | $n_{is}$ | 1 | Part `count`, `redundancy`; mode `active`, `spare_state` | `count` 1, all active |
| Growth margin | $g_i$ | 1 (shown as %) | Part `maturity` in `budget/policy.toml` `[growth]` | 0 |

The typed input also has `default_growth_margin` (0), used when a part carries no margin.

### Equations

A mode gives each part a base state, and a `duty` table gives the time share of other states. The base state takes the rest and nothing is added for the order in time, so the result is a time average. A part without an assignment, or with no power value for a state it uses, is not counted as 0 W. It is left out of the sums and reported.

**Mean load and growth.** For part $i$ the state list holds the duty states and the base state with $n_{is}=a_i$ ($a_i$ active units), and the spare state with $f_{is}=1$ and $n_{is}=N_i-a_i$. The base share is $f_{i,\mathrm{base}}=\max\left(0,\,1-\sum f_{is}\right)$. A cold spare is `off`, and a warm spare uses the mode's `spare_state` (else the first of `standby` and `idle` in the part's vocabulary). Spares load the bus at all times.

```math
\bar P_i=\sum_s f_{is}\,n_{is}\,p_{is},\qquad
P_\mathrm{mode}=\sum_i \bar P_i,\qquad
P_\mathrm{g}=\sum_i (1+g_i)\,\bar P_i
\tag{2}
```

All in W: $\bar P_i$ is the mean of a part, $P_\mathrm{mode}$ the sum over parts and $P_\mathrm{g}$ the sum with growth. An `[eclipse]` table replaces the whole assignment of each part it names, for eclipse only, and (2) is evaluated again for the eclipse totals. The peak and the group sums always use the sunlit assignment.

**Peak.** For each part, the largest active-state power among states with $f_{is}>0$ is added to the spare power:

```math
P_\mathrm{peak}=\sum_i (1+g_i)\left(\max_{s:\,f_{is}>0}\,a_i\,p_{is}\;+\;(N_i-a_i)\,p_{i,\mathrm{spare}}\right)
\tag{3}
```

Equation (3) assumes that every part is in its highest state at the same moment. It is an envelope, not a prediction.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `total`, `total_with_growth` | W | Mean sunlit load, without and with growth |
| `total_eclipse`, `total_eclipse_with_growth` | W | Mean eclipse load |
| `peak_with_growth` | W | Sum of part peaks (3) |
| `parts[]`, `groups[]` | W | Per part: states, share, power, mean, growth margin, spare power. Per group: total and total with growth |
| `unassigned`, `missing_power` | — | Parts left out of the sums |

### Checks and verdicts

No criterion is applied. The warning keys `unassigned`, `missing_value` and `unknown_part` mark incomplete sums. An inconsistent state list (a share outside 0 to 1, `active` above `count` and the like) is an input error. Consumption against an allocation is judged by the [power budget](budgets.md). A part whose `power` is written but cannot be read (an unknown unit, a wrong dimension, or neither a value nor a value per state) is a missing input naming the part, for every analysis that uses the mode loads; it is not left out of the sums.

### Worked example

The demo mode `DOWNLINK` has no `[eclipse]` table, so its sunlit and eclipse loads are equal. These parts draw power (the others are `off` and draw 0 W):

| Quantity | Equation | Value |
|---|---|---|
| `STX`: `tx` 1, 9.5 W, $g=0.10$ | (2) | $\bar P=9.5$ W, with growth 10.45 W |
| `UHF_TRX`: `rx` 0.9 (0.45 W), `tx` 0.1 (3.8 W), $g=0.05$ | (2) | $0.9\times0.45+0.1\times3.8=0.785$ W, with growth 0.82425 W |
| `HTR_CAM`: `off` 0.8 (0 W), `on` 0.2 (7 W), $g=0.05$ | (2) | $\bar P=1.4$ W, with growth 1.47 W |
| Ten drawing parts (the others: `GPS` 0.9, `HTR_BAT` 0.3, `OBC` 0.65, `PCDU` 0.35, three `RW` of 0.6, four `SS` of 0.13, `STT` 1.1) | (2) | $P_\mathrm{mode}=17.305$ W, $P_\mathrm{g}=18.72275$ W |
| Peak: heater `on` 3 W and 7 W, `UHF_TRX` `tx` 3.8 W, each with growth (3.15, 7.35, 3.99 W); other parts have one state | (3) | 30.6035 W |

### Limits

- Duty fractions give no timing inside the orbit. The peak sum assumes all part peaks coincide.
- A load that depends on eclipse is modeled only through the `[eclipse]` replacement.
- The result carries no uncertainty beyond the growth margin and the case's value side.

### Verification and source

`mode_load/tests.rs` checks hand sums for the duty mix with growth (`duty_and_growth_by_hand`), cold and warm spares, the eclipse replacement, and the rule that a part missing a value is reported and not counted as zero. Sources: [mode_load.rs](../../crates/lib/analysis/src/power/mode_load.rs), [modes.rs](../../crates/lib/analysis/src/modes.rs) (states, spares, duty), [power.rs](../../crates/app/projection/src/power.rs).

## power.solar_sunlit — Sunlit power generation

### What it answers

How much power does each solar panel deliver to the bus while the spacecraft is sunlit, for each attitude law?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Panel area, efficiencies | Irradiance (4) | Panel power $P_i$ (BOL, EOL) | — |
| Sun distance, direction | Lit fraction (5) | Array mean sunlit power | |
| Part boxes | Panel power (6) | Lit fraction $f_{\mathrm{lit},i}$ | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Panel area | $A_i$ | m² | `solar_panel` `area` times `count` | required |
| Panel normal | $\hat{\mathbf n}_i$ | 1 | `normal` (part frame), rotated to the body | required |
| Cell efficiency, packing, EOL factor | $\eta_i,k_i,\ell_i$ | 1 (shown as %) | `cell_efficiency`, `packing_factor`, `eol_factor` | required, 1, 1 |
| Conversion to the bus | $\eta_\mathrm{bus}$ | 1 (shown as %) | `analysis.power.conversion_efficiency` | 1 |
| Irradiance | $S$ | W/m² | Solar constant scaled by each sample's Sun distance | 1361 at 1 au if unknown |
| Sun direction | $\hat{\mathbf s}$ | 1 | Orbit and attitude law of each mode, in the body frame | required |
| Part boxes | — | m | Part `size`, placed by the configuration | shadowing on when boxes exist |
| Albedo (optional) | $a$ | 1 (shown as %) | `analysis.power.albedo.value`; used only when `analysis.power.albedo.enabled` is true | the central body's default (Earth 0.30, Moon 0.12). The thermal cases' albedo is not read |
| Cell response to reflected light | $r$ | 1 (shown as %) | `analysis.power.albedo.response` | 1 |
| Joint of a panel | $\mathbf a,\mathbf t,\theta$ | 1, rad | `[joint]` on the panel's part or an ancestor in its mount chain, axis and direction in the body frame of the configuration in effect. The law is the one of the configuration, else of the mode, else of the part ([model.md §7.12](../model.md)) | none: the panel does not move |
| Drive rate limit | $\omega_{\max}$ | rad/s | `max_rate` of that `[joint]` | none: the joint is always at the angle of its law |

A `packing_factor` or `eol_factor` that is written but cannot be read (an unknown unit or a wrong dimension) is a missing input naming the panel; the default is used only when it is not written.

`analysis.power.shadowing = false` switches shadowing off. `analysis.power.albedo.enabled = true` adds the sunlight reflected by the central body (equation 6b); it is off by default, and then no result changes. The typed input accepts a fixed `solar_flux` or a single body-frame Sun direction instead of an orbit.

### Equations

Each panel is a flat, one-sided plate with no cell temperature effect. EOL differs from BOL only by $\ell_i$. The analysis assumes full illumination ($\nu=1$) so that only the attitude changes the result, and it averages over sunlit samples only ($\nu\ge0.5$, trapezoid rule, one orbit with step (1)). Eclipse belongs to `power.orbit_generation`.

**Irradiance.** From the solar constant $S_0=1361$ W/m² at $d_0=1$ au:

```math
S=S_0\left(\frac{d_0}{d}\right)^{2}
\tag{4}
```

**Part shadows.** The Sun is a point source with parallel rays and every part is an opaque box. The shadow of a box is the convex hull of its points above the face plane, projected along the rays onto the plane and clipped to the face (see [lit.rs](../../crates/lib/analysis/src/structure/external_geometry/lit.rs)). With $A_\mathrm{dark}$ the area of the union of all hulls and $A_\mathrm{face}$ the face area:

```math
f_{\mathrm{lit},i}=1-\frac{A_\mathrm{dark}}{A_\mathrm{face}}
\tag{5}
```

![Shadow of a part box on a panel face](../assets/figures/power-shadow.svg)

*A part box raised above the face shifts its outline along the rays. The union of the shifted outlines, including the footprint of the box on the face, is the dark area.*

Only the part of a box that rises more than $10^{-4}$ m above the face plane shades. Boxes flush with the face and the panel's own box do not, and a part mounted on the face shades the area under it. The cell face is the panel's own box face whose normal matches the written one (cosine at least 0.999). A face that matches no box is unshaded and listed in `shadowing.unshadowed`.

**Joint (moving panels).** A panel whose part, or an ancestor in its mount chain, has a `[joint]` turns about the joint axis. The normal at each sample is the written one rotated by the joint angle $\theta$, a right-handed rotation about the unit axis $\mathbf a$ (body frame), and the Sun direction of the same sample sets $\theta$. For a `sun_tracking` joint with the direction $\mathbf t$ to turn toward the Sun, project both onto the plane perpendicular to the axis, $\mathbf t_\perp=\mathbf t-(\mathbf t\cdot\mathbf a)\mathbf a$ and $\mathbf s_\perp=\hat{\mathbf s}-(\hat{\mathbf s}\cdot\mathbf a)\mathbf a$:

```math
\theta=\operatorname{atan2}\!\big(\mathbf a\cdot(\mathbf t_\perp\times\mathbf s_\perp),\ \mathbf t_\perp\cdot\mathbf s_\perp\big),\qquad
\hat{\mathbf n}_i(t)=R(\mathbf a,\theta)\,\hat{\mathbf n}_{i,0}
\tag{6a}
```

A `station_tracking` joint uses (6a) with the direction to the ground station in view with the highest elevation in place of $\hat{\mathbf s}$, and holds its angle while no station is in view ([model.md](../model.md) §7.12).

With the travel limits `range`, $\theta$ is the angle inside $[\theta_{\min},\theta_{\max}]$ nearest to this ideal one, measured with wrap-around (an equivalent angle a full turn away is used if it lies inside; otherwise the nearer end, the lower end on a tie). If the Sun is along the axis ($\mathbf s_\perp$ or $\mathbf t_\perp$ shorter than $10^{-9}$ for unit vectors) the angle is undefined: the previous sample's angle is held, and the first sample holds 0 (inside the range). The angle follows the geometry in eclipse too. A `fixed` joint has $\theta$ = `angle`. The $\hat{\mathbf n}_i$ of (6) is this moved normal. With a tracking panel that keeps up, what remains of the incidence is the Sun's angle out of the plane of rotation $\varepsilon$, so $\cos\theta_i=\cos\varepsilon=\sqrt{1-(\hat{\mathbf s}\cdot\mathbf a)^2}$ when $\mathbf t$ is the panel normal.

**Drive rate limit.** With `max_rate` ($\omega_{\max}$) on the joint, the angle of the law is only a target $\theta^\ast_k$ at the sample $t_k$, and the joint moves toward it from its previous angle:

```math
\theta_k=\theta_{k-1}+\operatorname{sgn}(\Delta_k)\,\min\!\big(|\Delta_k|,\ \omega_{\max}(t_k-t_{k-1})\big),\qquad
\Delta_k=\theta^\ast_k-\theta_{k-1},\qquad \theta_0=\theta^\ast_0
\tag{6c}
```

A joint with a `range` turns inside it, so $\Delta_k$ is the plain difference. If the range is wider than a full turn, the target is, among the angles inside it that point the same way, the one nearest to $\theta_{k-1}$, so the joint goes on past half a turn instead of turning almost a full turn back. Without a `range`, $\Delta_k$ is wrapped into $[-\pi,\pi]$ and the joint turns the short way. The lag is $|\Delta_k|-\omega_{\max}(t_k-t_{k-1})$ when that is positive, and 0 when the joint keeps up. The joint turns in eclipse too. Without `max_rate`, $\theta_k=\theta^\ast_k$.

**Joints on one mount chain.** When the mount chain of a panel has several joints (a two-axis drive), the angles are set from the joint nearest the body outward. With $\mathbf R_\mathrm p$ the rotation of the parent joint at the sample (the identity without a parent), a joint sees the Sun direction $\mathbf R_\mathrm p^\mathsf T\hat{\mathbf s}$, with its axis and `track` as in the written pose, and its own rotation is $\mathbf R=\mathbf R_\mathrm p\,\mathbf R(\mathbf a,\theta)$. The normal of the panel is the written one turned by the $\mathbf R$ of the nearest joint. With two axes at right angles to each other and to `track`, and no travel limit, the panel faces the Sun squarely for every Sun direction.

**Shadows with a joint.** The jointed part and everything mounted on it rotate about the axis through that part's origin in the effective configuration. The same angle state drives incidence and shadows. Both the receiving cell faces and the opaque boxes move, so the body can shade a moving panel and the panel can shade cells on the body. Fixed joints use the written angle exactly. For tracking, the shadow geometry uses the nearest 5° grid point, clipped to the travel limits, with no interpolation. Prepared geometry is cached by the resulting joint angles for the run. Incidence still uses the unrounded angle. Joints on one chain are rounded one by one and composed from parent to child. A shadow box ID can occur only once across joint motions in a typed input.

**Joint law per mode.** An input can give a joint a different law for a mode or a case, as a map from a joint ID to a law: `mode_joint_laws` by mode in `power.energy_balance` and `power.sizing`, and `joint_laws` on a case of `power.solar_sunlit`. It replaces the laws of the listed joints, for incidence and shadows alike, and the other joints keep the law of the array. A load case with different modes in sunlight and eclipse uses the laws of its sunlit mode. With no map or an empty one, the input and the results are those of the array's own laws. An ID that is not a joint of the array and a law that its joint cannot hold (such as a fixed angle outside the travel limits) are input errors. In a run of a design, the law in effect in each mode is the configuration's, else the mode's, else the part's ([model.md §7.12](../model.md)), and the map holds the joints whose law in effect differs from the law in the array. The array of `power.energy_balance` and `power.sizing` carries the laws of the mode that sets the attitude of the orbit series, so when that mode replaces a law, the map gives a mode without one the part's law.

**Panel power.** On the bus, in W, with $\ell_i=1$ at BOL and $\nu=1$ here (grazing light and back faces give $f_\mathrm{lit}=0$):

```math
P_i=S\,A_i\,\eta_i\,k_i\,\ell_i\,\eta_\mathrm{bus}\;\max\left(0,\cos\theta_i\right)\,\nu\,f_{\mathrm{lit},i},\qquad \cos\theta_i=\hat{\mathbf n}_i\cdot\hat{\mathbf s}
\tag{6}
```

**Albedo (optional).** With the albedo on, a case that comes from an orbit (a timeline case) adds the sunlight reflected by the central body. The irradiance on a face is the same as the thermal analyses use (`sat_astro::illumination::albedo_irradiance_w_m2`): $S$ as in (4), the albedo $a$, the face's view factor of the body $F_i$ (`body_view_factor`, with the moved normal for a jointed panel) and the cosine of the Sun's zenith angle at the sub-satellite point, $\hat{\mathbf r}\cdot\hat{\mathbf s}$ with $\mathbf r$ the position from the body's centre, clipped at 0 (the night side gives no reflection):

```math
E_{\mathrm{alb},i}=r\,S\,a\,F_i\,\max\left(0,\hat{\mathbf r}\cdot\hat{\mathbf s}\right),\qquad
P_{\mathrm{alb},i}=E_{\mathrm{alb},i}\,A_i\,\eta_i\,k_i\,\ell_i\,\eta_\mathrm{bus}
\tag{6b}
```

The conversion chain is that of equation (6), and $P_i+P_{\mathrm{alb},i}$ is the panel power. $F_i$ already contains the face's cosine to the body, so there is no further incidence factor. For a flat face looking at the centre of the body from a height $h$ with the whole body in front of it, $F=\left(R/(R+h)\right)^2$: at the sub-solar point at 550 km (albedo 0.30) $E=1361\cdot0.30\cdot0.8475=346$ W/m². The factor $\nu$ of the Sun's eclipse is not applied to reflected light (as in the thermal analyses), and part shadows and covers are not applied to it either, because the reflected light is an extended source. A case that gives only a Sun direction has no central body and takes no albedo; with the Sun as the central body the albedo is 0.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `cases[].bol`, `eol` | W | Mean sunlit power of the array, BOL and EOL (with the albedo on, these include the reflected light) |
| `cases[].eol_min`, `eol_max` | W | Smallest and largest sampled sunlit EOL power |
| `cases[].panels[]` | W, rad | Per panel: BOL and EOL mean power, `mean_sun_angle` (to the moved normal for a panel with a joint) |
| `albedo[]` | W | Only with the albedo on: per timeline case (`case`), the part of `bol` and `eol` that is reflected light, and the same per panel (`panels[]`). Direct light is the total minus this part |
| `joint_angles[]` | rad | Per case (`case`) and jointed part (`joint_angles[]`): smallest and largest joint angle over the sunlit samples used. Absent without a joint |
| Other outputs | — | `sunlit_samples` and the `shadowing` statistics (lit fraction per panel, casting parts) |

### Checks and verdicts

No criterion is applied. A zero panel normal, a duplicated panel ID, an efficiency or factor outside 0 to 1, or a negative area is an input error, and so is a joint with a zero axis, a zero or missing `track`, a range with `min >= max`, or a fixed angle outside the range.

With the albedo on, `checks` carries the informational `albedo` note: the albedo and where it came from (written or the body's default), the response factor, and that part shadows and covers are not applied to reflected light.

With a joint in the power input, `checks` carries the informational `joint_pose` note. It describes how the power analysis uses the joint (solar incidence and shadows between parts follow the joint angle) and which calculations use the written pose (thermal internal radiation and the like; the thermal external inputs, including the covered and facing faces, follow the joint too, see [Thermal](thermal.md)); the attitude analyses take the worst case over the joint range instead (see [aocs.md](aocs.md)). `power.orbit_generation`, `power.energy_balance`, `power.sizing` and `power.thrust_balance` carry the same note.

### Worked example

The demo case `NOMINAL` points +X at the Sun. The orbit epoch is 2027-04-01 ($d=0.99904$ au), $\eta=0.295$, the bus conversion is 0.9 and the EOL factor is 0.88.

| Quantity | Equation | Value |
|---|---|---|
| $S=1361/0.99904^2$ | (4) | 1363.63 W/m² |
| `CELL_MOD_1` ($A=0.01509$ m², $k=1$, $\cos\theta=1$): $1363.63\times0.01509\times0.295\times0.9$ | (6) | 5.4632 W BOL (program 5.463227), 4.8076 W EOL |
| `SP_PX` lit fraction ($A=0.0827$ m², $k=0.73$; sensor box 0.03 m × 0.03 m; face $0.226\times0.366=0.082716$ m²) | (5) | $1-0.0009/0.082716=0.989119$ |
| `SP_PX` power: $1363.63\times0.0827\times0.295\times0.73\times0.9\times0.989119$ | (6) | 21.619 W (program 21.619074) |
| Array: four modules and `SP_PX` | (6) | 43.471975 W BOL, 38.255338 W EOL (sampled EOL 38.2520 to 38.2572 W) |
| Nadir-pointing laws (`MISSION`, `DOWNLINK`), mean sunlit BOL | (6), (6a) | 24.66 W (Sun direction turns in the body frame; the sun-tracking joint of `SAP_PY` turns the four cell modules toward the Sun, and the same laws without the joint give 19.30 W). `NOMINAL` and `SAFE` point +X at the Sun, so the joint stays at 0° and they keep 43.47 W |

### Limits

- Shading scales the power linearly with the lit area. There are no partial-cell effects, bypass diodes, mismatch or temperature dependence, and reflected light only through the optional albedo term (off by default).
- The Sun is a point, so part shadows have no penumbra.
- A nearly grazing Sun is sensitive to the 0.999 face match and the $10^{-4}$ m tolerance.
- **Joints.** Each joint has one axis; a two-axis drive is two jointed parts on one mount chain. Each tracking joint of a chain follows the Sun on its own axis, with the pose its parent has at that sample, and does not look for the angles that suit the whole chain best. A joint without `max_rate` is at the angle of its law at every sample. With it, the rate is limited but acceleration is not, the angle at the start of the series is the one of the law, and a change of mode has no transition. Drive power is omitted. For older typed inputs that omit `motion`, the affected boxes use their supplied poses. The thermal external inputs follow the joint too (see [Thermal](thermal.md)); thermal internal radiation and conduction keep the written pose; RCS unloading and the headline mass properties apply a `fixed` angle and keep a tracking joint at the written pose. Interference and cone clearance keep the written pose as their result and add the overlaps and cone intrusions over the joint range (see `structure.interference` and `structure.cone_clearance`). The mass properties add the envelope over the joint range (see `structure.mass_properties`), and the slew time and the disturbance torques of the AOCS analyses take the worst case over that range (see `docs/analyses/aocs.md`).
- **Quantisation error.** On a chain, the errors of its tracking joints add up. The shadow pose of each tracking joint (the thermal direct-solar shadows use the same step) differs from the exact one by at most 2.5°. For a fixed receiving face and a caster which stays entirely on the source side of the face, a corner at radius $R$ moves by at most $2R\sin(1.25°)$. Projection along the rays can stretch that displacement by at most $1/|\hat{\mathbf n}\cdot\hat{\mathbf s}|$. For a strip with one moving edge across a cell of width $w$, the resulting fraction error is at most the projected displacement divided by $w$. For a strip with both edges moving, sum the two edge displacements. For a moving receiver, work in its local frame. If caster vertices move by at most $D$, the unit Sun vector changes by at most $E$, the maximum caster height is $H$, and both incidence cosines are at least $\mu>0$, each projected vertex moves by at most $D/\mu+HE(1/\mu+1/\mu^2)$. This follows by writing the ray projection as the in-plane position minus $h\,\mathbf s_\parallel/s_n$ at height $h$. A receiver rotation adds its chord displacement to $D$ and changes the Sun vector by at most $2\sin(1.25°)$. If the projected hull moves by at most $d$, the area belonging to only one of the two hulls is bounded by the sum of their exterior strips of width $d$, $(L+L')d+2\pi d^2$, where $L$ and $L'$ are their perimeters. Sum that bound over casters and divide by the receiving area to bound the fraction error. Near grazing incidence or when contact or the source-side classification changes, the fraction can change by up to 1.

A flat panel that turns about an axis perpendicular to overhead sunlight casts a strip on the fixed body cell. A 0.5 m plate width rotated into the projection shades half of a 1 m cell.

### Verification and source

`solar/shading_tests.rs` checks the strip, a cell moving out of full body shadow, and the edge-displacement bound against exact evaluation at angles between grid points. `solar/albedo_tests.rs` checks the albedo term against the hand calculation $S\,a\,F$ for a nadir-facing face at the sub-solar point (346.04 W/m², 84.09 W on a 1 m² panel with $\eta=0.3$, $k=0.9$, $\eta_\mathrm{bus}=0.9$), the zero reflection on the night side, the default and the range of the albedo, that a sun-tracking panel gains less than 1 % of its direct generation, and that with the option off (or the response 0) the generation equals the old values and no albedo field is written. `solar.rs` tests one square metre at normal incidence (1 m² × 0.3 × 1361 W/m² = 408.3 W, EOL 326.64 W) and the cosine law at 60°. Sources: [solar_sunlit.rs](../../crates/lib/analysis/src/power/solar_sunlit.rs), [solar.rs](../../crates/lib/analysis/src/power/solar.rs) (panel model).

## power.orbit_generation — Orbital power generation

### What it answers

How much power does the array deliver over an orbit, including eclipse and partial illumination, and how long is the longest eclipse?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Panels, attitude law | Angular radii (7) | Orbit average $\bar P$ (BOL, EOL) | — |
| Orbit, span, beta | Illumination $\nu$ (8), (9) | Energy per orbit $E_\mathrm{orbit}$ | |
| Shadow model, life | Orbit average (10) | Longest eclipse, sunlit fraction | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Array | — | — | Same panel inputs as `power.solar_sunlit`, including the optional albedo (`analysis.power.albedo.*`, equation 6b) | same defaults; albedo off |
| Orbit and span | $T$ | s | The case's orbit, `orbits` | 3 orbits; orbit required |
| Attitude law | — | — | `analysis.aocs.law.<mode>` of the case's mode | required |
| Beta angle | $\beta$ | rad | Case `beta` | orbit as written |
| Shadow model | — | — | Typed input | conical |
| Life | — | — | Typed input | EOL for the main series |

### Equations

The central body blocks sunlight. From the spacecraft the Sun is a disk of angular radius $a$ and the body a disk of angular radius $b$, and the illumination fraction $\nu$ is the part of the Sun disk the body does not cover. This conical model is the default and resolves the penumbra. The typed input also offers a cylindrical shadow ($\nu=0$ inside, 1 outside); the design data always uses the conical one. If the trajectory defines another shadow-casting body, $\nu$ is the smaller of the two factors (the Earth for a Moon orbit, which hides the Sun for hours during a lunar eclipse, and the Moon for an Earth orbit, which hides a part of the Sun for minutes to hours a few times a year; set a case `epoch` inside the eclipse to see it, and `orbit.eclipse_season` lists the eclipses), and a Sun-centred orbit has no shadow. $\nu$ multiplies the incidence in (6), and the part-shadow fraction $f_\mathrm{lit}$ multiplies it again.

![Apparent disks and illumination fraction](../assets/figures/power-eclipse-disks.svg)

*The illumination fraction $\nu$ equals the uncovered fraction of the Sun disk. It is 0 for $c\le b-a$, 1 for $c\ge a+b$, and varies in between.*

**Illumination.** The panel power is (6) with the sampled $\nu$. The angular radii as seen from the spacecraft are

```math
a=\arcsin\frac{R_\odot}{d_\odot},\qquad b=\arcsin\frac{R_\mathrm{b}}{d_\mathrm{b}}
\tag{7}
```

with $R_\odot=6.957\times10^{8}$ m, $R_\mathrm{b}$ the radius of the body (for the Earth $6\,378\,137$ m), and $d_\odot$ and $d_\mathrm{b}$ the distances to the Sun and to the body centre in m. With $c$ the angle between the two directions and $A_\cap$ the overlap area of the disks,

```math
\nu=\begin{cases}
0 & d_\mathrm{b}\le R_\mathrm{b}\ \text{or}\ c\le b-a\\
1-\dfrac{b^{2}}{a^{2}} & c\le a-b\\
1 & c\ge a+b\\
1-\dfrac{A_\cap}{\pi a^{2}} & \text{otherwise}
\end{cases}
\tag{8}
```

The case $c\le a-b$ (annular geometry) occurs only if the body appears smaller than the Sun. The overlap area (Montenbruck and Gill, 2000, section 3.4.2) is

```math
A_\cap=a^{2}\arccos\frac{c^{2}+a^{2}-b^{2}}{2ca}+b^{2}\arccos\frac{c^{2}+b^{2}-a^{2}}{2cb}-\frac12\sqrt{(-c+a+b)(c+a-b)(c-a+b)(c+a+b)}
\tag{9}
```

**Orbit average.** The array power is $P_\mathrm{gen}(t)=\sum_i P_i(t)$, evaluated on the contact-refined grid for BOL and EOL. The orbit average $\bar P$ follows the common ground. With $T$ the period (or the span of an orbit that does not repeat), and $m=1$ for sunlit samples and 0 otherwise,

```math
E_\mathrm{orbit}=\bar P\,T,\qquad
\bar P_\mathrm{sun}=\frac{\int P_\mathrm{gen}\,m\,dt}{\int m\,dt}
\tag{10}
```

The peak is $\max_t P_\mathrm{gen}$ over all samples. Eclipse windows come from $\nu<0.5$, and the longest one, the sunlit fraction of the complete orbits and each panel's share of the average are reported.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `orbit_average`, `orbit_average_bol`, `orbit_average_eol` | W | Orbit-average generation for the chosen life, BOL and EOL |
| `sunlit_average`, `peak` | W | Mean generation over sunlit samples, and maximum over all samples |
| `energy_per_orbit`, `period` | J, s | $\bar P\,T$ for the chosen life, and the period |
| `sunlit_fraction`, `complete_orbits` | 1 | Share of sunlit time and number of complete orbits |
| `max_eclipse_duration`, `eclipses` | s | Longest eclipse and all windows |
| `panels[]` | W, 1 | Orbit average and share per panel |
| `albedo` | W, J | Only with the albedo on: the part of the totals above that is reflected light (`orbit_average`, `energy_per_orbit`, `peak`, and `panels[]` per panel) and the direct part of the orbit average (`direct_orbit_average`). The totals include the reflected light |
| `series` | s, W, 1 | `generation`, `sunlit`, and one `panel:<id>` channel per panel |
| `shadowing` | 1 | Lit-fraction statistics of the panels, when part shadows were applied |
| `joint_angles[]`, series `joint:<part>` | rad, rad/s | Smallest and largest joint angle over all samples, the largest rate between consecutive samples (`peak_rate`), and the time series of the angle, for each jointed part. Absent without a joint |
| `joint_rate` | W, 1, rad, rad/s | Only with a tracking joint that has `max_rate`: the orbit average the same joints would give without the limit (`unlimited_orbit_average`), what the limit costs (`orbit_average_loss`, and `loss_fraction` of that average), and per joint (`by_joint[]`) the limit, the share of time it is behind its law (`lagging_fraction`, eclipse included) and the largest lag over all samples (`max_lag`) |
| `condition` | —, rad | The date (the orbit's epoch) and the beta angle the series was computed for, and whether the case imposed the beta angle (`beta_imposed`) |

### Checks and verdicts

No criterion is applied to the generation. A joint is judged against the requirements that name it (`verify.analysis = "power.orbit_generation"`); without a requirement there is no such check.

| Check | Margin | Not met when |
|---|---|---|
| `joint_angle_min:<part>` | $\min_k\theta_k-\theta_\mathrm{req}$ | the smallest angle is below the `at_least` requirement |
| `joint_angle_max:<part>` | $\theta_\mathrm{req}-\max_k\theta_k$ | the largest angle is above the `at_most` requirement |
| `joint_rate_max:<part>` | $\omega_\mathrm{req}-\max_k\lvert\theta_k-\theta_{k-1}\rvert/(t_k-t_{k-1})$ | the largest rate is above the `at_most` requirement |

The angles and rates are those of all samples, eclipse included. The turn between two samples is the plain difference for a joint with a `range`, and the short way round without one. An excess of up to $10^{-9}$ rad or rad/s counts as met.

The service adds a `span` warning when the span is shorter than one orbit and the averages cover the whole span. With a jointed panel, `checks` carries `joint_pose` (see `power.solar_sunlit`). With the albedo on, `checks` carries `albedo` (see `power.solar_sunlit`). `checks` always carries the information `condition`, which says the date and beta angle the numbers belong to: a run without a case uses the orbit's epoch and the beta angle of the orbit on that date, and a case with a beta angle uses that one. The season (other dates, other beta angles) is not scanned here; `power.sizing` does that.

### Worked example

The default demo case has $\beta=60°$, 15 orbits and step 30 s, with nadir pointing (+Z at nadir). The orbit has $a=6\,928\,137$ m, so $h=550$ km and $T=5738.9928$ s.

| Quantity | Equation | Value |
|---|---|---|
| Cylindrical eclipse fraction: $\arccos(2.7052\times10^{6}/3.4641\times10^{6})/\pi$, with $\sqrt{h^2+2R_Eh}=2.7052\times10^{6}$ m and $a\cos\beta=3.4641\times10^{6}$ m | — | $\arccos(0.78095)/\pi=0.21474$, so $0.21474\times5738.99=1232$ s |
| Longest sampled eclipse | (8) | 1240.04 s at the conical shadow’s 0.5 illumination threshold. The cylindrical estimate holds the Sun fixed. |
| Orbit average | (10) | 27.7820316 W EOL, 31.5705 BOL (ratio 0.88, the common EOL factor) |
| $E_\mathrm{orbit}=27.7820316\times5738.992815$ | (10) | 159 440.88 J (equals `energy_per_orbit`) |
| Sunlit fraction, sunlit mean, peak | (10) | 0.78441, 35.375 W, 36.856 W |

With `analysis.power.albedo.enabled = true` (a scratch copy of the demo; the albedo is the Earth's 0.30 and the response 1) the orbit average becomes 28.5420 W EOL: 27.7820 W direct (unchanged) plus 0.7600 W of reflected light (+2.7 %), `energy_per_orbit` 163 802 J of which 4 361.5 J is reflected, and the peak 38.708 W. The reflected light is spread over the body-mounted panels (0.2364 W each on `SP_MX` and `SP_PX`, 0.0946 W each on `SP_MY` and `SP_PY`); the four cell modules on the tracked paddle receive 0.0245 W each, 0.7 % of their 3.5 W.

The demo's `SAP_PY` has a sun-tracking joint (axis $+Y$, `track` $+X$, range ±90°). Over this orbit it turns between −30.1° and +30.1° (`joint_angles`), at most 0.0363 deg/s between samples (`peak_rate`), which raises the orbit average from 27.0532 W (the same design without the joint) to 27.7820 W, +2.7 %. The four cell modules gain 4 % to 6 % (3.264 W to between 3.386 W and 3.471 W; `CELL_MOD_1` gains least because of a shadow). The body panel `SP_PX` loses 0.12 W because the turned paddle now shades it, and `SP_PY`, which the paddle shaded, gains 0.10 W (`shadowing`).

**Tracked paddle (hand calculation of the joint test).** A nadir-pointing spacecraft (+Z at nadir, +X along the velocity) in a circular orbit has +Y along the orbit normal, and the Sun's body-frame component along Y is constant over an orbit, $\hat{\mathbf s}\cdot\hat{\mathbf y}=-\sin\beta$; the rest turns once per orbit in the orbit plane. A panel facing the zenith ($-Z$) on a `sun_tracking` joint with axis $+Y$ and `track` $-Z$ turns its normal onto the in-plane component of the Sun, so in sunlight $\cos\theta_i=\cos\beta$ at every sample (6a). At $\beta=0$ the sunlit average is $\Phi A\eta=1361\times1\times0.3=408.3$ W (program 408.29999980 W: over the two orbits of the test the Sun stays within $0.0031°$ of the plane, which lowers the value by $\cos0.0031°$); at $\beta=30°$ it is $408.3\cos30°=353.6$ W (checked sample by sample against $\sqrt{1-(\hat{\mathbf s}\cdot\hat{\mathbf y})^2}$). The same panel fixed on the zenith has $\cos\theta=\max(0,\cos\psi)$, with $\psi$ the angle between the zenith and the Sun, which is in the orbit plane at $\beta=0$. The cylindrical shadow has half-width $\varepsilon=\arcsin(R_E/r)$ centred on $\psi=\pi$, so the sunlit arc is $|\psi|<\pi-\varepsilon$, and $\int_{-\pi/2}^{\pi/2}\cos\psi\,d\psi=2$ gives the sunlit average $\Phi A\eta/(\pi-\varepsilon)=408.3/(\pi-1.18715)=208.9$ W (the test compares the trapezoidal time mean with this value). Tracking is worth $\pi-\varepsilon=1.954$ times the fixed panel here.

### Limits

- Eclipse contacts are refined geometrically. The sampled generation peak and the resolution of attitude changes still depend on sample spacing.
- There is no atmosphere and no Earth shine on the panels, and the albedo is **off by default** (`analysis.power.albedo.enabled`): with it off the panels receive direct sunlight only, which underestimates generation (the safe side). The size of what is left out, for the 550 km orbit of the demo ($F_{\mathrm{body}}=0.8475$ for a nadir-facing face, albedo 0.30, $\beta=0°$): a face looking at the Earth would receive $1361\cdot0.30\cdot0.8475=346$ W/m² at the sub-solar point (25 % of the direct flux) and about 110 W/m² averaged over the orbit (8 % of 1361 W/m²). A panel that points at the Sun gets almost none: its view of the Earth only opens when the Sun is more than about 23° from the sub-satellite point, with a small view factor, and the orbit mean is about 3.5 W/m² (0.26 % of 1361 W/m²; 5.6 W/m² averaged over the sunlit part, at most 18 W/m²). For tracked or sun-pointing arrays the gain is a fraction of a percent, and it grows only for fixed, Earth-facing cells.
- **Albedo term (on request).** It uses the albedo and view-factor rule of the thermal analyses (one function, `sat_astro::illumination::albedo_irradiance_w_m2`), the central body's default albedo unless `analysis.power.albedo.value` is written (the thermal cases' albedo is not read), and a response factor for reflected light that defaults to 1: the reflected spectrum differs from sunlight (the Earth's is redder), but no typical value is built in, so write `analysis.power.albedo.response` if you know it. The view factor is that of a one-sided diffuse face, so a two-sided panel needs both faces as panels. Part shadows and covers are **not** applied to reflected light (it is an extended source, so a box blocks only a part of the view; the direct light keeps its shadows), and the Sun's eclipse factor is not applied either (as in the thermal analyses; behind the body the sub-satellite cosine is 0 or less). The body is a sphere with uniform albedo, there is no phase dependence, and a case that gives only a Sun direction has no central body and takes none.
- When the span is shorter than one orbit, `energy_per_orbit` extrapolates the mean of the span to one period.
- Joints: see the limits of `power.solar_sunlit`. The joint angle is reported over all samples, including eclipse. The rate is the mean between two samples. A joint without `max_rate` jumps when it goes back from one end of its range to the other or when its law changes the side it turns to, and the rate of such a jump depends on the sample spacing: write `max_rate` to judge the rate of a real drive. Only joints that move a solar panel or a shadow box are judged, so a requirement on a joint that moves only a sensor stays "not verified".

### Verification and source

`orbit_generation.rs` checks a synthetic profile by hand and a sun-pointing low Earth orbit against the cylindrical eclipse fraction within 1 % (`sun_pointing_leo_against_cylindrical_eclipse_formula`). `crates/lib/astro/src/shadow.rs` tests both shadow models. Sources: [orbit_generation.rs](../../crates/lib/analysis/src/power/orbit_generation.rs), [shadow.rs](../../crates/lib/astro/src/shadow.rs), [orbit.rs](../../crates/lib/analysis/src/spec/orbit.rs) (averages).

## power.energy_balance — Energy balance and DoD

### What it answers

Does the battery stay within its allowed depth of discharge (DoD), and does each orbit return at least the energy it takes out, for each operating mode and for the planned mode sequence?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Generation, mode loads | Net power and rate (11) | State of charge $s_k$, $D_\mathrm{max}$ | `dod` |
| Battery $C$, $\eta$, $s_0$ | Stored energy (12) | Energy margin $M$ | `energy_balance` |
| Allowed DoD $D_\mathrm{lim}$ | Margin per orbit (13) | Peak charge and discharge power | `depleted` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Generation, load | $P_\mathrm{gen},P_\mathrm{load}$ | W | `power.orbit_generation` (EOL) for the mode's law; `power.mode_load` (sunlit, eclipse) with growth | as there |
| Capacity, voltage | $C,V$ | J, V | `battery` `capacity` times `count` (parts add), `voltage` | required |
| Efficiencies, initial state of charge | $\eta_\mathrm{ch},\eta_\mathrm{dis},s_0$ | 1 (shown as %) | `charge_efficiency`, `discharge_efficiency`, `analysis.power.initial_soc` | 1 |
| Eclipse load threshold | $\nu_\mathrm{load}$ | 1 | `analysis.power.eclipse_load_threshold`, 0 to 1 | 0.5 |
| Allowed DoD | $D_\mathrm{lim}$ | 1 (shown as %) | Requirement `at_most` verified by `power.energy_balance` / `dod` | required |
| Charge power limit | $P_\mathrm{lim}$ | W | Typed input `max_charge_power` | no limit |

Other inputs: `analysis.power.base_mode` (else the first mode of the sequence), `analysis.power.active_sequence`, `[[sequence]]` and `[sequences.<name>]` (with `anchor`), mode `max_duration`, `when` and `start`, and the typed `load_growth` (growth included by default). An `active_sequence` that names no sequence is a missing input, not an empty sequence. A case that names a mode which does not exist is a missing input for every analysis, not a case without a mode. With a case that selects a mode, the attitude laws are read only for that mode, the modes of the sequence and the base mode, so an incomplete law of an unrelated mode does not stop the analysis. A `charge_efficiency` or `discharge_efficiency` that is written but cannot be read is a missing input naming the battery, not the default of 1.

### Equations

The batteries form one lumped battery: capacities and charge limits add, and the other values come from the first battery (`battery_mismatch` warning if they differ). The energy stays between 0 and $C$ (surplus goes to a shunt, a deficit at zero energy is unserved). The load is the mode's mean sunlit load where $\nu\ge\nu_\mathrm{load}$, and its eclipse load elsewhere: with 0 the eclipse load runs in the umbra only, with 1 from the first contact of the penumbra ($\nu_\mathrm{load}$ is compared after limiting it to $10^{-5}$ to $1-10^{-5}$, because $\nu$ carries rounding error at the contacts). Samples are added on both sides of the switch. The threshold moves only the load and the averages taken while the sunlit load runs; the eclipse windows, the sunlit fraction, the DoD per eclipse, mode timing anchored to an eclipse and every other analysis keep $\nu=0.5$. The time-series calculation of `power.sizing` uses the same threshold; its closed-form estimate does not.

**Net power and rate.** $p$ is the net bus power in W and $\dot E$ the rate of change of the stored energy in W:

```math
p=P_\mathrm{gen}-P_\mathrm{load},\qquad
\dot E=\begin{cases}
\eta_\mathrm{ch}\,\min(p,\,P_\mathrm{lim}) & p>0\\[2pt]
p/\eta_\mathrm{dis} & p\le0
\end{cases}
\tag{11}
```

![Stored-energy rate against net bus power](../assets/figures/power-battery-rate.svg)

*The stored-energy rate is piecewise linear in the net power. The kink at zero carries both efficiencies.*

**Stored energy.** The net power is interpolated linearly between samples. Integration accounts for crossings at zero and at the charge limit. Each monotonic energy segment is clamped to the battery limits, and the minimum state of charge and depletion include what happens between samples. Let $k$ index these integration segments and $\Delta E_k$ be the unclipped increment:

```math
E_0=s_0C,\qquad E_{k+1}=\operatorname{clamp}\left(E_k+\Delta E_k,\,0,\,C\right),\qquad s_k=\frac{E_k}{C},\qquad D_\mathrm{max}=1-\min\left(1,\ \min_k s_k\right)
\tag{12}
```

![State of charge over one orbit](../assets/figures/power-soc.svg)

*The battery is full in sunlight, discharges at a constant rate through eclipse, and recharges after it. The maximum DoD is measured from the full level to the lowest state of charge.*

**Energy margin.** For a complete orbit $j$ spanning samples $a_j$ to $b_j$, the unclipped increments of the sample intervals $G_i$ (the sum of $\Delta E_k$ over the integration segments inside sample interval $i$, so a zero crossing inside the interval is included) are summed and scaled to one period $T$. $M$ does not depend on the capacity and includes the battery efficiencies:

```math
M_j=\frac{T}{t_{b_j}-t_{a_j}}\sum_{i=a_j}^{b_j-1}G_i,\qquad G_i=\sum_{k\,\in\,\text{interval }i}\Delta E_k,\qquad M=\min_j M_j
\tag{13}
```

**Operations.** The case fields describe the continuous run (the mode runs for the whole span), and the verdicts use the operation named in `evaluation`. A duration-limited mode (`max_duration`) runs once for that time on top of the base mode, from the worst of the sampled starts (restricted by `start` and `when`), and its DoD uses the lowest state of charge from that start onward (`max_dod_from_start`). Its one-orbit energy comparison starts at the beginning of the step containing the rise into the operation. A sequence repeats its mode intervals from an origin (the span start, or an eclipse entry or exit plus the anchor offset). Only starts whose full duration fits inside the span are eligible. If none fit, `by_max_duration` is absent, `duration_unavailable` holds the reason, the `dod` and `energy_balance` checks warn, and the KPIs leave that case out (they never substitute the continuous figures). At each sequence sample, the selected mode supplies the attitude law for total and per-panel generation and joint angles.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `cases[]`, `sequence`, `by_max_duration` | — | Continuous, sequence and duration-limited evaluations |
| `min_soc`, `final_soc`, `max_dod`, `max_eclipse_dod` | 1 | Lowest and final state of charge, $D_\mathrm{max}$, largest SOC drop in one eclipse |
| `energy_margin_per_orbit` | J | $M$ |
| `joint_angles[]`, series `joint:<part>` | rad, rad/s | For a jointed panel: the joint angle range and the largest rate between consecutive samples (`peak_rate`) over the samples of the `timeline.attitude` law, and its series (also in each case's series). Absent without a joint |
| `condition` | —, rad | The date (the orbit's epoch) and the beta angle the balance was computed for, and whether the case imposed the beta angle (`beta_imposed`) |
| `orbit_average_albedo` | W | Only with the albedo on: the part of `orbit_average_generation` that is reflected light. The generation of every case includes the reflected light, so the balance follows (see `power.solar_sunlit`) |
| Other outputs | — | Orbit averages (`orbit_average_generation`, `orbit_average_load`, `orbit_average_balance`), peak charge and discharge power and current, `orbits[]`, and `series` (`generation`, `load`, `soc`, `charge_power`, `discharge_power`, `shunt_power`) |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `dod` | $D_\mathrm{lim}/D_\mathrm{max}-1$ (at least 0 within tolerance) | $D_\mathrm{max}>D_\mathrm{lim}+10^{-12}$ | — |
| `energy_balance` | $M$ in J | $M<0$ | no complete orbit in the span |
| `depleted` | — | battery empty with negative net power, including between samples | — |

The analyzed Power mode view displays the energy balance's top-level checks, including `battery_mismatch` when present, once for the whole view. Per-mode verdicts use checks scoped to the mode.

The warnings `battery_mismatch`, `sequence_anchor` and `timing` can also appear. A sequence segment shorter than the sample step can be missed and triggers a `sequence_resolution` warning. The information `condition` is always present: it names the date and beta angle of the run (the orbit's epoch and the orbit's beta angle when no case is chosen, or the case's beta angle), because one date and one beta angle are evaluated and the season is not scanned. `power.sizing` evaluates several season days.

### Worked example

The demo battery has $C=162\,000$ J, $s_0=0.90$, $\eta_\mathrm{ch}=0.95$, $\eta_\mathrm{dis}=0.97$ and $D_\mathrm{lim}=0.30$. The first 918.37 s of the unmodified orbit are in eclipse. The longest eclipse is 2080.94 s. `NOMINAL` loads 8.58985 W in sunlight and eclipse and generates 38.253 W in sunlight.

| Quantity | Equation | Value |
|---|---|---|
| Eclipse step $\Delta E=-8.58985\times30/0.97$; a 30 s sunlit interval $0.95\times(38.2533-8.58985)\times30$ | (11) | $-265.665$ J; 845.41 J (fully lit or fully dark approximation) |
| Treating the initial eclipse as full umbra gives $E=0.90\times162\,000-8.58985\times918.37/0.97$ | (12) | $s\simeq0.84980$ (the penumbra supplies some power, so `min_soc` is 0.8499726) |
| $D_\mathrm{max}=1-0.8499726$ | (12) | 0.1500274, below 0.30; `dod` margin $0.30/0.1500274-1=0.99963$ |
| Largest drop in one eclipse (2080.94 s): $8.58985\times2080.94/0.97/162\,000$ | (12) | 0.11375 (`max_eclipse_dod` 0.11340: penumbra edges deliver a little power) |
| Minimum energy margin per orbit | (13) | $M=84\,851.76$ J, check passes |
| `DOWNLINK` (18.72275 W, nadir pointing), duration-limited on `NOMINAL` (`max_duration` 15 min), worst start | (12), (13) | $\min s=0.8285179$, $D_\mathrm{max}=0.1715$, $M=75\,221.6$ J, passes |

The continuous `DOWNLINK` trace empties the battery, so the verdict uses the duration-limited run.

### Limits

- The model is a lumped energy store with no cell dynamics, temperature effect, capacity fade or converter losses beyond the constant efficiencies.
- A jointed panel's generation uses the moved normal at every sample (`power.solar_sunlit`, equation 6a), in every attitude law the balance evaluates and with the joint law in effect in the mode that runs (a law of the configuration wins over the mode's), and the output carries `joint_pose`. Shadows use the corresponding joint pose.
- Eclipse entry and exit use refined contacts. Duration-limited runs choose candidate starts at sample times and split integration at the start and end of the operation.
- Duty fractions are averaged, so a short high-power burst inside a mode is not seen. A constant load supplied directly to the analysis must be finite and non-negative.

### Verification and source

`battery.rs` checks a constant discharge (9.5 W for 600 s from a full battery removes 6000 J through $\eta_\mathrm{dis}=0.95$) and a linear ramp. Sources: [energy_balance.rs](../../crates/lib/analysis/src/power/energy_balance.rs), [battery.rs](../../crates/lib/analysis/src/power/battery.rs) (lumped battery, piecewise-linear power integration).

## power.sizing — Power sizing

### What it answers

How large must the solar array and the battery be to support all operating modes at the worst day of the mission? The analysis gives a closed-form estimate in the style of the SMAD textbook (Space Mission Analysis and Design) at the longest eclipse, and a time-series estimate that uses the energy balance on a few candidate days of the season (the longest eclipse, the extremes of the beta angle and the longest eclipse that involves a body other than the central one). The array is sized by the day that needs the most area and the battery by the day that needs the most energy; the verdicts prefer the time-series estimate.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Season candidate days, orbit | Generation per area (14) | Required area $A_\mathrm{req}$ | `sap_margin` |
| Loads, efficiencies | SMAD requirement (15) | Required capacity $C_\mathrm{req}$ | `battery_margin` |
| Panels, battery, life | Time-series branch (13) | Margins (design over required) | `time_series` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Orbit, mission life, season step | $T$, $y$ | s, yr, s | Orbit; requirement `at_least` with `input = "mission_duration"`; `conditions.orbit.eclipse_season.step` | duration required; 1 d |
| Panels, batteries, modes, laws | — | — | As in the preceding analyses | same rules |
| Sunlit, eclipse, battery efficiency | $X_\mathrm{d},X_\mathrm{e},X_\mathrm{bat}$ | 1 (shown as %) | `analysis.power.sizing.sunlit_efficiency`, `eclipse_efficiency`, `battery_efficiency` | `conversion_efficiency` else 0.8; 0.6; first battery's discharge efficiency |
| Yearly, inherent degradation | $a_\mathrm{yr},k_\mathrm{inh}$ | 1/yr, 1 | `analysis.power.sizing.annual_degradation`, `inherent_degradation` | 0, 1 |
| Battery strings | $N_\mathrm{bat}$ | 1 | `analysis.power.sizing.battery_strings` | 1 |
| Sun distance | $d$ | m | `analysis.power.sizing.sun_distance` | 1 au for Earth and Moon; else the largest in the mission |

Other inputs: `analysis.power.sizing.bus_voltage` with the panel attributes `cell_voltage` and `cell_current` gives cell counts. A case with a `mode` sizes that mode only, otherwise every mode (and the sequence, in the time-series branch). A cell value that is written but cannot be read is a missing input naming the panel.

### Equations

`orbit.eclipse_season` measures the eclipse (umbra plus penumbra of the central body, Sun fixed over an orbit) on each sampled day. Its longest gives the SMAD branch's $t_\mathrm{e}$ (and the sunlit time $t_\mathrm{d}=T-t_\mathrm{e}$). Both branches use the grown mode loads $P_\mathrm{d}$ (sunlight) and $P_\mathrm{e}$ (eclipse). The life $y$ is the mission duration in Julian years.

**Generation per area.** With $k_\mathrm{life}=(1-a_\mathrm{yr})^{y}\,k_\mathrm{inh}$, the normal-incidence EOL panel power $P_\mathrm{ref}$ (before bus conversion, at the sizing irradiance), the panel area $A_\mathrm{des}$ and the incidence factor $k_\mathrm{inc}$ (the mode's sunlit average generation over $P_\mathrm{ref}$):

```math
\rho=\frac{P_\mathrm{ref}}{A_\mathrm{des}}\,k_\mathrm{life}\,k_\mathrm{inc}
\tag{14}
```

**SMAD branch.** Generation and loads are constant, the battery supplies the eclipse load through $X_\mathrm{e}$ and $X_\mathrm{bat}$, and the bus conversion is replaced by $X_\mathrm{d}$. The required generation, area and total battery capacity are

```math
P_\mathrm{req}=\frac{P_\mathrm{e}t_\mathrm{e}/X_\mathrm{e}+P_\mathrm{d}t_\mathrm{d}/X_\mathrm{d}}{t_\mathrm{d}},\qquad
A_\mathrm{req}=\frac{P_\mathrm{req}}{\rho},\qquad
C_\mathrm{req}=\frac{P_\mathrm{e}t_\mathrm{e}}{D_\mathrm{lim}\,X_\mathrm{bat}}
\tag{15}
```

The governing modes have the largest value (`area_mode`, `capacity_mode`).

**Season candidate days.** A fixed panel does not generate the same on every day, and the longest eclipse is not always the worst day, so the time-series branch runs on each candidate day of the season (`EclipseSeasonOutput::candidates`, the single home of the choice). A day that fits several descriptions is one candidate with all its kinds.

| Kind | Day | Why |
|---|---|---|
| `longest_eclipse` | Longest central-body eclipse (always the first candidate) | Most energy through the battery |
| `beta_max`, `beta_min` | Largest and smallest signed beta angle | A body-mounted panel sees the Sun differently on the two sides of the orbit plane, so the two ends are looked at separately |
| `beta_abs_min` | Smallest $\lvert\beta\rvert$ | The Sun is near the orbit plane (the largest $\lvert\beta\rvert$ is one of the two signed ends) |
| `parent_eclipse` | Longest eclipse that involves a body other than the central one (the Earth's shadow for a Moon orbiter, the Moon's for an Earth orbiter), when `parent_shadow` finds one | Around the Moon it lasts hours and sets the battery; around the Earth it can join an eclipse by the Earth and lengthen it |

**Time-series branch.** For each candidate day, the energy balance (13) runs at that date and beta angle (the orbit's epoch and beta angle are replaced, except for the `parent_eclipse` candidate, which follows the season's own orbit and adds the eclipse to the span; the span, step, shadow model and the attitude laws are kept) with each mode's own attitude law (`analysis.aocs.law`) and joint laws, part shadows, finite-duration operations and the sequence: the same input as `power.energy_balance`, built by the same projection. Generation is scaled by the ratio of a trial area to the design area. On a sample day the required area of an operation is the smallest area whose energy margin $M$ is at least 0, found by bisection with a probe battery that cannot empty; the required area is the largest over the operations and over the sample-day candidates. At that area, each candidate's required capacity follows in closed form from the unclipped energy increments (see [series.rs](../../crates/lib/analysis/src/power/sizing/series.rs) and `required_capacity` in `battery.rs`) and the required capacity is the largest over the candidates and operations. For a duration-limited mode, the required capacity is the largest value calculated across all eligible starts. For the `parent_eclipse` candidate the eligible starts also include every run that overlaps the eclipse or the orbit on either side of it. The time-series capacity calculation has no solution if the initial DoD exceeds the limit. Area and capacity can come from different days. If this branch cannot judge, the verdict uses SMAD with a `time_series` warning.

The candidate for an eclipse by another body does not size the array: the eclipse spans several orbits or happens a few times a year, so there is no repeating per-orbit balance to close, and the array is sized by the other days (the recharge after the eclipse is covered by that balance). It sizes the battery only. Its time series runs the configured span (at least one orbit) before the eclipse begins, so the battery has settled from its initial state of charge as it has on the other days, and then the eclipse and one orbit after it, rounded up to whole orbits. If the orbit of that moment came into effect later than that (the season's epoch or the end of a maneuver), the series starts there, and the initial state of charge can then weigh on the result. The series is never shorter than the configured span. The series follows the season's own orbit from that time on, so the spacecraft is where the season analysis found it in the shadow. The series keeps that orbit to its end, so a maneuver during the eclipse is not followed. The beta angle shown is that of the nearest sampled day.

The cell counts are $\lceil V_\mathrm{bus}/V_\mathrm{cell}\rceil$ in series and $\lceil I_\mathrm{req}/(I_\mathrm{cell}\,k_\mathrm{EOL}\,k_\mathrm{life}\,k_\mathrm{inc})\rceil$ in parallel, with $I_\mathrm{req}=P_\mathrm{req}/V_\mathrm{bus}$.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `required_area`, `required_capacity`, `required_capacity_per_string` | m², J, J | Required sizes |
| `design_area`, `design_capacity` | m², J | Installed sizes |
| `sap_margin`, `battery_margin` | 1 | Design over required, minus 1 |
| `area_mode`, `capacity_mode`, `basis` | — | Governing operations and basis (`time_series` or `smad`) |
| `time_series.candidates[]` | m², J, s, rad | The evaluated season days: `kinds`, `epoch`, `beta`, `eclipse_length`, the `span` of the series, the day's `required_area` (absent for a day that does not size the array) and `required_capacity` with the operations that set them, and `governs_area` / `governs_capacity` for the day that sets the array and the battery. `time_series.epoch` and `beta` are the day that sets the area |
| Other outputs | — | `smad`, `time_series`, `modes[]`, `sunlit_duration`, `eclipse_duration`, `longest`, `used`, `strings`, `shadowed` (see `fune analyze power.sizing --json`) |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `sap_margin`, `battery_margin` | design over required minus 1 | negative | — |
| `mode_checks` | the same, per mode | negative | — |
| `time_series` | — | — | the SMAD values are used |
| `condition` | — | — | (information) the day that sets the array and the day that sets the battery, with date, kind, eclipse duration and beta angle |

Zero or more passes, and a required value of 0 passes. In the user interface the KPIs are called `Solar Cells margin` and `Battery margin`.

### Worked example

The mission is one year. The longest eclipse is on 2027-06-02 at $\beta=0.2817$ rad: $t_\mathrm{e}=2099.02+17.59\simeq2116.62$ s and $t_\mathrm{d}=5738.9928-2116.62=3622.3778$ s. The sunlit efficiency is 0.9, $X_\mathrm{e}=0.6$, $X_\mathrm{bat}=0.97$ and $D_\mathrm{lim}=0.30$. The `DOWNLINK` load is 18.72275 W in both periods.

| Quantity | Equation | Value |
|---|---|---|
| $P_\mathrm{req}=\dfrac{18.72275\times2116.62/0.6+18.72275\times3622.3778/0.9}{3622.3778}$ | (15) | 39.036 W |
| $C_\mathrm{req}=18.72275\times2116.62/(0.30\times0.97)$ | (15) | 136 181.6 J |
| $P_\mathrm{ref}=1361\times0.295\times0.88\times0.229414=81.056$ W (0.229414 m² is the sum of $A_ik_i$); $\rho=81.056/0.29896\times0.296118$ ($A_\mathrm{des}=0.29896$ m², $k_\mathrm{inc}=0.296118$, which includes the tracking paddle) | (14) | 80.286 W/m² |
| $A_\mathrm{req}=39.036/80.286$ | (15) | 0.4862 m² (program `smad`: 0.48622 m², 136 181.63 J) |
| Time-series branch, same mode, longest-eclipse day (2027-06-02, also the smallest $\beta$ and $\lvert\beta\rvert$) | (13) | 0.1552388 m² and 96 584.47 J |
| The same mode, the day of the largest $\beta$ (2028-02-10, $\beta=0.4540$ rad, eclipse 2061.3 s) | (13) | 0.1373141 m² and 91 779.67 J |
| The day of the longest eclipse involving the Moon's shadow (2027-08-02, $\beta=0.3343$ rad, eclipse 2102.8 s) | (13) | 94 948.56 J; it does not size the array |
| Margins on the `time_series` basis (installed 0.29896 m², 162 000 J) | — | +0.926 for the area, +0.677 for the capacity |

The `DOWNLINK` mode points to the nadir and the demo panels are body-mounted, so most of the panel area looks along the orbit normal and more beta angle means more generation and a shorter eclipse: the longest-eclipse day needs the most area and the most energy, and sets both. On 2027-08-02 the Moon's shadow takes generation away in sunlight, but the eclipse by the Earth is shorter than on the longest-eclipse day, and the battery needs slightly less. A panel that faces the zenith generates $\propto\cos\beta$ on every day, and then the day of the largest $\lvert\beta\rvert$ sets the array (the test `the_day_of_the_largest_beta_sizes_a_zenith_panel`).

With the SMAD values the area margin would be −0.385, because SMAD assumes a round trip of $X_\mathrm{e}=0.6$ (against $0.95\times0.97$ in the battery model) and adds the eclipse energy to the array requirement.

### Limits

- The candidate days are taken from the sampled mission days (the step is `conditions.orbit.eclipse_season.step`, 1 day by default), with the Sun fixed within an orbit; a day between samples is not looked at. The day that is worst for the panel layout is not always one of the extremes of the beta angle (a panel whose generation is not monotonic in $\beta$); only the listed days are evaluated. An orbit around the Sun cannot be sized.
- The candidate for an eclipse by another body is the longest one that `orbit.eclipse_season` finds; the battery is not sized for the other (shorter, possibly deeper) ones, and the array is not sized for any of them.
- The time-series branch needs a span of at least one orbit and scales every panel by the same ratio.
- The SMAD branch uses one sunlit mean, so it cannot see a power deficit within sunlight (fixed panels in nadir pointing, for example).
- With the albedo on (`analysis.power.albedo`), the time-series branch includes the reflected light in the generation (the required area is for direct plus reflected light), while the SMAD branch uses the normal-incidence power of the panels and does not see it.
- With a jointed panel the time-series branch uses the moved normal (`power.solar_sunlit`, equation 6a), and `checks` carries `joint_pose`. The SMAD branch uses the normal-incidence power of all panels and does not see the joint.

### Verification and source

`sizing/tests.rs` checks the SMAD formulas by hand (`smad_by_hand`), and `sizing/tests/series.rs` that a sized design passes the forward energy balance (`sized_design_passes_every_judged_operation`), and `sizing/tests/season.rs` the candidate days: the largest-beta day for a zenith panel (hand-checked $\bar P=F\eta\cos\beta/\pi$), the Earth's shadow on a Moon orbit for the battery (bounded by the time in the Earth's umbra and the whole eclipse) and the per-mode attitude laws. Sources: [sizing.rs](../../crates/lib/analysis/src/power/sizing.rs), [calculate.rs](../../crates/lib/analysis/src/power/sizing/calculate.rs).

## power.thrust_balance — Energy balance while thrusting

### What it answers

Can the battery sustain the electrical load of a maneuver that fires over many orbits, such as a low-thrust orbit raise?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Firing mode, base mode | Duty weighting (16) | Balance per maneuver | `dod` |
| Duty, sunlit-only flag | Energy balance (11) to (13) | Approximation note | `energy_balance` |
| Battery, generation | | | `depleted` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Firing mode | — | — | `maneuvers/<ID>.toml`: `method = "propagated"` and `constraints.mode` | at least one such maneuver |
| Sunlit-only flag | — | — | `constraints.sunlit_only` | false |
| Duty | $u$ | 1 | `constraints.duty` | 1 |
| Base mode | — | — | `analysis.power.base_mode`, else the first mode of the active sequence | needed when sunlit-only or $u<1$ |
| Battery, generation, loads | — | — | As in `power.energy_balance` | same rules |

### Equations

The analysis maps each maneuver to a load pattern and runs the energy balance (11) to (13) on it. It does not propagate the maneuver or the thruster. The firing mode supplies the load during firing and the base mode the load when the thruster rests.

- Continuous, unrestricted firing ($u=1$, not sunlit-only): the firing mode runs at all times.
- Sunlit-only firing: the firing mode runs in sunlight and the base mode's eclipse load applies in eclipse. For $u<1$ the firing mode is still applied at full duty in sunlight (conservative, note `duty_as_full_sunlit`).
- Unrestricted firing with $u<1$ averages firing and resting load and generation at each sample (note `duty_averaged`). The firing share contributes to the eclipse load.

Continuous and sunlit-only firing use the firing mode's attitude law for generation. Unrestricted partial duty computes generation under each mode's own attitude law. A mode without an override uses the top-level law. For either load or generation $P$ in watts, each partial-duty sample uses

```math
P(t)=u\,P_\mathrm{on}(t)+(1-u)\,P_\mathrm{base}(t)
\tag{16}
```

A duty outside $0<u\le1$ is rejected, and a missing base mode (when needed) is an input error.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `thrusts[].maneuver`, `mode`, `base_mode` | — | Maneuver, firing mode and rest mode |
| `thrusts[].sunlit_only`, `duty`, `note` | 1 | Inputs used and the approximation applied |
| `thrusts[].balance` | W, J, 1 | A complete energy-balance case: loads, margin, state of charge, checks, series |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `dod`, `energy_balance`, `depleted` | as in the energy balance | as in the energy balance | as in the energy balance |

The pattern is evaluated as a continuous run over the span. The notes `duty_as_full_sunlit` and `duty_averaged` state which approximation was applied.

### Worked example

A 2 W base mode and a 32 W firing mode at an unrestricted duty of $u=0.1$ give an eclipse load of $0.1\times32+0.9\times2=5$ W by (16). With a 100 Wh battery and discharge efficiency of 0.95, a 2,000 s eclipse with zero generation adds $5\times2000/(0.95\times360000)\approx2.92\%$ depth of discharge.

### Limits

- This electrical proxy does not propagate the maneuver and does not follow individual pulses.
- With sunlit-only firing a duty below 1 is treated as full duty in sunlight, which overstates the load. Unrestricted partial duty represents firing spread over the orbit. It gives no bound on discharge under a clustered firing schedule. The averaged result omits joint angle channels because it has no single joint angle at each sample.
- The load pattern is the same in every orbit, so a gradual change of orbit during the burn is not seen.
- Jointed panels follow the balance's generation (`power.solar_sunlit`, equation 6a); the output `checks` carries `joint_pose`.
- With the albedo on (`analysis.power.albedo`), the balance's generation includes the reflected light (equation 6b), and the output `checks` carries `albedo`.

### Verification and source

`thrust_balance/tests.rs` checks the sunlight restriction, compares the duty-weighted eclipse load with a hand calculation, and verifies generation under the firing mode’s attitude law. Sources: [thrust_balance.rs](../../crates/lib/analysis/src/power/thrust_balance.rs), [thrust.rs](../../crates/app/projection/src/power/thrust.rs).

## power.joint_drive — Joint drive time and life

### What it answers

How long does the drive of a tracking joint (one that follows the Sun or a ground station) run in each mode, does the mode give it enough drive power, and does the drive last for the mission?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Joint, orbit, attitude law | Travel (17) | Turns per day | |
| Drive rate limit, mode states | Drive time (18) | Drive time needed and written, mean drive power | `joint_drive_time` |
| Mission duration, rated turns | Mission turns (19) | Turns over the mission, margin | `joint_life` |

### How the drive power is written

The drive is a part with states, like any other device. The part that has the `[joint]` carries the power of the state `driving` (and of `hold`, if holding the angle takes power), and each mode says what fraction of the time the drive runs:

```toml
# parts/SADA.toml: the part with [joint]; the paddle is mounted on it
kind = "joint_drive"

[attr]
rated_revolutions = 30000

[attr.power]
hold    = { value = 0.5, unit = "W" }
driving = { value = 4.0, unit = "W" }

# modes/MISSION.toml
[states]
SADA = { state = "hold", duty = { driving = 0.1 } }
```

The built-in kind `joint_drive` has the states `off`, `hold` and `driving`. A project kind with a state named `driving` works in the same way. The mode loads, the energy balance and the heat of the thermal analyses then include the drive as they include every other part, at its time average, so this analysis adds no power of its own. The heat is released in the part that has the joint: give the drive a part of its own when its motor heats the body and not the paddle.

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Joint | $\theta$ | rad | `[joint]` of a part, with the law of the configuration, else of the mode, else of the part | at least one part with a joint |
| Drive rate limit | $\omega_{\max}$ | rad/s | `max_rate` of the `[joint]` | none: the drive time needed is not known |
| Orbit and attitude law | — | — | As in `power.solar_sunlit`: one orbit per mode that has an attitude law | required |
| Drive power | $P_\mathrm{drv}$ | W | `power.driving` of the part with the joint | none: no drive power is counted |
| Drive time of a mode | $f$ | 1 | The state `driving` of the part in the mode (`state` or `duty`), with the `eclipse` override | 0 |
| Rated turns | $N_\mathrm{rated}$ | 1 | `rated_revolutions` of the part | none: the life is not judged |
| Mission duration | $T_\mathrm m$ | s | The requirement with `input = "mission_duration"` | none: no mission turns |
| Mode of the mission | — | — | `analysis.power.base_mode` | the mode with the most turns per day |

### Equations

The joint angle $\theta_k$ at each sample comes from the same law and rate limit as the generation (equations 6a and 6c). The travel over the span $T$ is the sum of the magnitudes, so a back-and-forth motion counts both ways, and so does the return to the other end of the `range`:

```math
\Theta=\sum_k\left|\theta_k-\theta_{k-1}\right|,\qquad n=\frac{\Theta}{2\pi T}
\tag{17}
```

Without a `range` the difference is wrapped into $[-\pi,\pi]$. The drive is taken to run at its rate limit while it moves, so the fraction of the time it needs is

```math
f_\mathrm{need}=\frac{\Theta}{\omega_{\max}T}
\tag{18}
```

The written fraction $f$ is $f_\mathrm{sun}$ and $f_\mathrm{ecl}$ (the mode and its `eclipse` override) weighted by the sunlit fraction of the orbit, and the mean drive power is $f\,P_\mathrm{drv}$. Over the mission:

```math
N=n\,T_\mathrm m,\qquad m=\frac{N_\mathrm{rated}}{N}-1
\tag{19}
```

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `joints[].id`, `mode` | — | Joint, and the mode taken for the whole mission |
| `joints[].revolutions_per_day`, `mission_revolutions` | 1 | $n$ per day in that mode, and $N$ |
| `joints[].rated_revolutions`, `revolutions_margin` | 1 | $N_\mathrm{rated}$ and $m$ |
| `by_mode[].mode`, `joint`, `revolutions_per_day` | 1 | $n$ per day of each mode and joint |
| `by_mode[].drive_time_needed`, `drive_time_written` | 1 | $f_\mathrm{need}$ and $f$ |
| `by_mode[].mean_drive_power` | W | $f\,P_\mathrm{drv}$ |

A joint that is `fixed` in every mode is left out.

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `joint_drive_time:<joint>` | — | — | A mode in which the joint turns gives `driving` less time than (18), or none at all |
| `joint_life:<joint>` | $m$ | $m<0$ | $0\le m<0.25$, or a rating without a mission duration |

`joint_drive_time` is an information when the part has no power for `driving` (it says that the drive is not counted) and when the joint has no `max_rate` (it says that the time cannot be compared). `joint_life` exists only with a rating.

### Worked example

A paddle on a nadir-pointing satellite in a 500 km orbit ($T=5677$ s) turns once per orbit about the orbit normal: $n=86400/5677=15.2$ turns per day, or 27 800 turns in five years. A drive rated for 30 000 turns has the margin $30000/27800-1=0.08$, a warning. With `max_rate` = 0.5 deg/s the drive needs $360/(0.5\times5677)=12.7\%$ of the time, so a mode that writes `driving = 0.1` gets a warning too.

### Limits

- The whole mission is spent in one mode, on the orbit of the case. Transitions between modes and between laws are not counted.
- The drive power does not depend on the rate. A drive that moves slower than its limit and draws the same power runs longer than (18); write the longer time in the mode.
- One orbit is sampled, at the date and beta angle of the case. The angle at each sample is exact for the law, and a motion that starts and reverses between two samples is not seen.
- Heat and power are time averages, as for every duty. The pulse of a fast return is not in the time series.
- The count of the part does not multiply the turns: each unit turns by the same angle.

### Verification and source

`joint_drive/tests.rs` compares the turns of a nadir-pointing satellite with one per orbit, with and without a `range`, the drive time at twice the mean motion with one half, the eclipse weighting, and the verdicts around the rating. Sources: [joint_drive.rs](../../crates/lib/analysis/src/power/joint_drive.rs), [checks.rs](../../crates/lib/analysis/src/power/joint_drive/checks.rs), [drive.rs](../../crates/app/projection/src/power/drive.rs).

## References

- James R. Wertz and Wiley J. Larson, eds., *Space Mission Analysis and Design*, 3rd edition, Microcosm Press and Kluwer Academic Publishers, 1999. The power sizing equations (15) follow its form.
- Oliver Montenbruck and Eberhard Gill, *Satellite Orbits: Models, Methods and Applications*, Springer, 2000. Section 3.4.2 gives the conical shadow model used in (7) to (9).
- [Power sizing and design settings](../model.md#55-reverse-computed-power-sizing-powersizing) in the data model.
