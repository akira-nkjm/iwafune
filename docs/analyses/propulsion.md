# Propulsion analyses

The propulsion analyses address these concept-design questions. They show how much velocity change (delta-v) the mission needs, what the transfers cost and on which dates, how much propellant fits in the tanks, and how thruster use, the orbit and mass properties change during the mission.

| ID | Purpose | Main inputs | Main outputs |
|---|---|---|---|
| `propulsion.dv_budget` | Sum delta-v by category, with a margin | Maneuvers, written allowances, reaction-control unloading | Nominal and margined delta-v |
| `propulsion.maneuvers` | Compute each burn or transfer | Initial orbit, target orbit, dates, thruster | Burns, transfer time, burn time, propellant |
| `propulsion.transfer_check` | Re-propagate a dated interplanetary cruise (not Earth-Moon) | Dated transfers | Arrival miss, closest approach, velocity difference |
| `propulsion.launch_window` | Search departure and arrival dates | Body pair, flybys, search settings | Date grids, minimum points |
| `propulsion.orbit_history` | Follow the orbit through the maneuver sequence | Initial orbit, maneuvers | Dated orbit segments and mass |
| `propulsion.propellant` | Size the propellant and the tanks, or draw down a written load | Maneuvers, margins, tanks, written loads | Loads, use and remaining per tank and maneuver, residuals, volume margins |
| `propulsion.thruster_usage` | Compare use with thruster ratings | Design burns, ratings | Impulse, firing time, firing count |
| `propulsion.mass_properties` | Add the propellant to the mass properties | Parts, tank placement, loads | Mass, centre of mass, inertia at beginning and end of life |

