# AOCS analyses

The attitude and orbit control system (AOCS) analyses answer four questions in concept design. Does a sensor look at the Sun, the central body or the Moon too closely? How long does a slew take? How fast do disturbance torques fill the reaction wheels? How long does it take to empty them again? FoV means field of view, RW means reaction wheel, MTQ means magnetorquer, and RCS means reaction control system (thrusters).

| ID | Purpose | Main inputs | Main outputs |
|---|---|---|---|
| `aocs.sensor_fov` | Find body intrusions into exclusion angles | Orbit, attitude law, sensor axes, exclusion angles | Minimum angles, intrusion windows |
| `aocs.slew_time` | Time a rest-to-rest slew | Inertia, wheels, slew angle | Limiting axis and rate profile |
| `aocs.rw_unloading` | Estimate momentum accumulation and the unloading interval | Orbit, attitude law, wheel limits, disturbance inputs | Capacity, cyclic amplitude, secular drift, unloading interval |
| `aocs.unload_time` | Time a momentum dump | Wheel limits, orbit, MTQs or thrusters | Torque, time and propellant |

## Common ground

### Frames, cases and sampling

Frames and time follow the [orbit conventions](orbit.md#common-ground). ECI is the inertial frame centred on the central body, and the body frame rotates with the spacecraft. Part directions such as `boresight` or `spin_axis` are written in the part frame and rotated into the body frame through the mount chain of the configuration in effect (the phase's configuration of the case, else the base), which also supplies placements and mass properties.

The mode of the analysis case selects the attitude law. `aocs.rw_unloading` and `aocs.sensor_fov` use `analysis.common.default_case` when no case is given. The case's beta angle replaces the RAAN of the orbit in the time-domain analyses and in the field average of `aocs.unload_time`. `aocs.slew_time` needs no orbit. The time-domain analyses sample the orbit with step $\max(30, P/200)$ s, where $P$ is the orbit period in s.

The AOCS mode view runs the attitude-dependent analyses with each mode's attitude law. A mode without a law reports missing inputs for the reaction-wheel and sensor field-of-view analyses. The CLI exits with code 1 if any displayed analysis has missing inputs, failed to run, or returns a violation. In a design without modes no analysis is displayed; the view then lists only the inputs of `aocs.rw_unloading`, `aocs.unload_time` and `aocs.sensor_fov` that are written but cannot be read (for example an unknown unit), a movable joint whose axis is zero or whose range cannot be swept (not finite, min not below max, or wider than four turns), and a value of the default case that can be read but does not apply to its orbit (for example `sun_distance` on an orbit around the Earth), and exits with code 1 if there are any. The `sun_distance`, `beta` and `epoch` of the default case are read even when the orbit cannot be built (for example no altitude is written). Whether `epoch` lies inside the span of a one-off trajectory is checked only when the trajectory can be built. The view only checks the inputs: it does not propagate the orbit numerically or sweep the joints, so a failure of that work itself appears only when the analysis runs.

| Analysis | Span |
|---|---|
| `aocs.rw_unloading` | Three orbits. One orbit around the Sun. The whole span of a one-off trajectory ($P$ = span) |
| `aocs.sensor_fov`, field average of `aocs.unload_time` | One orbit, or the span of a one-off trajectory |

### Attitude laws

The law of each mode is set in `analysis/aocs.toml` as `analysis.aocs.law.<MODE>.*`. A phase can replace the whole entry of a mode with `phases.<ID>.law.<MODE>.*`. The key `law` is required. The other keys are optional vectors in the body frame (or a quaternion), or names from a fixed vocabulary.

| `law` | Keys | Defaults | What it does |
|---|---|---|---|
| `sun_pointing` | `axis`, `secondary`, `secondary_reference`, `secondary_target` | +Z, +X, `orbit_normal` | `axis` points at the Sun. `secondary` is turned as close as possible to the secondary reference (by default the orbit normal $\hat{\mathbf n}=\mathbf r\times\mathbf v/\lVert\mathbf r\times\mathbf v\rVert$) |
| `nadir_pointing` | `axis`, `along_track`, `secondary_reference`, `secondary_target` | +Z, +X, `velocity` | `axis` points at the centre of the central body. `along_track` is turned as close as possible to the secondary reference (by default the inertial velocity $\mathbf v$) |
| `body_pointing` | `target`, `axis`, `secondary`, `secondary_reference`, `secondary_target` | (`target` required), +Z, +X, `velocity` | `axis` points at the body `target`. `secondary` is turned as close as possible to the secondary reference. With `target` equal to the central body the result is exactly that of `nadir_pointing` with the same axes and reference |
| `inertial` | `orientation` | identity quaternion $(w,x,y,z)=(1,0,0,0)$ | The body axes stay fixed relative to ECI. It has no secondary axis, so a written `secondary_reference` is not read (it does not need a `secondary_target`) |

`target` and `secondary_target` are bodies, with the same names as the orbit's `central` (`earth`, `moon`, `sun`, `mercury`, `venus`, `mars`, `jupiter`, `saturn`, `uranus`, `neptune`). `secondary_reference` is one of:

| `secondary_reference` | Direction the secondary axis is brought closest to |
|---|---|
| `sun` | From the spacecraft to the Sun |
| `orbit_normal` | $\hat{\mathbf n}$ |
| `velocity` | The inertial velocity $\mathbf v$ |
| `body` | From the spacecraft to the body `secondary_target` |

Writing `secondary_reference` is optional: each law keeps the reference of the table above when it is absent, so existing files and their results do not change. `along_track` stays the name of the secondary body axis of `nadir_pointing` even when another reference is chosen (it is not renamed, so existing files keep their meaning); `sun_pointing` and `body_pointing` use `secondary`. A key that the law does not use (for example `target` on `sun_pointing`, or `axis` on `inertial`) and a reference that points at the same body as the primary axis are check warnings (`setting.law_key`). A missing `target`, or a missing `secondary_target` for `body`, is a missing input of the analyses that read the law.

![Nadir-pointing law along a circular orbit](../assets/figures/aocs-attitude.svg)

*Under the nadir law the primary axis follows the local vertical and the secondary axis follows the velocity, so the body turns once per orbit and the third axis stays along the orbit normal.*

The two-vector laws use the TRIAD construction (`sat_astro::attitude::align_two_axes`). For a primary vector $\mathbf a$ and a secondary vector $\mathbf b$:

```math
\hat{\mathbf x}=\hat{\mathbf a},\qquad
\hat{\mathbf y}=\frac{\hat{\mathbf x}\times\mathbf b}{\lVert\hat{\mathbf x}\times\mathbf b\rVert},\qquad
\hat{\mathbf z}=\hat{\mathbf x}\times\hat{\mathbf y}.\tag{1}
```

The body triad is built from the two body axes (`axis`, and `secondary` or `along_track`) and the reference triad from the direction of the primary target and the secondary reference. The rotation maps the first onto the second, so the primary axis is matched exactly and the secondary only in its component perpendicular to the primary: the secondary body axis lies in the plane of the two reference directions, on the side of the secondary reference. For a circular orbit under the demo's `MISSION` law (`axis` = +Z, `along_track` = +Y), +Z points to nadir, +Y along the velocity and +X along the orbit normal.

The direction from the spacecraft to a body $B$ at time $t$ is the position of $B$ relative to the central body (from the ephemeris of the epoch of the sample) minus the position $\mathbf r$ of the spacecraft relative to the central body:

```math
\hat{\mathbf d}_B=\frac{\mathbf p_B(t)-\mathbf p_C(t)-\mathbf r}{\lVert\mathbf p_B(t)-\mathbf p_C(t)-\mathbf r\rVert}.\tag{1a}
```

$\mathbf p_C$ is the position of the central body, and for $B=C$ the numerator is $-\mathbf r$ (the nadir direction). The Sun direction of the sample is the same quantity for the Sun.

**Degenerate geometry.** TRIAD is undefined when the secondary reference is parallel to the primary direction (for example the Sun along the orbit normal at $\beta=\pm90^\circ$, the velocity along the nadir on a radial path, or a target and a reference that point at the same body). Every law handles this in one place (`attitude::pick_secondary`): a reference is used only if the sine of the angle between it and the primary direction is more than $10^{-6}$. Otherwise the first usable one of the following replaces it, and the last resort is any direction perpendicular to the primary.

| Secondary reference | Replaced by, in order |
|---|---|
| `orbit_normal` | The velocity direction |
| `velocity` | $\hat{\mathbf n}\times\hat{\mathbf d}$, with $\hat{\mathbf d}$ the primary direction (in the orbital plane, perpendicular to the primary) |
| `sun`, `body` | The orbit normal, then the velocity direction |

The replacement does not change the primary axis, so the pointing of the primary axis stays exact at every sample.

Pointing at a ground station, and antenna pointing loss derived from the attitude, are not part of these laws yet.

**Worked example (`attitude::tests::slew_between_sun_and_body_pointing_is_the_hand_rotation_angle`).** Take a circular orbit with $\mathbf r=(7000,0,0)$ km and $\mathbf v=(0,7.5,0)$ km/s about the Earth, so that $\hat{\mathbf n}=+Z$, and the Sun along $+Y$. With `axis` = +Z and `secondary` = +X, `sun_pointing` maps the body axes $(X,Y,Z)$ to $(Z,X,Y)$ of ECI: the primary $+Z\to+Y$, the secondary $+X\to+Z$ (the orbit normal, already perpendicular to the Sun), and $Y=Z\times X\to Y\times Z=X$. `body_pointing` at `earth` with the same axes (reference `velocity`) maps $(X,Y,Z)$ to $(+Y,-Z,-X)$: the primary $+Z\to-X$ (nadir), the secondary $+X\to+Y$ (velocity), and $Y\to(-X)\times Y=-Z$. The rotation from the first attitude to the second maps $X\to-Z$, $Y\to-X$, $Z\to Y$. Its matrix has trace 0, so the rotation angle is $\arccos((0-1)/2)=120^\circ$, the value the test checks against `Quat::angle_to`.

A lunar orbiter is a second check (`orbit::central_tests::lunar_orbiter_pointing_at_the_earth`). With `body_pointing`, `target = "earth"`, `axis` = +Z, `secondary` = +X and `secondary_reference = "sun"`, the body +Z satisfies $\hat{\mathbf z}\cdot\hat{\mathbf d}_\mathrm{Earth}=1$ at every sample. The Sun in the body frame is $(\sin\varphi,0,\cos\varphi)$ with $\varphi$ the angle between the Sun and the Earth as seen from the spacecraft, while `nadir_pointing` (the Moon's centre) gives the Sun's +Z component $-\hat{\mathbf r}\cdot\hat{\mathbf s}$.

### Wheels and directional capacity

Parts with role `reaction_wheel` supply `spin_axis` (part frame), `max_momentum` $h_{\max,i}$ in N·m·s and `max_torque` $\tau_{\max,i}$ in N·m. The setting `analysis.aocs.usable_momentum_fraction` $\kappa$ (default 0.8, in $(0,1]$) gives the usable momentum $h_i=\kappa\,h_{\max,i}$. Any number of wheels is allowed if their axes span three dimensions. A part with `count` $N>1$ stands for $N$ identical wheels on the same axis: for the attitude and unloading-frequency analyses it enters as $N$ separate wheels with the unit values (named `<part>#1` to `<part>#N` in the results), so the matrix $W$ below has one column per unit and the capacity equals that of $N$ separate parts. The unloading time uses the largest single wheel, so `aocs.unload_time` keeps the unit value. With a `redundancy` other than none, only the active units count, as the `active` of the case's mode says (all units if omitted); a part with no unit in use in the mode (for example a cold `active = 0`) is left out, and `active` above `count` is reported as a missing input. This holds for `aocs.unload_time` too, which keeps one unit's value for each wheel part with a unit in use. Magnetorquers and thrusters follow the same rule: the dipole of $N$ units adds along the common axis, and the thrust of $N$ units is $N$ times the unit thrust (torque, force and propellant flow are linear in the number of units); a magnetorquer or thruster with no unit in use is left out. The values of a part left out are not read, so a missing or unreadable value on it is not reported; a thruster is left out only when it has no unit in use both in the mode and under the mode's eclipse override, since it may fire only in eclipse, and a warm spare in the firing state still fires (with `active = 0` it stays in the thrust-error disturbance, though it adds nothing to the unloading thrust). A reaction wheel part expands into one wheel per unit, so a part with more than 256 units in use is reported as a missing input on its `count` instead of being expanded. When magnetorquer or thruster parts exist but none of them has a unit in use in the mode, `aocs.unload_time` reports a missing input (no magnetorquer or thruster in use) instead of an empty result. With $W$ the $3\times N$ matrix of unit spin axes, a body-frame vector $\mathbf b$ (momentum or torque) is shared among the wheels with the minimum-norm solution:

```math
\mathbf q=W^+\mathbf b,\qquad W^+=W^\mathsf T(WW^\mathsf T)^{-1},\qquad q_i=\hat{\mathbf a}_i\cdot(WW^\mathsf T)^{-1}\mathbf b .\tag{2}
```

For a unit direction $\hat{\mathbf d}$ the shares $q_i$ are dimensionless, and the largest momentum that can be stored along $\hat{\mathbf d}$ is reached when the first wheel hits its limit:

```math
H_\mathrm{cap}(\hat{\mathbf d})=\min_{i:\,|q_i|>10^{-15}}\frac{h_i}{|q_i|}.\tag{3}
```

The same function with $\tau_{\max,i}$ in place of $h_i$ gives the torque available along a direction. For three orthogonal wheels with $h_i=0.016$ N·m·s, the direction $(1,1,1)/\sqrt3$ gives $q_i=1/\sqrt3$ and $H_\mathrm{cap}=0.016\sqrt3$ N·m·s (a unit test of `wheels.rs`).

### What the attitude analyses take from a joint's range

A part with a `[joint]` moves, and so do the inertia and the centre of mass. `structure.mass_properties` reports the envelope over each joint's range ([structure.md](structure.md)); the attitude analyses do not read the written pose for these quantities but the value from that envelope that makes the result larger or slower. The choice is made in one place (`sat_analysis::structure::mass_properties::attitude`).

| Used by | Quantity | Value taken | Why it is conservative |
|---|---|---|---|
| `aocs.slew_time` | Moment of inertia about body $X$, $Y$, $Z$ | The largest diagonal term of $\mathbf J$ over the range, for each axis | The slew time grows with $J=\hat{\mathbf e}^\mathsf T\mathbf I\hat{\mathbf e}$; the analysis evaluates the three body axes |
| Gravity gradient (`aocs.rw_unloading`) | Inertia tensor | The tensor of the sample where $\lambda_3-\lambda_1$ is largest | The torque (6) scales with the difference of principal moments |
| Aerodynamic and solar-pressure torque, thrust error (`aocs.rw_unloading`) | Centre of mass | The corner of the centre-of-mass box (the per-axis minimum and maximum over the range, with the written pose) with the largest torque | The torque is linear in the arm, so the largest is at a corner. For a surface the arm is the written offset from the written-pose centre of mass; the centre of pressure is fixed in the body, so it becomes $\mathbf l+(\mathbf r_{\mathrm{cm},0}-\mathbf r_{\mathrm{cm}})$, and the corner maximises $\lVert\mathbf l\times\hat{\mathbf f}\rVert$ with $\hat{\mathbf f}$ the force direction. For the thrust error, the corner maximises $\lVert\sum f_i(\mathbf r_i-\mathbf r_{\mathrm{cm}})\times\mathbf F_i\rVert$ |

Each result then carries an information check (`joint_envelope_inertia` for the slew time; `joint_envelope_gravity_gradient` and `joint_envelope_arm` for the unloading frequency) that names the joint, says that the worst value over its range was used, the angle at which it occurs and the written-pose value. The value is taken only if it is larger than the written-pose value; if the range changes nothing the check says so. A `fixed` joint is not swept: it is applied at its `angle` to the mass properties, the thrusters and the part boxes alike, and adds no check. If it has a `range`, an angle outside it is a missing input: for the slew time and the unloading frequency on any `fixed` joint, as in `structure.mass_properties`, and for `aocs.unload_time` only on a joint that moves a thruster the mode does not leave idle and, if thrusters take part in the unloading, on a joint that moves a part with a mass. A thruster is idle when, both in sunlight and in eclipse, no unit of it is active and no warm spare is in the firing state; one that is not idle is checked even if the unloading does not count its thrust. If every thruster is idle, no joint is checked. Below, the written pose includes that angle. With several joints, the worst value is searched with the joints moved together, on a grid of angle combinations. The check then names the angle of every joint that is turned, and `joint_envelope_combined` gives the step of the combinations. The gravity-gradient choice is the sample with the largest principal-moment difference; the torque also depends on how the principal axes are oriented to the local vertical, so it is not an upper bound for every orientation of the tensor. The envelope of one joint is found on a grid of at most 5°, so a sampled extremum can be a little smaller than the true one (the step error in [structure.md](structure.md)). `aocs.unload_time` and the RCS part of `aocs.rw_unloading` keep the written-pose centre of mass (see their limits).

**Panel on a drive.** Take the bus-and-panel design of [structure.md](structure.md) (the panel on a drive) with the demo wheels ($H=0.008$ N·m·s, $\tau=0.001$ N·m) and a 90° slew. The moment about $X$ is $0.088333$ kg·m² at the written pose and $3.705$ kg·m² at $\theta=\pm90°$; about $Y$ the written $3.6675$ is the largest, and about $Z$ it is $3.740833$. Both $X$ values give a trapezoid ($H^2/(J\tau)=0.72$ and $0.017$ rad, below $\pi/2$), $T=\theta J/H+H/\tau$: $25.344$ s at the written pose and $735.475$ s with the envelope. The principal-moment difference is $3.740833-0.088333=3.6525$ kg·m² at $\theta=0$ and $3.740833-0.050833=3.69$ kg·m² at $\pm90°$, the largest, so the gravity-gradient tensor is $\operatorname{diag}(3.705,0.050833,3.740833)$. The centre of mass runs on a circle of radius 0.2 m, so the box is $x,y\in[-0.2,0.2]$ m.

## aocs.sensor_fov — Sensor FoV and exclusion angles

### What it answers

It finds the fraction of an orbit during which the Sun, the limb of the central body or another bright body (the Moon, or the Earth around the Moon) comes closer to a sensor boresight than the exclusion angle, and when it happens.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Orbit, attitude law | Body-frame directions | Minimum angles | `intrusion:<sensor>:<body>` |
| Boresight | Angles (4) | Intrusion fraction | `intrusion:<sensor>` |
| Exclusion angles | Gates, flags | Intrusion windows | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Orbit, attitude law | — | — | Effective orbit, law of the case's mode | Required |
| Boresight | $\hat{\mathbf b}$ | 1 | `boresight` of parts with role `star_tracker`, `sun_sensor` or `camera` | Required |
| Joints that move a sensor | $\mathbf R(t)$ | — | `[joint]` of the sensor or of a part it is mounted on, with the law of the configuration, else of the mode, else of the part ([model.md §7.12](../model.md)) | None: the boresight keeps the written pose |
| Sun exclusion | $\theta_\mathrm{ex,Sun}$ | rad | `exclusion_sun` | Not checked if absent |
| Central-body exclusion | $\theta_\mathrm{ex,limb}$ | rad | `exclusion_earth` | Not checked if absent |
| Other-bright-body exclusion | $\theta_\mathrm{ex,body}$ | rad | `exclusion_moon` (used for the Moon around the Earth and for the Earth around the Moon) | Not checked if absent |

`fov_half_angle` is only reported and enters no check, so include the half-angle in the exclusion angle yourself. A dimensionless `at_most` requirement on `aocs.sensor_fov` sets an intrusion limit $f_\mathrm{max}$ (0 to 1). With `intrusion:<sensor>` it limits all bodies together; with `intrusion:<sensor>:<body>` (`sun`, `earth_limb`, `moon`, `earth`) it limits that body alone. The tightest matching limit applies to each check. A field of view or an exclusion angle that is written but cannot be read is a missing input naming the sensor, not an absent angle, and the analysis does not run until it is fixed. This includes `fov_half_angle`, although it enters no check.

### Equations

At every sample the analysis computes, in the body frame, the angle between the boresight and the direction to each body. The Sun is a point, and the central body is a disc seen from the spacecraft. Let $\hat{\mathbf s}$, $\hat{\mathbf g}$ and $\hat{\mathbf m}$ be the unit directions to the Sun, to the centre of the central body (nadir) and to another bright body, $r$ the distance from the centre of the central body and $R$ its radius (m). Angles are in rad.

```math
\theta_\mathrm{Sun}=\angle(\hat{\mathbf b},\hat{\mathbf s}),\qquad
\theta_\mathrm{limb}=\angle(\hat{\mathbf b},\hat{\mathbf g})-\arcsin\frac{R}{\max(r,R)},\qquad
\theta_\mathrm{body}=\angle(\hat{\mathbf b},\hat{\mathbf m})-\rho_\mathrm{body}.\tag{4}
```

The second term of $\theta_\mathrm{limb}$ is the apparent angular radius of the disc.

A sensor carried by a joint (its own `[joint]`, or that of a part it is mounted on) is turned at every sample: $\hat{\mathbf b}(t)=\mathbf R(t)\,\hat{\mathbf b}_0$, with $\hat{\mathbf b}_0$ the boresight at the written pose and $\mathbf R(t)$ the rotation by the joint angle, composed from parent to child when several joints lie on the mount chain. The angle law, with its travel and drive rate limits, is the one of the power and thermal analyses ([model.md](../model.md) §7.12). The boresight of a sensor that no joint carries is constant, and its result does not depend on the joints.

The other bright bodies are derived from the orbit's central body with the body tables, not listed by hand: the parent of the central body when it is not the Sun (the Earth around the Moon), and the natural satellites of the central body (the Moon around the Earth). Their positions relative to the central body are differences of `CentralBody::position_eci_m`. A parent is a disc: $\rho_\mathrm{body}=\arcsin(R_\mathrm{body}/d)$ with $d$ the distance from the spacecraft, so the Earth seen from lunar orbit (about 1° in radius) is handled like the central body. A satellite is a point ($\rho_\mathrm{body}=0$), as the Moon has always been. A central body with no parent other than the Sun and no natural satellites (Mars, for example) has only the Sun and the limb. They all use the attribute `exclusion_moon` (see Inputs). The central-body limb keeps the name `earth_limb` and the attribute `exclusion_earth` whatever the central body is (they are the check key and the file key), but its display name follows the central body of the orbit in effect: "Earth limb" for an Earth orbit and "Moon limb" for a lunar orbit, built from the central-body vocabulary. The output carries the central body (`central`) only when it is not the Earth, so an Earth-orbit result is unchanged. The attribute `exclusion_moon` is labelled as the exclusion angle of the other bright bodies (its name stays).

An angle below the exclusion angle is an intrusion, with two gates: the Sun counts only when the illumination factor is at least 0.5, and another bright body only when the line to it does not pass through the central body. The limb always counts, and a negative limb angle means the boresight is inside the disc. The intrusion fraction of a body is the trapezoidal time average of the 0/1 flags over the span, and each window covers a run of flagged samples up to the midpoints between adjacent flagged and unflagged samples, clipped to the observation span. The window durations sum to the intrusion fraction times the span. The minimum angle is taken over all samples. Per sensor the same is done with the union of the flags of all checked bodies.

A boresight blocked by the spacecraft's own parts is judged statically by [structure.cone_clearance](structure.md#structurecone_clearance--plume-and-field-of-view-clearance), which reads the same `boresight` and `fov_half_angle`. The two analyses do not feed each other.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `sensors[].fov_half_angle` | rad | Reported half-angle for reference |
| `sensors[].targets[]` | rad, 1, s | Per body: exclusion angle, minimum angle, intrusion fraction, longest intrusion, windows |
| `sensors[].intrusion_fraction`, `intrusions` | 1, s | Union over bodies: fraction of the span and merged windows |
| `series` | rad | Angle series `<sensor>:<body>` for the bodies the orbit checks: `sun` and `earth_limb` always, then `moon` (Earth orbit) or `earth` (lunar orbit) |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `intrusion:<sensor>` | $f_\mathrm{max}/f_\mathrm{intrusion}-1$ (with a limit and positive intrusion) | $f_\mathrm{intrusion}>f_\mathrm{max}$ | Any positive intrusion fraction (without a limit) |
| `intrusion:<sensor>:<body>` | The same, with the intrusion fraction of that body | The same | The same |

The check is `ok` at or below the limit, or at zero intrusion when there is no limit. When a joint carries a sensor, the information check `joint_pose` names the sensors and the joints.

### Worked example

Run `fune -C <demo copy> analyze aocs.sensor_fov --json`. The default case `hot_imaging` uses the `MISSION` mode (nadir law with `axis` +Z, `along_track` +Y) on the 550 km sun-synchronous orbit, $a=6928137$ m, $P=5738.992815$ s. The star tracker `STT` has boresight $-Y$ and an Earth exclusion of 0.4363323 rad (25°). Under the nadir law $-Y$ is perpendicular to nadir at every sample, so $\angle(\hat{\mathbf b},\hat{\mathbf g})=\pi/2$, and $R=6378137$ m.

| Quantity | Equation | Value |
|---|---|---|
| $\arcsin(6378137/6928137)$ | (4) | 1.1696490 rad |
| $\theta_\mathrm{limb}=\pi/2-1.1696490$ | (4) | 0.4011474 rad (22.98°), equal to the program's minimum |
| Flagged window, fraction | | 0 to 5738.992815 s, $5738.99/5738.99=1$ (`Intrusion 100 % (limit 0 %)`, `violation`) |
| Sun, Moon minima of `STT` | (4) | 1.0472 rad, 0.9045 rad (exclusions 0.6981 rad, 0.1745 rad) |

The limb angle is below the 0.4363323 rad exclusion, so every sample is flagged. `intrusion:STT` combines all configured bodies, so the Earth limb alone makes it exceed a limit. `intrusion:STT:sun` and `intrusion:STT:moon` stay at zero, so the demo requirements `R_STT_SUN` and `R_STT_MOON` (limit 0 %) are met, and `intrusion:STT:earth_limb` has no limit and warns. The Sun minimum is close to the beta angle of the case (60°), because the boresight lies in the orbit plane.

### Limits

- The sampling step limits the resolution of short windows. An isolated interior sample accounts for half of each adjacent step. At either end of the span it accounts for half of the single adjacent step.
- The Sun and a natural satellite (the Moon) are points, the limb and a parent (the Earth around the Moon) are spheres, and the directions come from the ephemeris. The Moon is not given a disc, to keep results for Earth orbits unchanged (its radius is about 0.26°).
- Only the Earth and the Moon are checked as other bright bodies. Large moons of other planets, and the planets seen from the Sun, are not.
- Structure obstruction is not modelled here.
- A joint without `max_rate` has the angle of its law at every sample: the time its drive needs to reach the angle is not modelled. A tracking joint with `max_rate` moves from the angle of the previous sample by at most that rate times the elapsed time, and starts at the angle of its law.

### Verification and source

`aocs/sensor_fov/tests.rs` derives the limb angle at 500 km by hand ($\arcsin(6378.137/6878.137)$) and checks a sun-pointing sensor against the illumination fraction and the verdict rules. `aocs/sensor_fov/bodies_tests.rs` checks lunar orbit by hand: the Earth direction from the Moon and its angular radius $\arcsin(R_\oplus/d)$, a sensor on the Earth direction (inside the disc) and one on the opposite side (no intrusion), the far-side arc hidden by the Moon ($2\arcsin(R_\mathrm{M}/r)/2\pi$ of the orbit), the unchanged Earth-orbit bodies, and an orbit about Mars. `aocs/sensor_fov/joint_tests.rs` checks a fixed joint against a sensor written at the turned direction, a tracking joint whose boresight stays at 90° to the Sun, and a chain of joints. Main sources: [analysis](../../crates/lib/analysis/src/aocs/sensor_fov.rs), [projection](../../crates/app/projection/src/aocs.rs) and [attitude laws](../../crates/lib/astro/src/attitude.rs).

## aocs.slew_time — Slew time

### What it answers

It computes the time of a rest-to-rest rotation about each body axis, limited by the wheel torque and the usable wheel momentum, and reports the slowest axis.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Slew angle, inertia | Directional torque and momentum (3) | Time $T$ per axis | `slew_time` |
| Wheels, usable fraction | Profile and time (5) | Worst axis | |
| Time limit | | Peak rate $\omega_\mathrm{peak}$ | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Slew angle | $\theta$ | rad | `analysis.aocs.slew_angle` (at most 180°) | Required |
| Inertia tensor | $\mathbf I$ | kg·m² | Mass properties of the parts in the configuration in effect. With a joint, the diagonal terms are the largest over the joint range ([see Common ground](#what-the-attitude-analyses-take-from-a-joints-range)) | Required |
| Wheels | $h_i$, $\tau_{\max,i}$ | N·m·s, N·m | Wheel attributes and `usable_momentum_fraction` | Wheel values required, fraction 0.8 |
| Time limit | $T_\mathrm{req}$ | s | Requirement with `verify.analysis = "aocs.slew_time"`, `verify.check = "slew_time"`, `at_most` | No check if absent |

The inertia tensor sums, over parts, the inertia of a uniform cuboid with the part's `size` and mass ($m(b^2+c^2)/12$ on the diagonal), rotated into the body frame and shifted to the centre of mass with the parallel-axis theorem. A part without a size is a point mass, and the part origin is taken as box centre and centre of mass. The design projection evaluates body $X$, $Y$ and $Z$, so it needs the moment about each body axis, and with a joint it takes the largest of each over the joint range.

### Equations

The spacecraft turns about a fixed axis from rest to rest. It accelerates at the largest torque the wheels can deliver about that axis, optionally coasts at the largest rate the wheel momentum allows, and brakes at the same torque. The wheels start with zero momentum. The result is the shortest time for that profile, not an optimised manoeuvre.

![Triangular and trapezoidal rate profiles](../assets/figures/aocs-slew.svg)

*The rate reaches the momentum-limited plateau only in the trapezoidal profile.*

For a unit axis $\hat{\mathbf e}$ let $J=\hat{\mathbf e}^\mathsf T\mathbf I\hat{\mathbf e}$ (kg·m²). Let $\tau$ and $H$ be the torque and momentum the wheel set can deliver along $\hat{\mathbf e}$, that is $H_\mathrm{cap}$ of (3) with the limits $\tau_{\max,i}$ and $h_i$. Let $t_\mathrm{a}$ be the acceleration (and braking) time, $t_\mathrm{c}$ the coasting time and $\omega_\mathrm{peak}$ the largest rate. Without coasting the angle is $\theta=\tau t_\mathrm{a}^2/J$, and the wheel momentum at the peak, $\tau t_\mathrm{a}$, must not exceed $H$. This gives the two cases:

```math
(t_\mathrm a,t_\mathrm c,\omega_\mathrm{peak})=
\begin{cases}
\left(\sqrt{\theta J/\tau},\;0,\;\tau t_\mathrm a/J\right), & \theta J\tau\le H^2\quad\text{(triangular)}\\[4pt]
\left(H/\tau,\;\theta J/H-H/\tau,\;H/J\right), & \theta J\tau>H^2\quad\text{(trapezoidal)}
\end{cases}
\qquad T=2t_\mathrm a+t_\mathrm c .\tag{5}
```

The two cases give the same $T=2H/\tau$ at $\theta=H^2/(J\tau)$, so the time is continuous. For the trapezoid, $T=\theta J/H+H/\tau$. All three axes are evaluated, and the worst axis has the largest $T$.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `axes[]`, `worst` | — | Per axis: label, axis vector, profile |
| `moment_of_inertia`, `torque`, `momentum` | kg·m², N·m, N·m·s | $J$, $\tau$, $H$ of the axis |
| `accel_time`, `coast_time`, `time`, `peak_rate` | s, s, s, rad/s | $t_\mathrm a$, $t_\mathrm c$, $T$, $\omega_\mathrm{peak}$ |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `slew_time` | $T_\mathrm{req}/T-1$ (worst axis) | $T>T_\mathrm{req}$ | None |
| `joint_envelope_inertia` (a design with a joint) | — | — (information) | None |

`slew_time` exists only when the design has an `at_most` requirement bound to `slew_time`. `joint_envelope_inertia` names, for each axis whose moment grew, the joint, the angle at which the largest moment occurs and the written-pose value. `joint_envelope_combined` is added when several joints are swept, and gives the step of their combinations.

### Worked example

Run `fune -C <demo copy> analyze aocs.slew_time --json`. The slew angle is 90°, $\theta=\pi/2$ rad, and the requirement is 120 s. The three wheels lie on $X$, $Y$, $Z$ with 0.01 N·m·s and 0.001 N·m, and $\kappa=0.8$. Along each body axis one wheel carries the whole vector, so $\tau=0.001$ N·m and $H=0.008$ N·m·s. The slowest axis is $X$ with $J=I_{xx}=0.1127700671$ kg·m².

| Quantity | Equation | Value |
|---|---|---|
| $\theta J\tau$ against $H^2$ | (5) | $1.5707963\times0.1127700671\times0.001=1.7637\times10^{-4}>H^2=6.4\times10^{-5}$, trapezoidal |
| $t_\mathrm a=0.008/0.001$ | (5) | 8 s |
| $t_\mathrm c=\theta J/H-t_\mathrm a=0.1771388/0.008-8$ | (5) | 14.14235 s |
| $T=2(8)+14.14235$ | (5) | 30.14235 s (program 30.1423509 s) |
| $\omega_\mathrm{peak}=H/J$ | (5) | 0.07094 rad/s |
| $T$ of the $Y$ and $Z$ axes | (5) | 23.653 s, 17.177 s |
| Margin against 120 s: $120/30.142-1$ | | 2.981 |

The demo's solar paddle `SAP_PY` has a sun-tracking joint about its $Y$ axis (range ±90°), so the program takes the largest moment over the joint range for each axis (check `joint_envelope_inertia`). Turning the paddle by ±90° moves its 0.366 m width from the $Z$ axis to the $X$ axis, which raises $J$ about $Z$ from 0.044345 kg·m² (written pose) to 0.046739 kg·m² (at −90°), hence $T=17.177$ s instead of 16.707 s. $J$ about $X$ does not change, so the slowest axis and its time stay the same; $J$ about $Y$ rises only in the seventh digit (0.07971937 to 0.07971938 kg·m²).

### Limits

- The model assumes zero rate at both ends and a fixed axis. It omits gyroscopic coupling, cross-axis torque, disturbances, wheel friction and torque ramps, and settling time.
- A slew about a non-principal axis uses only $J=\hat{\mathbf e}^\mathsf T\mathbf I\hat{\mathbf e}$.
- The wheels are assumed empty at the start.
- With a joint, the moment about each body axis is the largest over the joint range, so the slew time is an upper bound for that axis, to the step of the grid. The axes use different angles. Several joints are searched in combination (see [structure.md](structure.md) for the limit on the number of combinations).

### Verification and source

`aocs/slew_time/tests.rs` checks the trapezoidal case by hand (27.635 s for $J=0.1$), the triangular case by hand (8.3554 s) and the meeting point at $\theta=H^2/(J\tau)$. `structure/mass_properties/attitude/tests.rs` checks the joint case by hand (Common ground). Main sources: [analysis](../../crates/lib/analysis/src/aocs/slew_time.rs), [wheels](../../crates/lib/analysis/src/aocs/wheels.rs) and [mass properties](../../crates/lib/analysis/src/structure/mass_properties.rs).

## aocs.rw_unloading — RW unloading frequency

### What it answers

Disturbance torques push momentum into the wheels. The analysis estimates how much capacity the periodic part takes, how fast the rest builds up, and how often the wheels must be unloaded.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Orbit, attitude law | Disturbance torques, gravity gradient (6) | Peak and mean torques | `momentum_capacity` |
| Inertia, areas, coefficients | Momentum integral (7) | $\lVert\mathbf H_\mathrm{sec}\rVert$, $H_\mathrm c$ | `torque_margin` |
| Wheels, usable fraction | Secular and cyclic split (8) | Capacity $H_\mathrm{cap}$ | `unload_interval`, `environment_models` |
| Dipole, thrusters | Capacity and interval (9) | Interval $T_\mathrm{dump}$ | `rcs_direction` |
| Joints, masses of the parts they move | Momentum of the moving parts | $H_\mathrm J$, reaction torque | `joint_drive` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Orbit, attitude law, inertia | $\mathbf I$ | kg·m² | Effective orbit, law of the case's mode, mass properties. With a joint, the tensor at the largest difference of principal moments over the range ([see Common ground](#what-the-attitude-analyses-take-from-a-joints-range)) | Required |
| Wheels, usable fraction | $h_i$, $\tau_{\max,i}$, $\kappa$ | N·m·s, N·m, 1 | See Common ground | Wheels required, $\kappa=0.8$ |
| Drag, reflectivity coefficients | $C_\mathrm D$, $C_\mathrm R$ | 1 | `analysis.aocs.drag_coefficient`, `srp_coefficient` | Term omitted if absent |
| Areas, centre-of-pressure offsets | $A_\mathrm D$, $A_\mathrm R$, $\mathbf l_\mathrm D$, $\mathbf l_\mathrm R$ | m², m | `analysis.aocs.aero_area`, `srp_area`, `cp_offset_aero`, `cp_offset_srp` (body frame; the offset is from the written-pose centre of mass). With a joint, the arm is taken at the worst centre of mass over the range | From the part boxes at each sample, turned to the joint angles of that sample |
| Residual dipole | $\mathbf m$ | A·m² | `analysis.aocs.residual_dipole` (body frame) | 0 |
| Thrusters | $f_i$, $\mathbf r_i$, $\mathbf F_i$ | 1, m, N | Parts with role `thruster`, placement, units firing (`counted_states`: active units and spares by `count`, `active` and `redundancy`) and their fraction of time in state `on` (the mode's assignments for sunlit time and, when the mode has an eclipse override, the overridden assignments for eclipse; the thrust-error torque of each sample blends the two by its sunlit fraction; with a joint range the blend is taken at each corner of the centre-of-mass box and the largest result is used, so the sunlit and eclipse torques are never taken from different corners) | None |
| Joints that track the Sun or a ground station | $\dot\theta$ | rad/s | `[joint]` with the law in effect, its `range` and `max_rate` ([model.md](../model.md) §7.12), and the mass, size and mount of every part | None: no drive reaction |

Unlike `orbit.decay`, absent coefficients omit a term instead of assuming $C_\mathrm D=2.2$.

### Equations

The five disturbance torques are summed in the body frame at each sample, rotated to ECI and integrated into the momentum the wheels must absorb. The spacecraft's own momentum $\mathbf I\boldsymbol\omega$ is not included.

**Disturbance torques (N·m, about the centre of mass).** Gravity gradient (Wertz) uses the full tensor $\mathbf I$, so a tilted principal axis gives a torque even under the nadir law.

```math
\boldsymbol\tau_\mathrm{gg}=\frac{3\mu}{\lVert\mathbf r\rVert^{5}}\,\mathbf r\times(\mathbf I\mathbf r).\tag{6}
```

The other four: aerodynamic drag $-\tfrac12\rho C_\mathrm D A_\mathrm D\lVert\mathbf v_\mathrm{rel}\rVert\mathbf v_\mathrm{rel}$ at the centre of pressure (static exponential atmosphere, Vallado Table 8-4, corotating wind, Earth only); solar pressure $\nu(S_0/c)(d_0/d_\odot)^2C_\mathrm RA_\mathrm R$ along the Sun line ($S_0=1361$ W/m², $\nu$ the conical-shadow illumination factor); residual magnetic $\mathbf m\times\mathbf B$ in a tilted centred dipole field with $B_0=3.12\times10^{-5}$ T (Earth only); thruster misalignment $\sum_i f_i(\mathbf r_i-\mathbf r_\mathrm{CM})\times\mathbf F_i$. See [torques](../../crates/lib/analysis/src/aocs/disturbance.rs).

An analysis input that selects NRLMSISE-00 for aerodynamic torque uses the effective drag density with anomalous oxygen, as in [orbital decay](orbit.md#orbitdecay--drag-decay-and-station-keeping).

The area $A$ and arm $\mathbf l$ are the written values, or else come from the silhouette of the part boxes projected along the wind or Sun direction. The boxes that a joint carries are turned first to the joint angle in effect at that sample, composed from parent to child along the mount chain; the angle law, with its travel and drive rate limits, is the one of the power and thermal analyses ([model.md](../model.md) §7.12). `surfaces[]` reports the smallest and largest area over the samples.

![Disturbance force at a projected centre of pressure](../assets/figures/aocs-disturbance.svg)

*The torque arm is the offset of the silhouette centroid from the centre of mass, perpendicular to the flow or Sun direction.*

**Secular and cyclic momentum.** Let $\boldsymbol\tau_\mathrm{ECI}$ be the total torque in ECI, $t_j$ the sampled start boundary of orbit $j$, $T_j=t_{j+1}-t_j$ and $\Delta\mathbf H_j=\mathbf H(t_{j+1})-\mathbf H(t_j)$.

```math
\mathbf H(t)=\int_0^t\boldsymbol\tau_\mathrm{ECI}(u)\,du \tag{7}
```

Over a complete orbit the momentum rises by a net amount (secular) and oscillates about that rise (cyclic). The wheels must always hold the cyclic amplitude, leaving the rest of the capacity for the secular growth.

![Periodic and secular momentum components](../assets/figures/aocs-momentum.svg)

*The wheels must unload when the secular trend plus the cyclic amplitude reaches the usable capacity.*

```math
\mathbf H_\mathrm{sec}=\frac1{N_\mathrm{orb}}\sum_j\frac{P}{T_j}\,\Delta\mathbf H_j,\qquad
H_\mathrm c=\max_j\max_{t\in[t_j,t_{j+1}]}\left\lVert\mathbf H(t)-\mathbf H(t_j)-\frac{t-t_j}{T_j}\Delta\mathbf H_j\right\rVert \tag{8}
```

**Joint drives.** A drive that turns a part gives the part an angular momentum relative to the body. No external torque acts, so the total stays the same and the wheels must hold the opposite momentum to keep the attitude. With $\boldsymbol\omega_i$ and $\mathbf v_i$ the angular velocity and the velocity of moving part $i$ relative to the body, $\mathbf I_i$ its inertia about its own centre of mass and $\mathbf r_\mathrm{cm}$ the centre of mass of the whole spacecraft at that sample:

```math
\mathbf h_\mathrm J=\sum_i\left[\mathbf I_i\boldsymbol\omega_i+m_i(\mathbf r_i-\mathbf r_\mathrm{cm})\times\mathbf v_i\right],\qquad
\boldsymbol\tau_\mathrm J=-\frac{d\mathbf h_\mathrm J}{dt},\qquad
H_\mathrm J=\max_t\lVert\mathbf h_\mathrm J\rVert
```

The joint rate is the change of the joint angle between two samples divided by the time between them, and the rates of a mount chain are composed from parent to child. The input has no acceleration time of a drive, so $\boldsymbol\tau_\mathrm J$ is the mean over the time step of the analysis. The wheels hold $\mathbf R\mathbf H-\mathbf h_\mathrm J$ and produce $\boldsymbol\tau+\boldsymbol\tau_\mathrm J$. The secular growth does not change, because a drive only exchanges momentum inside the spacecraft.

A tracking joint with a `range` returns to the other end when the Sun passes behind it. With a `max_rate` the return runs at that rate. Without one its speed is unknown, so the return is left out of $\mathbf h_\mathrm J$, and the check `joint_drive` names the joint. The turn of a `station_tracking` joint to a station that comes into view is treated in the same way.

**Capacity and interval.** With $\hat{\mathbf h}_\mathrm{sec}=\mathbf H_\mathrm{sec}/\lVert\mathbf H_\mathrm{sec}\rVert$ and $\mathbf R_k$ rotating ECI into the body frame at sample $k$, the capacity is the smallest directional capacity (3) over all attitudes:

```math
H_\mathrm{cap}=\min_k H_\mathrm{cap}\!\left(\mathbf R_k\hat{\mathbf h}_\mathrm{sec}\right),\qquad
T_\mathrm{dump}=\frac{H_\mathrm{cap}-H_\mathrm c-H_\mathrm J}{\lVert\mathbf H_\mathrm{sec}\rVert}\,P . \tag{9}
```

$H_\mathrm J$ is 0 in a design without a tracking joint. The interval is 0 if $H_\mathrm{cap}\le H_\mathrm c+H_\mathrm J$, and unbounded if $\mathbf H_\mathrm{sec}$ is negligible. With thrusters, the analysis uses the firing rule of `aocs.unload_time` to compute the daily dump along the signed body axes and body diagonals. When every sampled direction is feasible, `rcs_unloading.per_day` gives the sample requiring the most propellant, and the analysis reports its $\Delta v$ as `delta_v_per_day` when the propellant mass is below the spacecraft mass.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `disturbances[]` | N·m | Peak and mean of each torque |
| `secular_per_orbit`, `cyclic_amplitude`, `capacity` | N·m·s | $\lVert\mathbf H_\mathrm{sec}\rVert$, $H_\mathrm c$, $H_\mathrm{cap}$ |
| `unload_interval`, `unloads_per_day`, `first_saturation` | s, 1/d, s | $T_\mathrm{dump}$, its rate, first over-limit sample |
| `joint_drive` (a design with a tracking joint) | N·m·s, N·m, rad/s | $H_\mathrm J$, the largest $\lVert\boldsymbol\tau_\mathrm J\rVert$ and the peak rate of each joint |
| Other outputs | | `peak_momentum` (what the wheels hold, with the joint drives), `wheels[]`, `surfaces[]`, `rcs_unloading`, `series` (see `--json`) |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `momentum_capacity` | $H_\mathrm c/H_\mathrm{cap}$ (and $H_\mathrm J/H_\mathrm{cap}$ with a tracking joint) | Interval 0 | None |
| `torque_margin` | $1/u_{\max}-1$ ($u_{\max}$: peak torque over `max_torque`) | $<0$ | None |
| `unload_interval` (library requirement) | Interval/requirement $-1$ | Below it | None |
| `environment_models` (not Earth) | — | — | Atmosphere or field without a model (Mars, Jupiter) |
| `rcs_direction` | — | At least one direction cannot be unloaded. The analysis reports an infeasible direction and omits the propellant and $\Delta v$ estimates | None |
| `rcs_daily_time` | One day / longest sampled firing time $-1$ | The daily momentum dump requires more than one day of firing in a sampled direction | None |
| `joint_envelope_gravity_gradient`, `joint_envelope_arm` (a design with a joint) | — | — (information) | None |
| `joint_drive` (a design with a tracking joint) | — | — (information) | None |

The daily firing-time check uses the slowest sample, which can differ from the sample used for the propellant and $\Delta v$ estimates. The analysis still reports those estimates when firing takes longer than a day.

`joint_drive` gives the momentum and the torque of the drives and the peak rate of each joint. The other information checks name the joint, the angle and the value used against the written-pose value; `joint_envelope_combined` is added when several joints are swept, and gives the step of their combinations.

### Worked example

Run `fune -C <demo copy> analyze aocs.rw_unloading --json`. Default case `hot_imaging` (`MISSION`, nadir law, beta 60°), sensor example's orbit, three orbits, no thrusters. The tensor has $I_{xz}=-4.1878\times10^{-4}$ and $I_{yz}=-6.2333\times10^{-4}$ kg·m², and $\mathbf r_\mathrm{body}=-r\hat{\mathbf z}$ at every sample.

| Quantity | Equation | Value |
|---|---|---|
| $3\mu/r^3=3\times3.986004418\times10^{14}/(6928137)^3$ | (6) | $3.595917\times10^{-6}\ \mathrm{s^{-2}}$ |
| $\lVert\boldsymbol\tau_\mathrm{gg}\rVert=3.595917\times10^{-6}\sqrt{(6.2333\times10^{-4})^2+(4.1878\times10^{-4})^2}$ | (6) | $2.7003\times10^{-9}$ N·m (program $2.70033\times10^{-9}$) |
| Largest term (residual magnetic), peak | | $8.39\times10^{-7}$ N·m |
| $H_\mathrm{cap}$, $H_\mathrm c$, $\lVert\mathbf H_\mathrm{sec}\rVert$ ($P=5738.992815$ s) | (8), (9) | 0.0081138714, 0.0011322300, 0.0006282661 N·m·s |
| $H_\mathrm J$ of the paddle `SAP_PY` (peak rate 0.0362 °/s), its largest reaction torque | | $1.5217\times10^{-6}$ N·m·s, $1.97\times10^{-9}$ N·m |
| $T_\mathrm{dump}=\dfrac{0.0081138714-0.0011322300-0.0000015217}{0.0006282661}\times5738.992815=11.1101\times5738.99$ | (9) | 63761.0 s, 11.11 orbits |
| Unloads per day $86400/63761.0$, cyclic share of the capacity | (9) | 1.3551, 14.0 % |
| `first_saturation`, wheel torque margin | | null, 1530 (utilisation 0.065 %) |

The capacity exceeds one wheel's 0.008 N·m·s because the worst attitude puts 98.6 % of the secular direction on one wheel axis.

For an RCS with equal thrusters providing torque along the signed axes, a body-diagonal dump fires three thrusters together. Each contributes $1/\sqrt{3}$ of its torque along the dump direction. Firing takes $1/\sqrt{3}$ of the axis-only time and uses $\sqrt{3}$ times the propellant.

### Limits

- The secular rate is extrapolated from representative orbits starting at zero momentum.
- The atmosphere has no solar-activity dependence, so drag torque can be off by large factors. Solar pressure uses one coefficient, and the magnetic model is a centred dipole.
- Box silhouettes approximate the surface.
- With a joint, the aerodynamic, solar-pressure and thrust-error arms use the centre-of-mass box of the swept range (see Common ground), which is wider than the true path of the centre of mass. It is chosen independently of the joint angle that gives the area and the centre of pressure. The thrusters (position and direction) are turned to the angle of every `fixed` joint in their mount chain, also one that carries a tracking joint, but a tracking joint's own rotation is not applied to them. The directions of wheels, magnetorquers and sensors are not turned by any joint.
- The reaction torque of a joint drive is a mean over the time step, so the short peaks of the motor's acceleration are not in it, and it depends on the step when a joint starts or stops. The product of the body rate and the inertia that changes with the joint angle is not included, like $\mathbf I\boldsymbol\omega$ of the spacecraft.
- For orbits about other bodies, the analysis skips the Earth's atmosphere and magnetic field. For a lunar orbit the `environment_models` check explains the zero aerodynamic and residual magnetic torques.

### Verification and source

`aocs/disturbance.rs` has hand calculations for each torque, and `aocs/rw_unloading/tests.rs` checks a dump interval, the diagonal propellant and $\Delta v$, and a daily firing-time overrun by hand. `aocs/rw_unloading/geometry_tests.rs` checks the area, the arm and the torque of one box and of a paddle on a tracking joint by hand. `aocs/rw_unloading/joint_drive/tests.rs` checks the momentum of a paddle that follows the Sun, the reaction torque of a rate-limited return and the shorter interval by hand. Source: [analysis](../../crates/lib/analysis/src/aocs/rw_unloading.rs).

## aocs.unload_time — Momentum unloading time

### What it answers

It estimates how long it takes to dump the usable momentum of a wheel with the magnetorquers and with the thrusters.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Wheel limits, usable fraction | MTQ effective dipole and time (10) | MTQ time $T_\mathrm{MTQ}$ | `mtq_field_model` |
| MTQ axes, dipoles, mean field | RCS time and propellant (11) | RCS time $T_\mathrm{RCS}$, propellant | `rcs_direction` |
| Thrusters | | Worst sampled direction | `mtq_dipole`, `mtq_time`, `rcs_time` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Momentum to dump | $H$ | N·m·s | Largest `max_momentum` of the wheels times `usable_momentum_fraction` | The library accepts an explicit value |
| MTQ axes, dipoles | $\hat{\mathbf a}_i$, $m_i$ | 1, A·m² | `axis`, `max_dipole` of parts with role `magnetorquer` | Required for MTQ |
| Mean field | $\bar B$ | T | Magnitude of the geomagnetic field averaged over one orbit | Computed from the orbit |
| MTQ effectiveness | $\eta$ | 1 | `analysis.aocs.unload_dipole_fraction` | 0.5 |
| Thrusters | $F_i$, $I_{\mathrm{sp},i}$, $\mathbf r_i$, $\hat{\mathbf d}_i$ | N, s, m, 1 | Parts with role `thruster`: `thrust`, `isp`, `direction` and placement; the mass-property centre of mass | Required for RCS |

### Equations

A magnetorquer with dipole $\mathbf m$ gives torque $\mathbf m\times\mathbf B$, perpendicular to $\mathbf B$, and the direction of $\mathbf B$ changes along the orbit. The analysis does not simulate this. It multiplies the torque by an average effectiveness $\eta$ (default 0.5, a rough value) and uses the orbit-mean field magnitude $\bar B=\frac1P\int\lVert\mathbf B\rVert\,dt$ from the tilted-dipole model of `aocs.rw_unloading`. The dipole available in any direction is the weakest body axis of the MTQ set. For RCS, all thrusters that can produce torque against the stored momentum fire together at full thrust, which maximises the torque with on-off thrusters. Pulse widths are not trimmed, and the off-axis torque and net force are reported without cancelling them.

Let $\hat{\mathbf a}_i$ be the unit axis of MTQ $i$ and $\hat{\mathbf e}_k$ a unit body axis. Let $\hat{\mathbf h}$ be the unit direction of the stored momentum and $\hat{\mathbf d}=-\hat{\mathbf h}$ the direction in which torque must act. Thruster torque is $\boldsymbol\tau_i=(\mathbf r_i-\mathbf r_\mathrm{CM})\times\mathbf F_i$ (N·m), and $\dot m_i=F_i/(I_{\mathrm{sp},i}g_0)$ is the mass flow (kg/s).

```math
m_\mathrm{eff}=\min_{k\in\{x,y,z\}}\sum_i m_i\,|\hat{\mathbf a}_i\cdot\hat{\mathbf e}_k|,\qquad
T_\mathrm{MTQ}=\frac{H}{\eta\,m_\mathrm{eff}\,\bar B}\tag{14}
```

```math
T_\mathrm{RCS}=\frac{H}{\sum_i\max(0,\boldsymbol\tau_i\cdot\hat{\mathbf d})},\qquad
m_\mathrm{used}=T_\mathrm{RCS}\sum_{i:\,\boldsymbol\tau_i\cdot\hat{\mathbf d}>0}\dot m_i .\tag{15}
```

The sum $\sum_i m_i|\hat{\mathbf a}_i\cdot\hat{\mathbf e}_k|$ is the largest dipole component along body axis $k$. The analysis uses the weakest of these axes for $m_\mathrm{eff}$. The number of orbits is $T_\mathrm{MTQ}/P$. The RCS rule samples the signed body axes and the body diagonals $(\pm1,\pm1,\pm1)/\sqrt{3}$ when the library input omits an explicit direction. The `worst` direction is the sample with the longest time. A direction in which no thruster has a positive torque component counts as infinite. Ties go to the last matching sample in `directions`. If the central body has no field model the MTQ is not evaluated, and the RCS result is kept either way. Absent fields (Moon, Venus, Mars) mean the MTQ cannot dump momentum, and a field without a model (Jupiter) gives only a warning.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `momentum`, `usable_momentum_fraction` | N·m·s, 1 | $H$ and $\kappa$ |
| `mtq` | T, A·m², N·m, s | Mean, minimum and maximum field, $m_\mathrm{eff}$, $\eta$, torque $\eta m_\mathrm{eff}\bar B$, $T_\mathrm{MTQ}$, number of orbits |
| `rcs.directions[]`, `rcs.worst` | N·m, N, s, kg | Per direction: torque along $\hat{\mathbf d}$, off-axis torque, net force, time, propellant, firing thrusters |
| `mtq_field_gap` | — | Why the central body's field could not be evaluated and whether the RCS covers the sampled directions |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `rcs_direction` | — | The worst direction cannot be unloaded | None |
| `mtq_field_model` (central-body field unavailable) | — | The body has no field and the RCS cannot unload all evaluated directions | The field exists without a model and the RCS cannot unload all evaluated directions |
| `mtq_dipole` | — | The weakest body-axis dipole is zero and the RCS cannot cover the evaluated directions | None |
| `mtq_time`, `rcs_time` (library time limit only) | limit/time $-1$ | Time above the limit, or margin $-1$ when the direction cannot be unloaded | None |

`mtq_field_model` is `ok` when the RCS can unload in every evaluated direction. For a lunar design with magnetorquers and no thrusters, it reports a violation and the result contains no unloading time. With zero effective dipole, `mtq` is empty and RCS evaluation continues. The reason appears in `mtq_dipole`, which is `ok` if the RCS can unload in every evaluated direction. The design projection gives no time limit.

### Worked example

Run `fune -C <demo copy> analyze aocs.unload_time --json`. The demo has three MTQs of 0.2 A·m² on $X$, $Y$, $Z$, so $m_\mathrm{eff}=0.2$ A·m². The momentum is $H=0.01\times0.8=0.008$ N·m·s and $\eta=0.7$. The orbit-mean field is $\bar B=3.745580\times10^{-5}$ T (minimum 2.434 and maximum $4.868\times10^{-5}$ T). The demo has no thrusters, so the report has no RCS part.

| Quantity | Equation | Value |
|---|---|---|
| $\eta m_\mathrm{eff}\bar B=0.7\times0.2\times3.745580\times10^{-5}$ | (10) | $5.2438\times10^{-6}$ N·m |
| $T_\mathrm{MTQ}=0.008/(5.2438\times10^{-6})$ | (10) | 1525.6 s = 25.4 min (0.266 orbits) |

### Limits

- The mean-field approximation does not schedule the dump along the orbit. $\eta$ is a single number and is not computed from the field direction, and the weakest-axis dipole is an approximation of directional authority.
- The RCS direction samples can miss worse directions between them for asymmetric layouts.
- The RCS rule reports off-axis torque and net force without cancelling them, and the net force is not converted to a velocity change.
- The momentum to dump is a full usable wheel, not the accumulated disturbance of `aocs.rw_unloading`.
- A tracking joint does not change this analysis: the RCS torque arms use the written-pose centre of mass. A `fixed` joint is applied at its angle to the centre of mass and the thrusters. A larger arm gives more control torque, so there is no single conservative centre of mass to take from the range.

### Verification and source

`aocs/unload_time/tests.rs` checks the MTQ time by hand (3333.3 s for 30 µT) and the RCS time and propellant (10 s, $1.6995\times10^{-4}$ kg). Main sources: [analysis](../../crates/lib/analysis/src/aocs/unload_time.rs), [RCS](../../crates/lib/analysis/src/aocs/unload_time/rcs.rs) and [thruster torque](../../crates/lib/analysis/src/aocs/thrusters.rs).

## References

- J. R. Wertz (ed.), *Spacecraft Attitude Determination and Control*, 1978 (gravity-gradient torque and disturbance models).
- D. A. Vallado, *Fundamentals of Astrodynamics and Applications*, 4th ed., 2013 (exponential atmosphere, Table 8-4).
- O. Montenbruck and E. Gill, *Satellite Orbits*, 2000 (conical shadow model).
- B. Wie, *Space Vehicle Dynamics and Control*, 1998 (rest-to-rest slews).
- G. P. Sutton and O. Biblarz, *Rocket Propulsion Elements*, 9th ed., 2016 (rocket equation).
- [Design model](../model.md).