The power available while a thruster fires is analysed by [`power.thrust_balance`](power.md#powerthrust_balance--energy-balance-while-thrusting), which is not repeated here.

## Common ground

### Inputs shared by all the analyses

- The first orbit is the design orbit (`conditions/orbit.toml`), reduced to its Kepler elements. See [orbit conventions](orbit.md#common-ground) for epochs, inertial axes and propagators.
- The maneuvers are the files under `maneuvers/`. `Design::ordered_maneuvers` fixes the order: maneuvers with no `after` first in ID order, then each one linked by `after`. The central body a maneuver departs from is the one the earlier maneuvers in this order left it in, whether or not they are linked by `after`. The data model is in [design model §7.7](../model.md).
- The dry mass is `analysis.propulsion.dry_mass`, or the total mass of the part mass properties when absent. `propulsion.mass_properties` always uses the part items.
- Thrusters are parts with the role `propulsion_thruster`, plus any part a maneuver names in `thruster`; `thrust` (N) and `isp` (s) are required. Tanks are parts with the role `propellant_tank`; `tank_volume` is required, and `propellant_mass` (the loaded propellant) is optional. An optional value that is written but cannot be read (the ratings, `min_impulse_bit` and `power` of a thruster, `propellant_mass` and `propellant_density` of a tank) is a missing input naming the part, not an absent value; so is a negative `rated_firings`. Of the analyses on this page, the ratings and `min_impulse_bit` are read only by `propulsion.thruster_usage` and `power` only by `propulsion.maneuvers`, so the others still run.
- Without a `thruster`, a maneuver gets its delta-v only (note `no_thruster`).
- The settings are `analysis.propulsion.dry_mass`, `dv_margin` (default 0.10), `residual_fraction` (default 0.03) and the `[launch_window]` table. The defaults live in `crates/lib/analysis/src/propulsion/input.rs`, not in the projection.

### The rocket equation and the single home of the propellant flow

A thruster ejects propellant at the effective exhaust velocity $v_\mathrm e$. Conservation of momentum for a vehicle whose mass falls from $m_0$ to $m_1$ gives the Tsiolkovsky equation (Curtis, ch. 11; Vallado, ch. 6):

```math
v_\mathrm e = g_0 I_\mathrm{sp},\quad
\Delta v = v_\mathrm e \ln\frac{m_0}{m_1},\quad
m_\mathrm p = m_0\left(1-e^{-\Delta v/v_\mathrm e}\right),\quad
\dot m_\mathrm p = \frac{F}{v_\mathrm e},\quad
t_\mathrm b = \frac{m_\mathrm p}{\dot m_\mathrm p}.
\tag{1}
```

| Symbol | Meaning | Unit |
|---|---|---|
| $g_0$ | Standard gravity, 9.80665 | m/s² |
| $I_\mathrm{sp}$ | Specific impulse | s |
| $v_\mathrm e$ | Effective exhaust velocity | m/s |
| $m_0,m_1,m_\mathrm p$ | Mass before and after a burn, and propellant used | kg |
| $F$ | Thrust | N |
| $\dot m_\mathrm p$ | Propellant mass flow (positive) | kg/s |
| $t_\mathrm b$ | Burn time | s |

Equation (1) is coded once, in [`crates/lib/astro/src/rocket.rs`](../../crates/lib/astro/src/rocket.rs) (`G0` is `sat_astro::constants::G0`). `cargo xtask check` enforces that $F/(I_\mathrm{sp}g_0)$ appears only there. The sequence solver, the unloading estimate in [AOCS](aocs.md#aocsrw_unloading--rw-unloading-frequency) and the powered propagation all call it.

### The maneuver sequence and the two margins

The analyses share one sequence solver (`sequence.rs`); only `propulsion.launch_window` bypasses it and calls the planner directly. It applies the maneuvers in order, reducing the mass after each burn, in one of two modes.

| Mode | Delta-v scale $s$ | Residual fraction $f_\mathrm r$ | Used by |
|---|---|---|---|
| Nominal | 1 | 0 | `propulsion.maneuvers`, `propulsion.dv_budget`, `propulsion.orbit_history`, `propulsion.transfer_check` |
| Design | $1+f_\mathrm{dv}$ | `residual_fraction` | `propulsion.propellant`, `propulsion.thruster_usage`, `propulsion.mass_properties` (through `propulsion.propellant`) |

In design mode every burn of delta-v $\Delta v_i$ uses $m_\mathrm p = m(1-e^{-s\Delta v_i/v_\mathrm e})$, so the margin $f_\mathrm{dv}$ multiplies each burn, including a flyby burn and a written allowance. The loss estimate of a finite burn uses the unscaled delta-v. In `propulsion.dv_budget` the margin instead multiplies the total, including the computed unloading delta-v. The propellant analysis adds the unloading propellant separately.

Which load the sequence starts from is decided in one place (`load.rs`, used by `sequence.rs`). **Without a written load** (no tank has `propellant_mass`) the start mass is not an input: the load is back-computed as what the sequence needs, as below. **With a written load** (any tank has `propellant_mass`) the start mass is the dry mass plus the sum of the written loads, $m_0=m_\mathrm d+\sum m_{\mathrm{load},k}$, for the nominal and the design sequence alike; each maneuver draws its propellant from that mass by (1), and the residual fraction no longer shapes the start mass (it only splits the remaining propellant, see `propulsion.propellant`). A tank without `propellant_mass` counts as empty in that sum, and `propulsion.propellant` reports a violation for such a tank when propellant is needed in it (write `0 kg` for a tank that is meant to be empty). Every analysis that reads the sequence (`propulsion.maneuvers`, `propulsion.dv_budget`, `propulsion.orbit_history`, `propulsion.thruster_usage`, and the wet mass used by the mass budget and the launch fit) therefore sees the same load.

Without a written load the solver iterates on $m_0$ until the final mass equals the dry mass plus the residual propellant, which is $f_\mathrm r$ times the propellant used (it fails with "The propellant mass does not converge" otherwise). When a numerically propagated maneuver runs out of propellant at a trial mass (the trial is too low, not an input error), the solver doubles the trial mass and starts the iteration again:

```math
m_\mathrm{end}=m_\mathrm d+f_\mathrm r\,(m_0-m_\mathrm{end})
\;\Rightarrow\;
m_\mathrm{end}=\frac{m_\mathrm d+f_\mathrm r m_0}{1+f_\mathrm r}.
\tag{2}
```

Each `propagated` maneuver starts at the current orbit, time and mass of the sequence. The Edelbaum estimate sets the time limit for the integration. The integrated delta-v and duration are used for that maneuver, and the ending orbit provides any omitted target elements for the next maneuver, even if the target was missed. With an unwritten propellant load, each initial-mass iteration recomputes the sequence. The propellant budget applies (1) to the propagated delta-v. The thruster usage analysis takes firing time and propellant from the nominal integration. When the analytic mass iteration exhausts its ratio updates, it tries a secant update.

Powered propagation requires an inclination change of at most 2 radians (about 114.6°) for Edelbaum steering. When the inclination is the stopping condition (the inclination change dominates the semi-major-axis change) and the target is 0° or 180°, it resolves arrival to the angle swept by the orbit normal in each control step and ends at the interpolated closest approach to the equator within the step where it arrives. When the semi-major-axis change dominates, the semi-major axis is the stopping condition and there is no such interpolation. When a control step carries the orbit out of the ellipse before the semi-major-axis target, the arrival is placed by bisection on the step; the state it returns must lie within a relative $10^{-6}$ of the target, otherwise the propagation is rejected as an error (`The orbit became non-elliptic before the target was reached`) instead of reporting a reached target. A remainder of the time cap that is only the rounding of the accumulated elapsed time is not integrated.

## propulsion.dv_budget — Delta-v budget

### What it answers

How much delta-v does the mission need, by purpose (insertion, station keeping, unloading, deorbit, other), including a margin and the estimated cost of unloading reaction wheels with thrusters?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Maneuver sequence | Unloading delta-v per leg (3) | Delta-v by category | `unloading_direction` |
| Margin | Total and margin (4) | Total $\Delta v_\mathrm{total}$ | `unloading_note` |
| Unloading legs, RCS thrusters | | Margined total $\Delta v_\mathrm{design}$ | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Maneuvers (nominal sequence) | $\Delta v_i$ | m/s | `maneuvers/`: `category`, `method`, targets or `delta_v` | at least one |
| Margin | $f_\mathrm{dv}$ | 1 | `analysis.propulsion.dv_margin` | 0.10 |
| Unloading legs | $T_j$ | s | Phase `duration`, else the mission duration | optional |
| Unloading environment, RCS thrusters | | | As for [RW unloading](aocs.md#aocsrw_unloading--rw-unloading-frequency); thrusters are parts with the role `thruster` | optional |

### Equations

A written `delta_v` is an allowance: it changes no orbit and counts in its `category` as it is. Wheel unloading by reaction control thrusters is a delta-v equivalent, the propellant burnt to dump the wheel momentum converted with (1), not a commanded translation.

```mermaid
flowchart LR
    A[Nominal maneuver sequence] --> E[Group by category]
    D[RCS unloading per leg] --> E
    E --> F[Sum]
    F --> G[Apply margin]
```

*Computed unloading adds to any written allowance in the category `unloading`.*

**Unloading per leg.** The legs are the phases in order when any has a `duration` (a phase without a `duration` whose unloading cannot be built contributes nothing and is not a leg, so it does not stop the other legs, also when it names an undefined configuration; the same gap in a phase with a `duration` makes the whole unloading estimate `unloading_inputs_missing`), otherwise one leg with the design orbit and the mission duration. For each leg, `aocs.rw_unloading` samples the signed body axes and body diagonals. When the RCS can unload each sample, the direction requiring the most propellant supplies the daily delta-v $u_j$ (m/s per day). Let $\mathbf H_\mathrm{sec}$ be the secular momentum gained per orbit of period $P$, and $T_\mathrm{day}=86400$ s:

```math
H_\mathrm{day}=\frac{\lVert\mathbf H_\mathrm{sec}\rVert\,T_\mathrm{day}}{P},\qquad
u_j=v_\mathrm{e,eff}\ln\frac{m_\mathrm{sc}}{m_\mathrm{sc}-m_\mathrm{day}},\qquad
v_\mathrm{e,eff}=\frac{\sum_i F_i}{\sum_i F_i/v_{\mathrm e,i}} .
\tag{3}
```

$H_\mathrm{day}$ is the momentum to dump per day (N·m·s). $m_\mathrm{day}$ is the propellant (kg) used in a day by the thrusters firing together, found as in [AOCS unload time](aocs.md#aocsunload_time--momentum-unloading-time). $m_\mathrm{sc}$ is the spacecraft mass in the AOCS input, and the sum runs over the firing thrusters.

**Totals.** Rows are the maneuvers grouped by category (insertion, station keeping, unloading, deorbit, other), each with its share of the total. A leg with no duration is listed but not counted. A leg with an infeasible sampled direction is excluded and raises a warning. The budget includes the estimated ΔV for a daily dump that exceeds one day of firing. The firing-time violation appears in `aocs.rw_unloading`. If the daily propellant mass reaches or exceeds the spacecraft mass, that leg is omitted and `unloading_delta_v` warns that the conversion is unavailable.

```math
\Delta v_\mathrm{total}=\sum_i\Delta v_i+\sum_j u_j\frac{T_j}{T_\mathrm{day}},\qquad
\Delta v_\mathrm{design}=(1+f_\mathrm{dv})\,\Delta v_\mathrm{total}.
\tag{4}
```

Each $\Delta v_i$ is the nominal value of the maneuver, including the finite-burn loss of a `finite_burn` maneuver.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `rows[]` | m/s, 1 | Category, delta-v, share of the total, maneuver IDs, whether RCS unloading is included |
| `total`, `margin`, `margin_delta_v`, `total_with_margin` | m/s, 1 | Sum, margin, margin value, margined sum |
| `unloading` | various | Per-leg momentum, worst direction, propellant, delta-v |
| `dated_transfers`, `checks` | various | Dated-transfer results and warnings |

### Checks and verdicts

There is no limit on the total, so no pass or violation. The analysis adds the dated-transfer and flyby warnings of `propulsion.maneuvers` and:

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `unloading_direction` | — | — | A leg cannot unload along the worst direction |

`unloading_note` says why no unloading was added: `no_rcs` (no `thruster` part), `unloading_inputs_missing`, `no_mission_duration`, or `not_unloadable` (no leg could unload).

### Worked example

The demo (`fixtures/demo-6u`) has `RAISE` (insertion) and `DEORBIT` (deorbit) and no `thruster` part for unloading (`unloading_note = "no_rcs"`). The program prints 27.22332863 m/s and 97.84039482 m/s.

| Quantity | Equation | Value |
|---|---|---|
| $\Delta v_\mathrm{total}$ | (4) | $27.22332863+97.84039482=125.06372345$ m/s |
| $\Delta v_\mathrm{design}$ | (4) | $1.10\times125.06372345=137.57009579$ m/s |
| Shares | | 21.77 % and 78.23 % |

The program prints `total_with_margin` = 137.570096 m/s.

### Limits

- The unloading estimate evaluates the disturbance environment once per leg, with the constant AOCS spacecraft mass, and scales it by the leg duration.
- Written unloading allowances and computed unloading delta-v are counted in the same row.
- Net translation caused by unbalanced thrusters is not part of the delta-v.

### Verification and source

`propulsion/tests.rs::dv_budget_sums_by_category_with_the_default_margin` checks the sums and the default margin, and `propulsion/unloading_tests.rs::hundred_days_of_a_micro_newton_metre_by_hand` derives 100 days of constant-torque unloading by hand. Source: [dv_budget.rs](../../crates/lib/analysis/src/propulsion/dv_budget.rs), [unloading.rs](../../crates/lib/analysis/src/propulsion/unloading.rs).

## propulsion.maneuvers — Maneuvers

### What it answers

For each maneuver in order: delta-v, elapsed time, burn time, propellant, and the orbit before and after. This is the nominal sequence, with no margin and no residual propellant.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Initial and target orbit | Speeds and burns (5) | Delta-v $\Delta v$, `ideal_delta_v` | `dated_transfer_plane` |
| Method, thruster | Low thrust (6), spiral between bodies (6a), finite burn (7) | Transfer time, burn time | `dated_transfer_timing` |
| Transfer dates, flybys | Lambert arc, escape and capture (8), conic about the parent for a moon (8a) | $C_3$, $v_\infty$, declination | `swing_by_turn`, `swing_by_unpowered` |
| Powered-flight constraints | Flyby (9) | Propellant, masses | `finite_burn_arc` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Initial orbit | | | Design orbit (Kepler elements) | required |
| Target orbit, body | $r_\mathrm p,r_\mathrm a,i$ | m, m, rad | `target.altitude`, `perigee_altitude`, `apogee_altitude`, `inclination`; `target.body` | unwritten: unchanged |
| Method | | | `method`: `impulsive`, `finite_burn`, `low_thrust`, `propagated` | required |
| Intermediate apoapsis, written allowance | $r_\mathrm b,\Delta v$ | m, m/s | `via_altitude`; `delta_v` (not with a target, `via_altitude` or `transfer`) | optional |
| Thruster | $F,I_\mathrm{sp}$ | N, s | `thruster`; `thrust`, `isp` | for `propagated` |
| Powered-flight constraints | | | `[constraints]`: `sunlit_only`, `duty`, `steering` (`propagated` only), `mode` | off, 1, tangential |
| Transfer dates | | | `transfer.departure`, `arrival`, `departure_by` (between sibling bodies, or a body and its own moon) | undated: Hohmann; `spacecraft` |
| Flybys | $h_\mathrm{min}$ | m | `[[transfer.flybys]]`: `body`, `date`, `min_altitude`, `powered` | `powered = true`; 200 km (Mercury), 300 km (Venus, Earth, Mars); none for the giant planets |

Constraints other than for `propagated` are ignored (`ignored_constraints`).

### Equations

An orbit is kept as periapsis radius, apoapsis radius and inclination, with aligned apsides and every burn tangential at an apsis. Each maneuver starts from the previous orbit, and burns become propellant in order with (1). A written `delta_v` skips the orbit calculation.

**Impulsive.** Two tangent burns between the apsides, the cheaper of the two orders. With vis-viva speed $v(r,a)$, a burn changing speed $v_1\to v_2$ and turning the velocity by $\theta$ costs, by the cosine rule:

```math
v(r,a)=\sqrt{\mu\left(\frac2r-\frac1a\right)},\qquad
\Delta v=\sqrt{v_1^2+v_2^2-2v_1v_2\cos\theta}.
\tag{5}
```

The plane angle $\theta=|\Delta i|$ goes with the burn at the larger radius. A nominal Hohmann coast is half the ellipse period. With `via_altitude` the transfer is bi-elliptic. In either case the reported coast is the time span covered by the retained burns. A negligible endpoint burn removes its adjacent coast leg.

![Apsidal transfer and tangent burns](../assets/figures/propulsion-transfer.svg)

*The transfer ellipse joins two apsidal radii with tangent burns at the endpoints.*

**Low thrust** (Edelbaum 1961). A spiral between circular orbits of radii $a_0,a_1$, with $v_0=\sqrt{\mu/a_0}$, $v_1=\sqrt{\mu/a_1}$; the time is the burn time. An eccentricity above $10^{-3}$ adds `low_thrust_circular_approximation`.

```math
\Delta v_\mathrm{low}=\sqrt{v_0^2+v_1^2-2v_0v_1\cos\left(\tfrac\pi2\Delta i\right)} .
\tag{6}
```

**Low thrust between bodies** (undated `target.body`, `method = "low_thrust"`). Three continuous spirals in a row, each about its own central body, with the thrust constant (it does not change with the distance from the Sun). (i) Escape from the current orbit $a_0$ about the departure body. This is (6) with $a_1\to\infty$, so $v_1\to0$ and $\Delta i=0$, which leaves the circular speed. (ii) Edelbaum (6) about the common parent between the two bodies' orbit radii $r_1,r_2$ (the same radii as the Hohmann estimate), with $\Delta i$ the angle between the two orbit normals. The normals come from the mean inclination and ascending node at J2000 in the Standish table (Earth about 0°, Mars 1.85°). (iii) Capture into the target orbit $a_2$ about the arrival body, the same limit as (i). The notes `low_thrust_spiral` (always), `low_thrust_circular_approximation` (an eccentric orbit, replaced by a circle of its semi-major axis) and `via_altitude_ignored` apply. Each leg burns its propellant in order with (1); the transfer time is the sum of the burn times. After the maneuver the orbit is the target orbit about the arrival body.

```math
\Delta v_\mathrm{esc}=\sqrt{\mu_1/a_0},\qquad
\Delta v_\mathrm{helio}=\sqrt{v_{r_1}^2+v_{r_2}^2-2v_{r_1}v_{r_2}\cos\left(\tfrac\pi2\Delta i\right)},\qquad
\Delta v_\mathrm{cap}=\sqrt{\mu_2/a_2}.
\tag{6a}
```

**Finite burn** (Robbins 1966). A fixed-direction burn sweeps the arc $\phi=nt_\mathrm b$ ($n=\sqrt{\mu/r^3}$ at the burn radius), so only the thrust along the velocity helps. If $\phi>\pi$ or the iteration does not converge, the ideal delta-v is used.

```math
\Delta v_\mathrm{finite}=\Delta v_\mathrm{ideal}\,\kappa(\phi),\qquad
\kappa=\begin{cases}1+(\phi/2)^2/6,&|\phi/2|<10^{-6}\\[2pt](\phi/2)/\sin(\phi/2),&\text{otherwise.}\end{cases}
\tag{7}
```

**Propagated.** State and delta-v are integrated with the first orbit's force model from the estimate (6). `steering` is `tangential` (along the velocity, yawed out of the plane when the inclination changes) or `inertial`. `duty` $d$ caps the fired time at $d$ times the allowed time, and `sunlit_only` fires only when sunlit. It stops when one observable crosses its target (the mean semi-major axis if $|v_0-v_1|\ge\tfrac\pi2 v_0|\Delta i|$, else the osculating inclination), or at a time cap (the last control step is cut at the cap; `propagation_not_reached`). The Edelbaum estimate treats the endpoints as circular orbits with the given semi-major axes. The propagation stopping target uses only semi-major axis or inclination. If the time cap would require more than 2,000,000 control steps, the analysis rejects the input.

**Transfers and flybys.** If `target.body` differs from the central body, the orbits are circular and coplanar (Hohmann about the Sun between siblings, about the parent between parent and child), the inclination change is ignored (`plane_change_ignored`) and `impulsive` and `finite_burn` apply (an undated `low_thrust` between sibling bodies is the spiral estimate (6a); `propagated`, a dated `low_thrust` and a low-thrust parent-child pair are errors). With `transfer`, each arc is Lambert's problem between the departure body on `departure` and the target body on `arrival` (DE440 or an analytic series, see `ephemeris`). The zero-revolution prograde solution (universal variables; Curtis, algorithm 5.2; Vallado, algorithm 58; see [lambert.rs](../../crates/lib/astro/src/transfer/lambert.rs)) gives the arc velocities $\mathbf v_1,\mathbf v_2$. The excess velocities are $\mathbf v_{\infty,\mathrm{dep}}=\mathbf v_1-\mathbf v_\mathrm{body,dep}$ and $\mathbf v_{\infty,\mathrm{arr}}=\mathbf v_2-\mathbf v_\mathrm{body,arr}$, and burns at periapsis radius $r_\mathrm p$ of the parking or capture orbit (semi-major axis $a_\mathrm{orbit}$, $\mu$ of that body) cost:

```math
C_3=\lVert\mathbf v_{\infty,\mathrm{dep}}\rVert^2,\qquad
v_\mathrm p=\sqrt{v_\infty^2+\frac{2\mu}{r_\mathrm p}},\qquad
\Delta v_\mathrm{esc/cap}=\left|v_\mathrm p-v(r_\mathrm p,a_\mathrm{orbit})\right|.
\tag{8}
```

**Between a body and its own moon (Earth to Moon, Moon to Earth).** The transfer orbit is a single conic about the parent that starts at (or ends at) the periapsis of the parking (or arrival) orbit, so it is not a Lambert arc between two bodies. Let $\mathbf r_\mathrm M,\mathbf v_\mathrm M$ be the moon's state about the parent from the ephemeris on the arrival date (parent to child) or the departure date (child to parent), $R=\lVert\mathbf r_\mathrm M\rVert$, $q$ the periapsis radius of the parent-side orbit and $T$ the time of flight. The conic has periapsis radius $q$ and reaches radius $R$ after exactly $T$. The one unknown is the eccentricity $e$, found by bracketed bisection on Kepler's time equation (ellipse, parabola by Barker's equation, hyperbola). The transfer plane is the moon's orbit plane (it contains $\mathbf r_\mathrm M$ and $\mathbf v_\mathrm M$), prograde, and the parking orbit is taken to lie in it (coplanar departure; no plane-change burn).

```math
T=\frac{E-e\sin E}{n}\ (e<1),\quad T=\frac{e\sinh F-F}{n}\ (e>1),\quad
\mathbf v_\infty=\mathbf v_R-\mathbf v_\mathrm M,\quad
v_{\mathrm p}=\sqrt{\frac{\mu(1+e)}{q}},\quad
\Delta v_\mathrm{parent}=\left|v_\mathrm p-v(q,a_\mathrm{orbit})\right|.
\tag{8a}
```

Here $\mathbf v_R$ is the conic's velocity at $R$ (radial part $\pm\sqrt{\mu/p}\,e\sin\theta$, outward going up and inward coming down, tangential part $\sqrt{\mu/p}(1+e\cos\theta)$ in the moon's plane). The moon-side burn is the hyperbolic periapsis burn (8) with that $v_\infty$, the same function the interplanetary capture uses. The result reports $C_3=v_\mathrm p^2-2\mu/q$ (parent to child) or $v_\infty^2$ (child to parent), and as `departure_declination` the declination of the moon on the arrival date against the parent's equator (parent to child), which is the smallest parking inclination whose plane can contain the moon's position, or the asymptote declination against the moon's equator (child to parent). The excess speed at the end flown on the parent's conic is reported as 0. **Arrival after apoapsis is not supported**: a time of flight longer than the half period of the minimum-energy ellipse between $q$ and $R$ (the Hohmann half period) is an error that states this, and a time so short that $e$ would exceed 1000 is an error too; nothing is clamped. `[[transfer.flybys]]` is rejected for such a transfer. The target is the moon's centre, so the passage through the sphere of influence is not flown, and the moon's own pull on the coast and the Sun's pull are not modelled.

With `departure_by = "launcher"` the escape burn is not counted, but $C_3$, $v_\infty$ and the declination stay in the result. With `[[transfer.flybys]]` the transfer is a chain of Lambert arcs patched instantaneously at each flyby.

![Flyby asymptotes and turn angle](../assets/figures/propulsion-flyby.svg)

*The hyperbola turns the excess velocity by $\delta$. The required periapsis radius $r_\mathrm p$ follows from $\delta$ and the two excess speeds.*

A hyperbola turns the velocity by $2\arcsin(1/e)$, $e=1+r_\mathrm pv_\infty^2/\mu$, each side contributing its own half turn. The periapsis radius $r_\mathrm p$ is where the half turns sum to the turn $\delta$ between the incoming and outgoing excess velocities. If $\delta$ exceeds the turn at $r_\mathrm{min}=R+h_\mathrm{min}$, the warning reports the infeasible turn. A powered flyby uses $r_\mathrm{min}$ and charges the chord of the missing angle as an estimate of the additional periapsis burn.

```math
\delta(r_\mathrm p)=\arcsin\frac1{1+r_\mathrm pv_\mathrm{in}^2/\mu}+\arcsin\frac1{1+r_\mathrm pv_\mathrm{out}^2/\mu},\qquad
\Delta v_\mathrm{flyby}=\left|\sqrt{v_\mathrm{out}^2+\tfrac{2\mu}{r_\mathrm p}}-\sqrt{v_\mathrm{in}^2+\tfrac{2\mu}{r_\mathrm p}}\right|.
\tag{9}
```

For equal speeds, $r_\mathrm p=(\mu/v_\infty^2)(1/\sin(\delta/2)-1)$ and $\Delta v_\mathrm{flyby}=0$ (ballistic). The missing-turn charge is $\Delta v_\mathrm{short}=2v_\mathrm{out}\sin((\delta-\delta_\mathrm{max})/2)$ with $\delta_\mathrm{max}=\delta(r_\mathrm{min})$. With `powered = false` both are left out of delta-v, propellant and budget.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `delta_v`, `ideal_delta_v` | m/s | Delta-v with finite-burn loss, and without |
| `transfer_time`, `burn_time`, `propellant` | s, s, kg | Elapsed time, thrusting time, propellant |
| `mass_before`, `mass_after`, `before`, `after` | kg, m, rad | Mass, orbit before and after |
| `dated_transfer` | various | Time of flight, $C_3$, $v_\infty$, declination, flybys (for a moon transfer, $v_\infty$ of the parent-side end is 0) |
| Other outputs | | `burns[]`, `propagation`, `total_delta_v`, `total_propellant`, `initial_mass` (the start mass of the sequence, see Common ground: with a written load, the dry mass plus the written loads) |

### Checks and verdicts

A written `delta_v` is accepted with `impulsive` and `low_thrust`. Both `fune check` and the analysis reject it with `finite_burn` or `propagated`. Target inclination must be finite. Both capture radii measured from the target body’s centre must be positive and finite. The following checks are warnings.

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `dated_transfer_plane` | — | — | The magnitude of the departure declination exceeds $\min(i,\pi-i)$ for parking inclination $i$ (for a transfer from a parent body to its moon, use the moon's declination on the transfer date). The required plane change is outside the estimate. |
| `dated_transfer_timing` | — | — | Earlier maneuvers end after `departure` |
| `swing_by_turn` | — | — | Needed turn exceeds the maximum at the minimum altitude. For a powered flyby, the shortfall is charged at periapsis. For an unpowered flyby, it is reported and left out of the budget. |
| `swing_by_unpowered` | — | — | Unpowered flyby with an uncounted burn above $10^{-3}$ m/s |
| `finite_burn_arc` | — | — | Arc over half an orbit, loss not estimated |

### Worked example

Demo `fixtures/demo-6u` ($\mu=3.986004418\times10^{14}$ m³/s², dry mass 5.548 kg, `EPT` with $F=1.2$ mN, $I_\mathrm{sp}=1200$ s so $v_\mathrm e=11\,767.98$ m/s): 550 km circular orbit, `RAISE` (`low_thrust`, to 600 km), then `DEORBIT` (`impulsive`, perigee to 250 km). A copy with `DEORBIT` replaced by `MARS` (`--body mars --altitude "300 km"`, 2028-12-10 to 2029-09-25, DE440 installed) has $v_{\infty,\mathrm{dep}}=3477.419$ m/s ($C_3=12\,092\,443\ \mathrm{m^2/s^2}$).

| Quantity | Equation | Value |
|---|---|---|
| `RAISE` delta-v ($a_0=6\,928\,137$ m, $a_1=6\,978\,137$ m) | (6) | $7585.0885-7557.8652=27.2233$ m/s (program 27.22332863) |
| `DEORBIT` delta-v ($r_\mathrm a=6\,978\,137$ m, $r_\mathrm p=6\,628\,137$ m) | (5) | $7557.8652-7460.0248=97.8404$ m/s (program 97.84039482) |
| `DEORBIT` mass before, propellant | (1) | $5.548\,e^{97.84039/11767.98}=5.594319$ kg, 0.046319 kg |
| Escape from the 600 km orbit ($r=6\,978\,137$ m) | (8) | $11\,239.889-7557.865=3682.023$ m/s (program 3682.0234) |
| Capture into a 300 km Mars orbit ($\mu_\mathrm M=4.282837\times10^{13}$, $r=3\,696\,190$ m, $v_\infty=3171.190$ m/s) | (8) | $5764.615-3403.993=2360.622$ m/s |
| Venus flyby, $v_\infty=5$ km/s, $\delta=60^\circ$ | (9) | $r_\mathrm p=\mu/v_\infty^2=12\,994\,360$ m, no burn |

Low thrust to Mars (6a): a copy with `RAISE` and `DEORBIT` removed and `SPIRAL` added (`fune maneuver add SPIRAL --category insertion --method low_thrust --thruster EPT --body mars --altitude "300 km"`). $\mu_\mathrm{Sun}=1.32712440018\times10^{20}$ m³/s², orbit radii 1.0000026 AU and 1.5237104 AU, so $v_{r_1}=29\,784.653$ and $v_{r_2}=24\,129.143$ m/s, $\Delta i=1.850^\circ$.

| Quantity | Equation | Value |
|---|---|---|
| Escape from 550 km ($a_0=6\,928\,137$ m) | (6a) | $\sqrt{\mu/a_0}=7585.0885$ m/s (program 7585.08854) |
| About the Sun | (6a) | $\sqrt{5655.510^2+4v_{r_1}v_{r_2}\sin^2(\pi\Delta i/4)}=5816.57$ m/s (program 5816.5736) |
| Capture into 300 km about Mars ($a_2=3\,696\,190$ m) | (6a) | $\sqrt{4.282837\times10^{13}/a_2}=3403.9928$ m/s |
| Total, propellant, time | (1) | 16 805.655 m/s; $5.548(e^{16805.655/11767.98}-1)=17.591$ kg; $17.591\cdot11767.98/0.0012=1.725\times10^8$ s (5.47 yr) |

The 6U demo cannot fly this: the result is 17.6 kg of xenon and five and a half years, which is the kind of answer the estimate is for.

Earth to Moon, dated (the test `hand_calculation_to_child`): parking orbit 200 km circular ($q=6\,578\,137$ m), Moon state given as literals $\mathbf r_\mathrm M=(-2.9,2.1,1.2)\times10^8$ m, $\mathbf v_\mathrm M=(-500,-800,450)$ m/s ($R=377\,624.152$ km, declination $18.5285^\circ$), eccentricity chosen as $e=0.97$ and the time of flight computed from it.

| Quantity | Equation | Value |
|---|---|---|
| $a=q/(1-e)$, $\cos E=(1-R/a)/e$ | (8a) | $219\,271.233$ km, $E$ from $-0.99554948$ |
| $T=(E-e\sin E)/n$ | (8a) | $286\,722.438$ s (3.3185 d); the solver returns $e=0.97$ from this $T$ |
| $v_\mathrm p$, circular speed, burn | (8a) | $10\,925.732-7784.262=3141.470$ m/s |
| $v_\infty$ at the Moon ($v_r=506.982$, $v_t=190.324$ m/s in the Moon's plane, minus $\mathbf v_\mathrm M$) | (8a) | $951.778$ m/s |
| Capture into a 100 km lunar orbit ($\mu_\mathrm{Moon}=4.9028\times10^{12}$, $r=1\,837\,400$ m) | (8) | $\sqrt{951.778^2+2\mu/r}-\sqrt{\mu/r}=865.006$ m/s |

For a 4-day transfer on analytic-series dates the same function gives 3127.6 m/s and 845.5 m/s when the Moon is near perigee on arrival (364 252 km) and 3142.1 m/s and 834.8 m/s near apogee (404 645 km): the same time of flight needs a faster departure for the farther Moon, while the faster Moon at perigee gives a larger $v_\infty$ and capture burn. Literature: the Apollo translunar injection burns gave 3.05 to 3.25 km/s (Wikipedia, "Trans-lunar injection", citing NASA's "Apollo By the Numbers"; read for this page). A lunar-orbit-insertion figure could not be read from an accessible source, so that burn rests on the hand calculation and the limit below.

### Limits

- Apsides are aligned and the plane change goes with one burn. Undated interbody transfers are a Hohmann estimate; dated ones are patched conics.
- A dated transfer between a body and its moon is a patched conic aimed at the moon's centre: the sphere-of-influence passage is not flown, there is no third-body perturbation on the coast, the departure is coplanar with the moon's orbit plane (the reported declination is only a lower bound for the parking inclination, since the plane's inclination to the equator is larger), arrival after apoapsis is not supported, and flybys are rejected. `propulsion.transfer_check` (a Sun-and-planets cruise check) and the `transfer` orbit source do not take such a transfer, and `propulsion.launch_window` does not search it (it lists none).
- Analytic low thrust (6) ignores `sunlit_only` and `duty`; finite burn is a first-order loss.
- The spiral between bodies (6a) is an estimate between circular, nearly coplanar orbits: escape and capture are taken to infinity, so they over-estimate slightly (the real spiral ends at the edge of the sphere of influence); the thrust is constant although the power from a solar array falls with the distance from the Sun; the plane angle is the one of the J2000 mean orbit planes, not of the dates; and there is no trajectory and there are no dates. The eclipse, power, thermal and communication analyses therefore keep using the orbit before and after the maneuver. It is a measure of propellant and duration. A dated low-thrust transfer and a shape-based trajectory are not available yet.
- `propagated` checks one observable and cannot do interbody transfers.

### Verification and source

Tests compare with hand calculations and literature, for example `lambert_matches_vallado_example_7_5`. The spiral between bodies: `spiral_tests.rs` (astro: the escape limit against the circular speed and `edelbaum` with a very large $a_1$; analysis: the three legs, propellant and time of the Earth-to-Mars case by hand), and `heliocentric_spiral_matches_edelbaum_about_the_sun` (thrust-propelled numerical propagation about the Sun from 1.000 to 1.524 AU gives 5655.99 m/s against 5655.51 m/s from (6), 0.01 %; the same comparison about one planet is `propagated_raise_matches_low_thrust_within_one_percent`). For a moon transfer, `hand_calculation_to_child` and `hand_calculation_to_parent` (above), `circular_moon_at_hohmann_time_reproduces_the_patched_conic` (a circular Moon at the mean distance with the Hohmann time of flight reproduces the undated patched-conic burns to a relative $10^{-9}$, the rounding of the shared formulas) and `perigee_and_apogee_arrivals_differ_as_expected` in [child](../../crates/lib/astro/src/transfer/child.rs). Source: [maneuvers.rs](../../crates/lib/analysis/src/propulsion/maneuvers.rs), [sequence.rs](../../crates/lib/analysis/src/propulsion/sequence.rs), [lambert.rs](../../crates/lib/astro/src/transfer/lambert.rs).

## propulsion.transfer_check — Transfer check (n-body)

### What it answers

A Lambert arc is a two-body solution about the Sun. Does the cruise still reach the target body when the other planets pull on the spacecraft?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Dated transfers | Distance, sphere of influence, margin (10) | Miss distance, closest approach | `transfer_check_arrival_miss` |
| Ephemeris (DE440) | | Margin $\mathcal R$ | `transfer_check_closest_approach` |
| | | Arrival excess speed difference | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Dated transfers | | | Maneuvers with `[transfer]` | none: empty list |
| Ephemeris | | | DE440 when installed and covering the dates for **every body the transfer reads** (departure, arrival, flyby bodies and the parent; a table that holds only the Sun and the Moon does not count) | analytic series (shown, not judged) |

### Equations

The cruise starts at the centre of the departure body on the departure date with the Lambert departure velocity, and is propagated about the Sun under the point-mass gravity of the Sun and the planets. The gravity of the departure and arrival bodies is left out, because inside their spheres of influence the patched-conic burns stand in. Earth is a third body unless it is an end, with its own gravitational parameter only (no Moon). A transfer with flybys is checked leg by leg, each from its own Lambert velocity, not chained (note `legs_not_chained`). The miss is therefore how far the other planets push a trajectory aimed at the centre of the body, not a flyby design.

The closest approach is the minimum of the distance $d(t)$ between the spacecraft $\mathbf r(t)$ and the target body $\mathbf r_\mathrm b(t)$ (m), found from a coarse minimum refined by re-propagating around it. The miss distance is $d$ at the arrival date, and the propagated arrival excess velocity is compared with the Lambert value. The sphere of influence (Laplace) uses the body's orbit radius $a_\mathrm b$ and gravitational parameters $\mu_\mathrm b$ and $\mu_\mathrm{parent}$:

```math
d(t)=\lVert\mathbf r(t)-\mathbf r_\mathrm b(t)\rVert,\qquad
r_\mathrm{SOI}=a_\mathrm b\left(\frac{\mu_\mathrm b}{\mu_\mathrm{parent}}\right)^{2/5},\qquad
\mathcal R=\frac{r_\mathrm{SOI}}{d}-1 .
\tag{10}
```

If the minimum stays at the end of the searched span, the note `closest_approach_at_end` marks it.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `transfers[]` | | One per transfer, or per leg (`leg`) when there are flybys |
| `miss_distance`, `arrival_soi_radius`, `miss_in_soi_radii` | m, m, 1 | Miss at arrival and the sphere of influence |
| `closest_approach_distance`, `closest_approach_time`, `closest_approach_epoch` | m, s, date | Closest approach |
| `v_inf_arrival_lambert`, `v_inf_arrival_propagated`, `v_inf_arrival_difference` | m/s | Arrival excess speeds and the size of the vector difference |
| `perturbers`, `notes`, `checks`, `series` | | Third bodies, notes, verdicts, trajectory |

### Checks and verdicts

Only when the ephemeris is DE440 (`judged`). The margin of each check is $\mathcal R$ from (10), using the miss or the closest approach as $d$; it is reported but does not set the verdict.

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `transfer_check_arrival_miss` | $\mathcal R$ | — | miss $>r_\mathrm{SOI}$: targeting or trajectory correction is needed (not counted in delta-v) |
| `transfer_check_closest_approach` | $\mathcal R$ | — | closest approach $>r_\mathrm{SOI}$: the spacecraft does not reach the sphere of influence without a correction |

With the analytic ephemeris the numbers are shown without a verdict (`analytic_ephemeris_not_judged`), because the ephemeris error (about $10^5$ km for Mars) is as large as the miss.

### Worked example

The stock demo has only Earth-orbit maneuvers, so `transfers` is empty. The copy with `MARS` (see `propulsion.maneuvers`) is judged with DE440. The third bodies are Mercury, Venus, Jupiter, Saturn, Uranus and Neptune; Earth and Mars are ends.

| Quantity | Equation | Value |
|---|---|---|
| $r_\mathrm{SOI}$ for Mars ($\mu_\mathrm M/\mu_\mathrm{Sun}=3.2\times10^{-7}$) | (10) | 577 239 190 m |
| Miss, closest approach | | 30 060 476 m, 21 880 757 m (1.8 h before arrival) |
| $\mathcal R$ (miss, closest approach) | (10) | $577\,239\,190/30\,060\,477-1=18.2026$, $577\,239\,190/21\,880\,757-1=25.3811$, both passes |
| Arrival excess speed, propagated and Lambert | | 3173.289 m/s and 3171.190 m/s, difference 3.99 m/s |

### Limits

- Each leg is an independent cruise. There is no targeting correction, no capture trajectory and no flight through a flyby body's sphere of influence.
- The closest-approach search covers only the span above, and the Moon is not a separate perturber.

### Verification and source

`propulsion/transfer_check_tests.rs` (`arrival_v_inf_follows_the_lambert_transfer`, the verdict rule at the boundary) and `astro/src/transfer/cruise/tests.rs` (`sun_only_propagation_reproduces_lambert_arrival`, conservation of energy and angular momentum). Source: [transfer_check.rs](../../crates/lib/analysis/src/propulsion/transfer_check.rs), [cruise.rs](../../crates/lib/astro/src/transfer/cruise.rs).

## propulsion.launch_window — Launch window (date search)

### What it answers

On which pair of departure and arrival dates is an interplanetary transfer cheapest, in delta-v or in $C_3$? The grid is the data of a porkchop plot.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Body pair, flybys | Flight-time band, synodic period (11) | Date grids | `analytic_ephemeris` |
| Departure window | Search objective (12) | Minimum delta-v, minimum $C_3$ | `minimum_at_grid_edge` |
| Flight-time bounds, grid points | | Written dates and their excess | `unpowered_flyby_not_ballistic` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Body pair, flybys, orbits | | | Maneuver with `target.body` (same parent), optional `[[transfer.flybys]]` | none: empty result |
| Window start, span | $t_0,S$ | date, s | `analysis.propulsion.launch_window.departure_start`, `departure_span` | written departure minus half the span, else first epoch; one synodic period |
| Flight-time bounds | $T_\mathrm{min},T_\mathrm{max}$ | s | `time_of_flight_min`, `time_of_flight_max` | 0.5 and 1.5 times the Hohmann time (with flybys, the written flight time) |
| Grid points per axis | $N_\mathrm d,N_\mathrm a$ | 1 | `departure_steps`, `arrival_steps` | 100 (with 1, 2, 3 flybys: 60, 36, 20) |

### Equations

Every grid point calls the maneuver planner with its dates, so a point equals `propulsion.maneuvers` with those dates written in. The reported delta-v is the ideal one (escape plus flyby burns plus capture, no finite-burn loss), from the orbit before the maneuver with the dates removed. Departure points are $N_\mathrm d$ dates from $t_0$ over $S$ and arrival points are $N_\mathrm a$ dates from $t_0+T_\mathrm{min}$ over $S+(T_\mathrm{max}-T_\mathrm{min})$. Only points inside the flight-time band are solved, and an unsolvable point has no value.

![Departure and arrival date grid](../assets/figures/propulsion-porkchop.svg)

*Grid points inside the flight-time band sample the cost surface. Contours and the minimum are schematic.*

With departure $t_\mathrm d$ and arrival $t_\mathrm a$ (s), body orbit periods $P_1,P_2$ and the Hohmann time $T_\mathrm H$ of the patched-conic transfer (with flybys, from the written flight time):

```math
T_\mathrm{min}\le t_\mathrm a-t_\mathrm d\le T_\mathrm{max},\qquad
S_\mathrm{syn}=\left|\frac1{P_1}-\frac1{P_2}\right|^{-1},\qquad
(T_\mathrm{min},T_\mathrm{max})=(0.5,\,1.5)\,T_\mathrm H .
\tag{11}
```

The default span $S$ is $S_\mathrm{syn}$, and the minima are the best grid points. The minimised $J$ differs from the reported delta-v when a flyby is unpowered, which steers the search toward matching excess speeds:

```math
J=\Delta v_\mathrm{counted}+\sum_{k\in\text{unpowered}}\Delta v_{\mathrm{flyby},k}.
\tag{12}
```

Here $\Delta v_\mathrm{counted}$ is the escape, powered-flyby and capture burns, and the reported delta-v is $\Delta v_\mathrm{counted}$ without the unpowered terms. With up to three flybys, each grid point also optimises the flyby dates by a local compass search from even-lattice seeds, and the minimum is refined from up to the six lowest local minima of $J$ over all dates. The search is deterministic, and the minimum $C_3$ is unrefined. For each maneuver with written dates, `written` gives that point and its excess over the minima.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `windows[].grid` | date, various | `departures`, `arrivals`, and layers `delta_v` (m/s), `c3` (m²/s²), `v_inf_departure`, `v_inf_arrival` (m/s), `departure_declination` (rad); row-major, departure by arrival |
| `minimum_delta_v`, `minimum_c3`, `written` | various | The points, and the written point with its excess over the minima |
| Other outputs | | `span`, `synodic_period`, `hohmann_time`, `evaluated_cells`, `solved_cells`, `flyby_search`, `points` |

### Checks and verdicts

The search gives notes, not verdicts.

| Note | Meaning |
|---|---|
| `analytic_ephemeris` | Analytic series used; dates can move by days |
| `declination_above_inclination` | The minimum delta-V point exceeds the parking orbit plane’s declination limit $\min(i,\pi-i)$, so it needs a plane change outside the estimate |
| `minimum_at_grid_edge` | The minimum touches the grid edge or an unsolved point; a wider window could be lower |
| `written_dates_unsolved`, `written_flyby_infeasible` | Written dates cannot be solved, or a written flyby cannot turn enough |
| `unpowered_flyby_not_ballistic` | Best point still has an unpowered flyby burn above $10^{-3}$ m/s; reported delta-v is lower by that |
| `refinement_incomplete` | A refinement hit its cap |

### Worked example

The demo has no interplanetary maneuver, so `windows` is empty. The `MARS` copy (see `propulsion.maneuvers`; written dates 2028-12-10 and 2029-09-25) gives, with DE440:

| Quantity | Equation | Value |
|---|---|---|
| Hohmann time and band | (11) | $T_\mathrm H=22\,366\,454$ s, $T_\mathrm{min}=11\,183\,227$ s, $T_\mathrm{max}=33\,549\,680$ s |
| Synodic period, window | (11) | 67 385 828 s (779.9 d); 2027-11-16T00:51:26Z to 2030-01-03T23:08:34Z; departure spacing $67\,385\,828/99=680\,665$ s (7.88 d) |
| Grid points | | 2452 of 10 000 in the band, all solved |
| Minimum delta-v | | 5807.69 m/s, 2028-11-20T07:18:58Z to 2029-09-21T02:28:45Z, time of flight 26 334 587 s, $C_3=3040.587^2=9\,245\,169\ \mathrm{m^2/s^2}$ |
| Minimum $C_3$ | | 9 022 918 m²/s² ($3003.817^2$), 2028-11-28 to 2029-10-01, delta-v 5835.64 m/s |
| Written dates | | 6042.65 m/s, $C_3=12\,092\,443$: 234.95 m/s and 3 069 525 m²/s² above the minima |

### Limits

- The grid covers only the band and window given, and refinement is local, so the result is no proof of a global minimum. The model documentation reports 8.26, 7.95 and 7.97 km/s for 24, 60 and 100 steps on its flyby test case.
- Feasibility is judged with patched conics; the flyby bodies and options are those written, and the search does not choose bodies.
- Lambert arcs have zero revolutions; the analytic ephemeris can shift dates by days.

### Verification and source

`propulsion/launch_window/tests.rs` (`grid_points_equal_the_maneuvers_analysis_for_those_dates`, `minimum_c3_lies_in_the_hohmann_range`) checks the grid against `propulsion.maneuvers` and the bounds. Source: [launch_window.rs](../../crates/lib/analysis/src/propulsion/launch_window.rs), [grid.rs](../../crates/lib/analysis/src/propulsion/launch_window/grid.rs), [chain.rs](../../crates/lib/analysis/src/propulsion/launch_window/chain.rs).

## propulsion.orbit_history — Orbit history

### What it answers

Which orbit is the spacecraft in at each time of the nominal maneuver sequence, and how much does it weigh?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Initial orbit, epoch | Start times, altitudes (13) | Orbit segments | — |
| Maneuvers | | Series: altitude, inclination, mass | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Initial orbit and epoch | | date | Design orbit | required |
| Maneuvers | | | `maneuvers/`, in order | as for `propulsion.maneuvers` |

### Equations

The first maneuver starts at the epoch of the first orbit and each next one when the previous ends, with no waiting time. A maneuver that is not propagated ends after its transfer time and puts the spacecraft in an orbit with the target semi-major axis, eccentricity and inclination. The other elements (right ascension, argument of periapsis, mean anomaly) are those of the previous orbit advanced to that time, and the mass is the mass after the maneuver. A `propagated` maneuver adds one segment per saved state (about one per revolution, marked `thrusting`), then a final segment from the end elements (orbit-averaged for J2). A low-thrust transfer between bodies without dates (the spiral estimate) does not propagate the orbit: when its transfer time is known and positive, that time is a segment marked `estimated` that keeps the departure orbit as a placeholder, then the arrival segment follows; without a transfer time (for example when no thruster is given) there is no `estimated` segment and the arrival segment starts when the maneuver starts. A lookup at a time uses the last segment that started not later than it.

For a maneuver $j$ with transfer time $T_i$ for each earlier maneuver $i$ (the duration of the integration for a propagated one), the start time (s since the first epoch) and the altitudes (m) of a segment orbit are

```math
t_j=\sum_{i<j}T_i,\qquad h_\mathrm p=a(1-e)-R,\qquad h_\mathrm a=a(1+e)-R .
\tag{13}
```

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `history.segments[]` | s, various | Start time, maneuver, `thrusting`, mass, orbit |
| `maneuvers_end` | s | End of the last maneuver |
| `propagated` | | IDs of the propagated maneuvers |
| `series` | s, m, rad, kg | `altitude` (mean semi-major axis minus the radius), `inclination`, `mass` |

### Checks and verdicts

None. The analysis fails if the maneuver inputs are invalid.

### Worked example

`RAISE` takes 127 060.231 s of low-thrust burn, and `DEORBIT` is impulsive with zero transfer time. The program prints segment starts 0, 127 060.23098 and 127 060.23098 s.

| Quantity | Equation | Value |
|---|---|---|
| $t_2$, `maneuvers_end` | (13) | $127060.23098+0=127\,060.23098$ s |
| $h_\mathrm p$ ($a=6\,803\,137$ m, $e=0.025723$) | (13) | $6\,803\,137\times0.974277-6\,378\,137=250\,000$ m |
| $h_\mathrm a$ | (13) | 600 000 m |
| Mean altitude in the series | | 425 km |
| Masses at the segment starts | | 5.60728, 5.59432, 5.54800 kg |

### Limits

The history lists discrete analytic changes and sampled powered arcs. It does not schedule waits between maneuvers, and dated transfers count only through their transfer time.

### Verification and source

`propulsion/propagated_tests.rs::orbit_history_follows_the_propagated_raise` checks that the history follows the integrated raise; `history.rs` has a unit test of the lookup. Source: [orbit_history.rs](../../crates/lib/analysis/src/propulsion/orbit_history.rs), [history.rs](../../crates/lib/analysis/src/propulsion/history.rs).

## propulsion.propellant — Propellant

### What it answers

How much propellant must be loaded for the design sequence, how much remains unused, and does it fit in the tanks? When the load is written instead (a tank carries `propellant_mass`), how is it drawn down maneuver by maneuver, how much is left at the end, and does the sequence run out?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Dry mass, maneuvers | Design sequence (1), (2) | Usable propellant $m_\mathrm u$, residual $m_\mathrm r$ | `tank_volume` |
| Margin, residual fraction | Load, volume, margin (14) | Loaded propellant $m_\mathrm{load}$, `wet_mass` | `tank`, `density` |
| Tank volume, density | Draw-down per maneuver (15) | Volume margin $\mathcal R_V$, per-maneuver draws | `thruster`, `tank_unused` |
| Written load (optional) | Remaining, residual, surplus (16) | Used, remaining, usable surplus, surplus $\Delta v$ | `load_unwritten`, `propellant_exhausted`, `propellant_margin` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Dry mass, maneuvers | $m_\mathrm d$ | kg | `analysis.propulsion.dry_mass` or the part total; maneuver sequence | required |
| Margin, residual | $f_\mathrm{dv},f_\mathrm r$ | 1 | `analysis.propulsion.dv_margin`, `residual_fraction` | 0.10, 0.03 |
| Tank volume | $V$ | m³ | `tank_volume` of a `propellant_tank` part | required |
| Written load | $m_\mathrm{load}$ | kg | `propellant_mass` of a `propellant_tank` part (`fune set XE_TANK.propellant_mass "112 g"`) | absent: load what is needed |
| Propellant name, density | $\rho$ | kg/m³ | `propellant`, `propellant_density` of the tank; `propellant` of the thruster | density needed for the volume check |
| Thruster's tank | | | `tank` of a `propulsion_thruster` or RCS `thruster` part, or of any part a maneuver names as its `thruster` | unnamed: any tank with the same propellant |
| RCS unloading | | | As in `propulsion.dv_budget`, when an RCS thruster names a tank | optional |

### Equations

The design sequence applies (1) with the margin and the residual (see Common ground), the residual being the fraction $f_\mathrm r$ of the maneuver propellant left in tanks and lines. Propellants are grouped by name; with one name in the design, unnamed thrusters and tanks carry it.

A thruster that names a tank draws all its propellant there (an unknown tank is an error). One that names none draws from the tanks of its propellant that no thruster names (all if all are named), split by volume. The residual is added to each thruster's load, so a tank serving one thruster carries $(1+f_\mathrm r)$ times what it uses. RCS unloading propellant is included only when the RCS thrusters name a tank: the per-leg propellant is split by mass flow $F/v_\mathrm e$ to each thruster's tank, multiplied by $(1+f_\mathrm r)$ and added to the tank load (`unloading_propellant`), so to `loaded_propellant` and `wet_mass`. It is not in `usable_propellant`, `residual_propellant` or the mass sequence.

For the usable propellant $m_\mathrm u$ of the maneuvers (design mode), the residual $m_\mathrm r$, the unloading load $m_\mathrm{unl}$ (already times $(1+f_\mathrm r)$), and a tank's loaded mass $m_\mathrm{load}$, density $\rho$ and volume $V$:

```math
m_\mathrm r=f_\mathrm r\,m_\mathrm u,\qquad
m_\mathrm{load}=m_\mathrm u+m_\mathrm r+m_\mathrm{unl},\qquad
V_\mathrm{req}=\frac{m_\mathrm{load}}{\rho},\qquad
\mathcal R_V=\frac{V}{V_\mathrm{req}}-1 .
\tag{14}
```

`wet_mass` is the start mass $m_0$ (dry plus usable plus residual) plus the unloading load. Both the group and tank volume checks include the RCS unloading mass assigned to tanks. A group uses the first available density among its tanks. Each tank uses its own density. Per-tank verdicts apply when a thruster names a tank in the group.

**A written load.** When any tank has `propellant_mass`, the load in effect of a tank is that value (`load_basis` is `written`; otherwise `required` and everything above holds unchanged). The sequence starts from $m_0=m_\mathrm d+\sum m_\mathrm{load}$ (Common ground), so `loaded_propellant` is the sum of the written loads and `wet_mass` is $m_0$, unloading load included (the unloading propellant is part of the written load of the tank it goes to). Each design maneuver draws its propellant $m_{\mathrm p,i}$ from the tank its thruster names, or, for a thruster that names none, from the tanks of its propellant that no thruster names, split by volume (as above). The draw does not depend on the written amounts, so a tank can run out while another still holds propellant. With the cumulative draw $u_k(i)$ of tank $k$ after maneuver $i$ (the RCS unloading propellant, not part of the mass sequence, is drawn after the last maneuver):

```math
m_{\mathrm{rem},k}(i)=m_{\mathrm{load},k}-u_k(i),\qquad
m_{\mathrm{res},k}=f_\mathrm r\,u_k,\qquad
m_{\mathrm{sur},k}=m_{\mathrm{rem},k}-m_{\mathrm{res},k}=m_{\mathrm{load},k}-(1+f_\mathrm r)\,u_k .
\tag{15}
```

The residual keeps today's meaning: the fraction $f_\mathrm r$ of the propellant used (not of the load), so the load that just completes the sequence is $(1+f_\mathrm r)\,u$, the same as the back-computed load. The usable surplus $m_\mathrm{sur}$ is what is left beyond that; it is the margin of the load. The extra delta-v the surplus of a group would give at the end of the sequence is, with the end mass $m_\mathrm{end}=m_\mathrm d+\sum_k m_{\mathrm{rem},k}$ and the exhaust velocity $v_\mathrm e$ of the thruster that last drew from the group (zero when the surplus is zero or negative):

```math
\Delta v_\mathrm{sur}=v_\mathrm e\ln\frac{m_\mathrm{end}}{m_\mathrm{end}-m_\mathrm{sur}} .
\tag{16}
```

Without a written load the load is exactly $(1+f_\mathrm r)\,u$, so the remaining amount equals the residual and the surplus is 0. A tank without a density cannot be checked against its capacity (the `density` warning). The volume margin generalises to the load in effect: $\mathcal R_V=V/V_\mathrm{load}-1$ with $V_\mathrm{load}=m_\mathrm{load}/\rho$ (equal to (14) when the load is the required one; the verdict text then reads "loaded" instead of "needs").

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `nominal_propellant` | kg | Propellant of the nominal sequence |
| `usable_propellant`, `residual_propellant` | kg | Design propellant used, and left unused |
| `loaded_propellant`, `unloading_propellant`, `wet_mass` | kg | Total loaded (usable + residual + unloading load), its unloading part, and dry mass plus loaded |
| `groups[]`, `tanks[]` | kg, m³, 1 | Per propellant and tank: loads, volume, `capacity`, margin |
| `load_basis` | | `written` or `required`: where `loaded_propellant` comes from (also per group and tank) |
| `remaining_propellant`, `usable_surplus` | kg | Propellant left in the tanks after the sequence (unloading drawn), and what is left beyond the residual (0 without a written load; negative when short) |
| `groups[]`, `tanks[]`: `loaded_propellant` or `loaded`, `fill_ratio`, `used_propellant`, `remaining_propellant`, `residual_propellant`, `usable_surplus`; `groups[]`: `surplus_delta_v` | kg, 1, m/s | The load in effect, its ratio to the capacity, and the draw-down (15), (16). `required` and `required_volume` stay what the sequence needs |
| `uncounted_load` | | RCS unloading propellant that cannot be computed, for the tanks without a written load: the loaded and wet masses lack it (see the checks). Present only when there is some |
| `uncounted_use` | | The same for the tanks with a written load: the masses are settled, but the propellant used and remaining lack it. Present only when there is some |
| `maneuver_draws[]` | kg | Per maneuver: mass before and after, `drawn_propellant`, and per tank the amount drawn and the propellant left in it |

With a written load, `residual_propellant` is $f_\mathrm r\,m_\mathrm u$ (the unusable part), not the whole of what is left. The fields above are present with the same meaning without a written load.

### Checks and verdicts

The margin verdict is: violation below 0, warning below 0.10 (`TANK_MARGIN_WARNING`), otherwise pass.

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `tank_volume` (group, and per tank when thrusters name tanks or a load is written) | $\mathcal R_V$ | $\mathcal R_V<0$ (a written load above the capacity) | $\mathcal R_V<0.10$ |
| `propellant_exhausted` (written load) | $m_\mathrm{sur}$ | A tank is short: the first maneuver whose cumulative draw $(1+f_\mathrm r)\,u_k(i)$ exceeds the load is named with the shortfall (or the unloading propellant, if only it does) | — |
| `propellant_margin` (written load) | $m_\mathrm{load}/((1+f_\mathrm r)\,u)-1$ | — | Below 0.10 (`PROPELLANT_MARGIN_WARNING`) |
| `load_unwritten` (written load) | — | A tank that needs propellant has no `propellant_mass` while another tank has | — |
| `tank` | — | Propellant needed but no tank holds it | — |
| `density` | — | — | No tank has a density; volume not checked (also for a written load) |
| `thruster` | — | — | A maneuver has no thruster; no propellant computed |
| `tank_unused` | — | — | Thrusters name tanks, but none names this one |
| `unloading_tank` | — | — | An RCS thruster names a tank, but its unloading propellant cannot be computed, or no phase unloads with the RCS |

**When the unloading propellant cannot be computed.** An RCS thruster that names a tank puts its unloading propellant in that tank. If the propellant is unknown, it is not taken as 0. The output gives the thrusters, their tanks and the `reason` (`inputs_missing`: `aocs.rw_unloading` lacks inputs for a phase; `no_duration`: neither the phases nor the mission have a duration; `not_unloadable`: no thruster can dump the momentum in the `uncounted_phases` listed; the list is empty when no phase has a duration, because the whole mission is then one leg). With `inputs_missing` and `no_duration` this covers every RCS thruster that names a tank, and with `not_unloadable` every one available in those phases (or in the mission), because which of them would fire is unknown. What follows depends on whether the tank has a written load (`propellant_mass`).

A tank without one (`uncounted_load`): the masses above lack this propellant, also when other tanks have a written load. Verdicts that a larger propellant mass could worsen are then a warning instead of `ok` (`tank_volume` of those tanks, for example; a violation stays one, and the margin is unchanged). The [launch analyses](structure.md) and [`orbit.decay`](orbit.md#orbitdecay--drag-decay-and-station-keeping) do the same and add the check `unloading_propellant`. When the written loads alone settle their mass (some tank has one, or there is no maneuver) and `propulsion.propellant` cannot be computed, the launch analyses still run and warn for the tanks without a load that an RCS thruster names, or may name if its `tank` is unreadable (`reason` = `propellant_not_computed`), unless that propellant is known to be 0. `orbit.decay` without a propulsion thruster does the same. Verdicts that do not depend on mass, such as the stowed envelope, are unaffected. The mass budget has no checks: it lowers the verdict of the wet total and gives the value of `uncounted_load` in `propellant.uncounted_unloading`.

A tank with a written load (`uncounted_use`): the masses are settled, so the mass budget, the launch analyses and `orbit.decay` do not warn. Only the margin and the propellant left at the end of life are not confirmed: `propellant_margin` is a warning instead of `ok`, and [`propulsion.mass_properties`](#propulsionmass_properties--mass-properties-with-propellant) adds the check `unloading_propellant`.

When the inputs are complete and the momentum can be dumped in every phase, a thruster that does not fire counts as 0. So does an RCS that no phase unloads with.

### Worked example

Default margin 0.10 and residual 0.03, $m_\mathrm d=5.548$ kg, $v_\mathrm e=11\,767.98$ m/s, nominal $\Delta v=125.06372$ m/s. From (2), $m_\mathrm u=m_\mathrm d\phi/(1-f_\mathrm r\phi)$ with $\phi=e^x-1$, $x=\Delta v_\mathrm{design}/v_\mathrm e$.

| Quantity | Equation | Value |
|---|---|---|
| Design $\Delta v$, $x$, $\phi$ | | $1.1\times125.06372=137.57010$ m/s, 0.0116902, 0.0117588 |
| $m_\mathrm u$ | (2) | $5.548\times0.0117588/(1-0.03\times0.0117588)=0.0652609$ kg (program 0.06526085655) |
| $m_\mathrm r$ | (14) | $0.03\,m_\mathrm u=0.0019578$ kg (program 0.00195782570) |
| $m_\mathrm{load}$ | (14) | 0.06721868 kg |
| $V_\mathrm{req}$ for `XE_TANK` (xenon, 1400 kg/m³, 80 mL) | (14) | $0.06721868/1400=4.80133\times10^{-5}$ m³ |
| $\mathcal R_V$ | (14) | $8\times10^{-5}/4.80133\times10^{-5}-1=0.66620$, a pass |
| `wet_mass` | | 5.61521868 kg |

**With a written load.** Write the full tank, `fune set XE_TANK.propellant_mass "112 g"` (80 mL × 1400 kg/m³; the capacity is 0.112 kg), on the same design. The sequence starts from $m_0=5.548+0.112=5.660$ kg, the same $\Delta v_\mathrm{design}$ and $v_\mathrm e$ as above. The heavier start costs more propellant for the same delta-v.

| Quantity | Equation | Value |
|---|---|---|
| End mass | (1) | $m_\mathrm{end}=5.660\,e^{-137.5701/11\,767.98}=5.594219$ kg |
| $m_\mathrm u$ | (1) | $5.660-5.594219=0.065781$ kg (program 0.06578131), against 0.065261 kg back-computed |
| $m_\mathrm{rem}$ | (15) | $0.112-0.065781=0.046219$ kg |
| $m_\mathrm{res}$, $m_\mathrm{sur}$ | (15) | $0.03\times0.065781=0.001973$ kg, $0.046219-0.001973=0.044245$ kg |
| $\Delta v_\mathrm{sur}$ | (16) | $11\,767.98\ln(5.594219/5.549974)=93.44$ m/s |
| $\mathcal R_V$ | (14) | $0$: a full tank, a warning (below 0.10) |
| `wet_mass` | | 5.660 kg, against 5.615 kg back-computed |

By maneuver, `maneuver_draws` lists RAISE drawing 0.014385 kg (0.097615 kg left) and DEORBIT drawing 0.051397 kg (0.046219 kg left). Writing the back-computed load (0.06721868 kg) returns the back-computed numbers, with the remaining amount equal to the residual and the surplus 0.

### Limits

- Volume and bulk density are taken as written; there is no ullage, pressurant, temperature or tank shape.
- With a written load the draw from tanks that share a propellant is split by volume, not by what each tank holds, and a tank that runs out is reported rather than redistributed. The mass sequence carries on with the propellant it needs (the remaining amount then goes negative). The unloading propellant is drawn from the written load after the last maneuver and, as before, is not subtracted in the mass sequence.
- Without a named tank, RCS unloading propellant is in no tank and appears only as delta-v in `propulsion.dv_budget`.

### Verification and source

`propulsion/tests.rs` (`propellant_with_margin_and_residual_by_hand`) and `propulsion/tank_tests.rs` check the loads and margins. `propulsion/load_tests.rs` follows a written load step by step (masses, draws, remaining, surplus delta-v), the limit with the written load equal to the back-computed one, the shortfall of a short load, two tanks named by two thrusters and the volume split. Source: [propellant.rs](../../crates/lib/analysis/src/propulsion/propellant.rs), [load.rs](../../crates/lib/analysis/src/propulsion/load.rs), [tank_use.rs](../../crates/lib/analysis/src/propulsion/tank_use.rs), [tank_group.rs](../../crates/lib/analysis/src/propulsion/tank_group.rs), [tank_load.rs](../../crates/lib/analysis/src/propulsion/tank_load.rs), [load_checks.rs](../../crates/lib/analysis/src/propulsion/load_checks.rs), [unloading.rs](../../crates/lib/analysis/src/propulsion/unloading.rs).

## propulsion.thruster_usage — Thruster usage

### What it answers

Does the design sequence use more impulse, firing time or firings than each thruster is rated for?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Design sequence | Time, impulse, margin (15) | Total impulse $J$ | `total_impulse` |
| Ratings | | Firing time $T$ | `firing_time` |
| Minimum impulse bit | | Firings | `firings` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Design sequence | | | As in `propulsion.propellant` | required |
| Ratings | | N·s, s, count | `rated_total_impulse`, `rated_firing_time`, `rated_firings` of the thruster part | optional |
| Minimum impulse bit | | N·s | `min_impulse_bit` | shown only |

### Equations

For `propagated` maneuvers the analysis uses the firing time and propellant integrated in the nominal sequence, including the effect of constraints such as sunlight or duty cycle. For other methods it uses the design sequence with the delta-v margin and the burn time from (1). A firing is one burn of an `impulsive` or `finite_burn` maneuver; a `low_thrust` or `propagated` maneuver counts as one continuous firing. A maneuver without a thruster is not counted for any thruster. For the burns $i$ of a thruster, with propellant $m_{\mathrm p,i}$ and burn time $t_{\mathrm b,i}$:

```math
T=\sum_it_{\mathrm b,i},\qquad J=FT=\sum_im_{\mathrm p,i}v_\mathrm e,\qquad
\mathcal R=\frac{Q_\mathrm{rated}}{Q_\mathrm{used}}-1 .
\tag{15}
```

$J$ is the total impulse (N·s), $T$ the cumulative firing time (s), and $Q$ stands for $J$, $T$ or the firing count.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `thrusters[].total_impulse`, `firing_time`, `firings` | N·s, s, count | Use by thruster |
| `*_margin`, `checks` | 1 | Margins and verdicts |
| `maneuvers`, rated values, `min_impulse_bit` | | Maneuvers using the thruster; ratings |

### Checks and verdicts

The checks are labelled "Total impulse", "Cumulative burn time" and "Number of burns". If the rating is absent there is no check; if the use is zero the margin is undefined and the check passes.

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `total_impulse`, `firing_time`, `firings` | $\mathcal R$ | $\mathcal R<0$ | $0\le\mathcal R<0.25$ (`RATING_MARGIN_WARNING`) |

### Worked example

`EPT` ($F=0.0012$ N, $I_\mathrm{sp}=1200$ s) fires for both maneuvers; the design propellant is 0.06526086 kg.

| Quantity | Equation | Value |
|---|---|---|
| $T$ | (15) | $0.06526086\times11767.98/0.0012=639\,990.38$ s (program 639 990.37892) |
| $J$ | (15) | $0.0012\times639\,990.38=767.98845$ N·s, with two firings |
| $\mathcal R$ (impulse, rated 2500 N·s) | (15) | $2500/767.98845-1=2.25526$ |
| $\mathcal R$ (time, rated $7.2\times10^6$ s) | (15) | $7.2\times10^6/639\,990.38-1=10.2502$ |
| $\mathcal R$ (firings, rated 5000) | (15) | $5000/2-1=2499$, all pass |

### Limits

The estimate is cumulative. It does not resolve pulses inside a continuous burn or rate thermal cycles, and a ratings margin is not a lifetime prediction. `min_impulse_bit` is only shown.

### Verification and source

`propulsion/tests.rs::thruster_usage_against_ratings` checks the sums and margins. `propulsion/propagated_tests.rs::thruster_usage_uses_integrated_firing_time_and_propellant` checks a sunlit-only raise against the integrated time and checks impulse from propellant times exhaust velocity. Source: [thruster_usage.rs](../../crates/lib/analysis/src/propulsion/thruster_usage.rs), [sequence.rs](../../crates/lib/analysis/src/propulsion/sequence.rs).

## propulsion.mass_properties — Mass properties with propellant

### What it answers

Mass, centre of mass and inertia of the spacecraft with the tanks loaded (beginning of life, BOL) and after the planned propellant has been used (end of life, EOL).

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Dry parts | Mass, centre of mass, inertia (16) | Mass, centre of mass, inertia at BOL and EOL | `tank_position` |
| Tank loads | | Principal moments and axes | |
| Tank position | | Centre-of-mass shift `com_shift` | |
| Joints, ranges | Sweep over the range | Envelope over each joint range | `joint_envelope_*` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Dry parts | $m_i,\mathbf r_i,\mathbf I_i$ | kg, m, kg·m² | Part mass properties of the effective configuration (as `structure.mass_properties`) | required |
| Tank loads | | kg | `propulsion.propellant`, `tanks[].loaded` and `tanks[].remaining_propellant` | computed |
| Tank position | $\mathbf r_\mathrm t$ | m | Centre of mass of the tank part | dry centre of mass, with a warning |

### Equations

Each tank holds its load as a point mass at the centre of mass of the tank part. The part total of the dry items, not `analysis.propulsion.dry_mass`, is the dry mass here. At BOL each tank has its loaded mass (`tanks[].loaded` of `propulsion.propellant`: the written load, or the maneuvers and unloading it needs). At EOL each tank holds its remaining propellant (`tanks[].remaining_propellant`). Without a written load this is the tank load multiplied by one ratio, the residual divided by the loaded maneuver propellant, $m_\mathrm r/(m_\mathrm u+m_\mathrm r)$ (zero if there is no maneuver propellant); the unloading load is scaled by the same ratio. With a written load it is the load minus what the tank was drawn for (15), surplus included. For BOL and EOL a point-mass item `<tank>:propellant` is added for each tank with a positive load, and (16) is recomputed.

For items $i$ (the dry parts and the propellant point masses), with total mass $M$, centre of mass $\mathbf r_\mathrm{CM}$, offsets $\mathbf d_i=\mathbf r_i-\mathbf r_\mathrm{CM}$ and the identity $\mathbf 1$ (inertia tensors in kg·m² about the centre of mass), where $\mathbf I_i$ is the own inertia of an item, rotated into the body frame (a box inertia for an item with a size, a given tensor, or zero for a point mass):

```math
M=\sum_im_i,\qquad
\mathbf r_\mathrm{CM}=\frac{\sum_im_i\mathbf r_i}{M},\qquad
\mathbf I=\sum_i\left[\mathbf I_i+m_i\left(\lVert\mathbf d_i\rVert^2\mathbf 1-\mathbf d_i\mathbf d_i^\mathsf T\right)\right].
\tag{16}
```

The last term is the parallel-axis theorem. The principal moments and axes come from the eigen decomposition of the symmetric tensor, and the shift is the norm of the difference of the BOL and EOL centres of mass.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `dry`, `bol`, `eol` | kg, m, kg·m² | Total mass, centre of mass, tensor, principal moments and axes |
| `tanks[]` | kg, m | `bol`, `eol` and `position` of each propellant point mass |
| `com_shift` | m | Distance between the BOL and EOL centres of mass |
| `joint_sweeps` | m, kg·m², rad | `dry`, `bol` and `eol`: for each joint, the envelope of the centre of mass and the principal moments over its range, as in `structure.mass_properties`. A tank on a jointed part carries its propellant with it. Each also carries `largest_principal_spread`, the sample with the largest difference of principal moments. With several joints, `dry_combination`, `bol_combination` and `eol_combination` give the envelope with the joints moved together (`joint_combination` of `structure.mass_properties`). Absent when no part has a joint |

### Checks and verdicts

There is no mass-property limit here.

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `tank_position` | — | — | A tank is not among the mass-properties items |
| `unloading_propellant` | — | — | Some RCS unloading propellant [cannot be computed](#propulsionpropellant--propellant). Without a written load the loaded mass lacks it; with a written `propellant_mass` the loaded mass is known, but the propellant left at the end of life is not confirmed |
| `joint_envelope_dry`, `_bol`, `_eol` | — | — | — (verdict `ok`: the range, the samples and the largest change of a principal moment, per joint) |
| `joint_envelope_combined_dry`, `_bol`, `_eol` | — | — | — (verdict `ok`, with several joints: the result with the joints moved together and the step of the combinations) |

### Worked example

The demo has 5.548 kg of dry mass with its centre at $(1.2372,\,6.5762,\,-2.6671)$ mm. `XE_TANK` is at $(0,\,0.06,\,-0.09)$ m and carries 0.06721868 kg at BOL and 0.00195783 kg at EOL (ratio $0.0019578/0.0672187=0.029126=0.03/1.03$).

| Quantity | Equation | Value |
|---|---|---|
| BOL mass | (16) | $5.548+0.06721868=5.61521868$ kg |
| BOL $y$ | (16) | $(5.548\times0.0065762+0.06721868\times0.06)/5.61521868=0.0072157$ m |
| EOL mass, $y$ | (16) | 5.549957826 kg, 0.0065950 m |
| Shift | | $\lVert\mathbf r_\mathrm{BOL}-\mathbf r_\mathrm{EOL}\rVert=0.001189512$ m |

The program prints these masses and $y$ values.

### Limits

The point-mass model omits the fluid distribution, slosh and the change of the fill geometry. The tank hardware is part of the dry items, and a tank's propellant has no inertia of its own. The joint envelope is the one of `structure.mass_properties` (the same function, with the propellant points added, which move with their tank): each joint is swept alone and several joints also in combination, a `fixed` joint is applied at its angle, and the step error is as described there.

### Verification and source

`propulsion/mass_properties.rs::bol_and_eol_center_of_mass_by_hand` checks the centres with a hand formula and the ratio 0.03/1.03, and `propulsion/tank_tests.rs::center_of_mass_with_two_tanks_at_different_positions` checks two tanks. Source: [mass_properties.rs](../../crates/lib/analysis/src/propulsion/mass_properties.rs), [structure mass properties](../../crates/lib/analysis/src/structure/mass_properties.rs).

## References

- D. A. Vallado, *Fundamentals of Astrodynamics and Applications*, 4th ed., 2013 (vis-viva and combined burns §6.3 and §6.4, Lambert's problem, Algorithm 58 and Example 7-5, interplanetary transfers §12.4).
- H. D. Curtis, *Orbital Mechanics for Engineering Students*, 3rd ed., 2014 (Algorithm 5.2, Examples 5.2 and 8.8, patched conics §8.6 to §8.10).
- T. N. Edelbaum, "Propulsion Requirements for Controllable Satellites", *ARS Journal* 31(8), 1961.
- H. M. Robbins, "An Analytical Study of the Impulsive Approximation", *AIAA Journal* 4(8), 1966.
