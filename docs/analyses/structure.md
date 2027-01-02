# Structure analyses

These analyses connect the part layout to mass distribution, clearances, launch loads, vibration and launcher constraints. They support early sizing and layout decisions. Every geometric result is computed from the part boxes (the `size` of each part), so it is only as good as the box approximation.

| Analysis | Purpose | Main inputs | Main outputs |
|---|---|---|---|
| `structure.mass_properties` | Compute mass and inertia | Part masses, boxes, poses | Mass, centre of mass, inertia tensor |
| `structure.external_geometry` | Measure the outer shape | Oriented part boxes | Projected areas, centroids, exposed area |
| `structure.interference` | Find box overlaps | Boxes, mount chains, tolerance | Penetrations, edge contacts, minimum clearance |
| `structure.cone_clearance` | Find obstructed cones | Boxes, axes, half-angles, range | Obstructions with distance and angle |
| `structure.static_load` | Estimate quasi-static mount loads | Masses, mount tree, load factors | Forces, bending moments, margins |
| `structure.modal_estimate` | Estimate first natural frequencies | Panel geometry, material, mounted mass | Local frequencies and applicable margins |
| `structure.modal_fem` | Resolve coupled natural modes | Panels, members, masses, supports | Frequencies, participation, optional shapes |
| `structure.launch_fit` | Compare against launch limits | Launch selection, envelope, mass and modes | Mass, size and frequency checks |

## Common ground

The right-handed spacecraft body frame is the reference for placements, inertia, projections and clearances. A part's local origin is the centre of its box, whose edges are `size` along the part's own axes, and the mount chain composes translations and rotations into the body frame. In the launch analyses axial means body $Z$ and lateral means $X$ or $Y$. These analyses are static geometry or launch models and use no orbit samples or attitude law.

Which placement is used depends on the analysis:

- `structure.static_load`, `structure.modal_estimate`, `structure.modal_fem` and `structure.launch_fit` are launch analyses. They take the placement from `conditions.launch.configuration`, or the base placement without it.
- `structure.mass_properties`, `structure.external_geometry`, `structure.interference` and `structure.cone_clearance` use the configuration of the phase of the selected case, or the base placement.
- A configuration chosen explicitly for a run overrides both rules.

See the [design model](../model.md#56-launch-vehicle-dispenser-and-launch-fit-5). A `count` represents coincident copies at the recorded pose. It scales mass, while geometry uses a single box for those copies.

The three checks that return a margin use one definition, $\mathrm{margin} = \text{capability}/\text{demand} - 1$ (`ratio_margin` in `sat_analysis::spec`). A margin is 0 or more when the capability covers the demand. If the demand is 0 the margin is infinite and is reported as absent.

## structure.mass_properties — Mass properties

### What it answers

Where is the spacecraft's centre of mass and how is its inertia distributed about that centre?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Part masses, counts | Centre of mass (1) | Total mass $M$ | `mass` |
| Boxes, poses | Box inertia, parallel axis (1) | Centre of mass $\mathbf r_{\mathrm{cm}}$ | |
| Mass cap | Principal axes | Inertia $\mathbf J$, principal moments | |
| Joints, ranges | Sweep over the range (1a) | Envelope over each joint range | `joint_envelope` |
| | Angle combinations | Envelope with several joints moved together | `joint_envelope_combined` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Unit mass and count | $m_i,N_i$ | kg, 1 | `mass`, `count` | At least one mass required, count 1. An unreadable `mass` (an unknown unit, or a unit of another dimension) is a missing input |
| Box dimensions and pose | $a_i,b_i,c_i,\mathbf r_i,\mathbf R_i$ | m, m, m, m, 1 | `size`, mount chain and configuration | Point mass without size, origin and identity rotation if unplaced |
| Mass cap | $M_{\mathrm{lim}}$ | kg | Mass budget requirement, `constraint.value` | Optional |
| Centre-of-mass box, intrinsic inertia | — | m, kg·m² | Library inputs `com_box`, `inertia` | Unset by the design projection |
| Joint, axis, pivot, range | $\mathbf a,\mathbf p,[\theta_{\min},\theta_{\max}]$ | 1, m, rad | `[joint]` of a part ([model.md §7.12](../model.md)), axis in body axes, pivot = the part origin | None: no envelope. A zero axis is a missing input naming the joint, and so is a written range that cannot be read, is not finite with min below max, or is wider than four turns (checked for every movable joint, even one that moves no mass). A `sun_tracking` joint without `range` is a full turn; a `fixed` joint has one angle and is not swept: the headline uses it, and an angle that cannot be read, is not finite or is outside the range is a missing input naming the joint (also for a joint that moves no mass) |
| Parts moved by a joint | — | — | The jointed part and everything mounted on it (the mount chain; the same rule as the solar panels) | — |

### Equations

Each part is a rigid body whose mass sits at its origin. Its own inertia is that of a uniform solid with the part's `size`, or zero for a point mass. The solid is a box by default; the attribute `shape = "cylinder"` (axis `shape_axis` = `x`, `y` or `z`, default `z`; the height is `size` along the axis and the diameter the other two sides) or `shape = "sphere"` gives a cylinder or a sphere inscribed in the `size` box (an elliptic cylinder or an ellipsoid if the sides differ): for a cylinder with height $h$ along the axis and the other sides $a,b$: $I_\text{axis}=m(a^2+b^2)/16$, about the direction of side $a$ $I_a=m(b^2/16+h^2/12)$ and about side $b$ $I_b=m(a^2/16+h^2/12)$ (for a round cylinder, $a=b=2r$, these are $mr^2/2$ and $m(3r^2+h^2)/12$), and $I_x=m(b^2+c^2)/20$ for a sphere. The inertia that the attitude analyses take from these mass properties (`aocs.slew_time`, gravity gradient) follows the shape too. **`size` stays the bounding box of every shape**, so the other analyses (interference, launch fit, outline, thermal, AOCS areas, the coarse FEM) use that bounding box instead of the curved shape; a cylinder or sphere is therefore treated slightly larger there. A library per-unit intrinsic tensor replaces the box tensor and is multiplied by the count. The output is bare part mass, including dry tank hardware. Loaded propellant comes from `propulsion.mass_properties`.

$M_i$ and $M$ are part-group and total mass in kg. $\mathbf r_{\mathrm{cm}}$ and $\mathbf d_i$ are the spacecraft centre of mass and offset to the part in m. $\mathbf I_3$ is the identity. $\mathbf J_i$ is the box tensor about the part centre in local axes and $\mathbf J$ the assembled tensor about the spacecraft centre, both in kg·m². Each box tensor is rotated into body axes and shifted to the centre of mass by the parallel-axis theorem (the last term).

```math
\begin{aligned}
M_i &= N_i m_i,\qquad M=\sum_i M_i,\qquad
\mathbf r_{\mathrm{cm}}=\frac{\sum_i M_i\mathbf r_i}{M},\quad \mathbf d_i=\mathbf r_i-\mathbf r_{\mathrm{cm}},\\
\mathbf J_i &= \frac{M_i}{12}\operatorname{diag}(b_i^2+c_i^2,\ c_i^2+a_i^2,\ a_i^2+b_i^2),\\
\mathbf J &= \sum_i\left[\mathbf R_i\mathbf J_i\mathbf R_i^{\mathsf T}
+M_i\big(\lVert\mathbf d_i\rVert^2\mathbf I_3-\mathbf d_i\mathbf d_i^{\mathsf T}\big)\right].
\end{aligned}\tag{1}
```

![Box centre and spacecraft centre of mass showing parallel axes and the offset vector](../assets/figures/structure-inertia.svg)

*The inertia of each part about its own centre is rotated into body axes and shifted by the offset vector from the spacecraft centre of mass.*

Masses and box sides must be 0 or more and the total mass positive. The principal moments and axes come from diagonalising the symmetric $\mathbf J$ with the cyclic Jacobi method. The moments are returned in ascending order and the axes are right-handed.

**Over a joint range.** The result above, and the headline `summary`, are for the written pose ($\theta=0$), except that every `fixed` joint is at its written `angle` (called the written pose below; chained fixed joints compose along the mount chain). A part with a `[joint]` turns about its axis $\mathbf a$ (body frame) through its origin $\mathbf p$, and everything mounted on it turns with it. For each joint with a range, the analysis turns those parts rigidly, $\mathbf r_i\to\mathbf p+\mathbf R(\mathbf a,\theta)(\mathbf r_i-\mathbf p)$ and $\mathbf R_i\to\mathbf R(\mathbf a,\theta)\mathbf R_i$ (the rotation is `Quat::from_axis_angle`, right-handed, as in the power analyses), and evaluates (1) again:

```math
\mathbf r_{\mathrm{cm}}(\theta),\quad J_{xx}(\theta),J_{yy}(\theta),J_{zz}(\theta),\quad \lambda_1(\theta)\le\lambda_2(\theta)\le\lambda_3(\theta)\tag{1a}
```

over a grid of angles that includes both ends of the range, with a step no larger than $h_{\max}=5°$ (a full turn has 73 samples). The envelope is the minimum and maximum of each coordinate of $\mathbf r_{\mathrm{cm}}$, of each diagonal term of $\mathbf J$ and of each sorted principal moment (the $k$-th smallest with the $k$-th smallest), with the angle at which it occurs (to the step). The written pose is always part of the envelope, whatever the range. This sweep turns each joint alone, with the others at the written pose.

*Several joints together.* When more than one joint moves a mass, the analysis also evaluates (1) with the joints turned together, and reports the extremes in `joint_combination`. The parts moved by the same joints are first merged into one rigid body. Its motion is the composition of the joints of its mount chain, child first and then parent, $\mathbf T=\mathbf T_{\mathrm{parent}}(\theta_p)\,\mathbf T_{\mathrm{child}}(\theta_c)$. The candidates are the written pose, every pose of the sweep of each joint, and every combination of the angles of those sweeps, so the combined envelope is never narrower than the envelope of a single joint. The number of combinations is limited to 20 000. Two full turns at 5° fit (5 329). If the product is larger, the angles of every joint are thinned by the same factor, both ends kept. From the worst pose found for each quantity the search then moves one joint at a time over all its 5° angles until nothing improves. A thinned grid can miss an extreme that lies between its points, and the check gives its step.

*Step error.* For a rigid part turning about a fixed axis, each coordinate of $\mathbf r_{\mathrm{cm}}$ is a trigonometric polynomial of degree 1 in $\theta$ and each component of $\mathbf J$ one of degree 2 (constant, $\cos\theta,\sin\theta$ for the centre of mass; also $\cos2\theta,\sin2\theta$ for the inertia). The nearest sample to a true extremum is within $h/2$ of it, and Bernstein's inequality $\lVert T''\rVert\le n^2\lVert T\rVert$ bounds the curvature there, so a sampled extremum misses the true one by at most $n^2Ah^2/8$, with $A$ the half-range of that quantity over a full turn ($n=1$ for $\mathbf r_{\mathrm{cm}}$, $n=2$ for $J$; for $h=5°$ the centre-of-mass bound is $9.5\times10^{-4}A$ and the inertia bound is $3.8\times10^{-3}A$). A principal moment is an eigenvalue, so Weyl's inequality makes it Lipschitz in $\theta$ with the constant $\lVert\mathbf J'\rVert_2\le2\max_\theta\lVert\mathbf J(\theta)-\mathbf J(0)\rVert_2$, and the error is at most $\max_\theta\lVert\mathbf J(\theta)-\mathbf J(0)\rVert_2\,h$ (a crossing of two moments is a kink, so no second-order bound exists). The test below checks all three against a 0.05° sweep.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `summary` | kg, m, kg·m², 1 | Total mass, centre of mass, tensor, principal moments and axes |
| `items` | kg, 1, kg·m² | Group mass, fraction of total and contribution about the spacecraft centre |
| `checks` | kg or 1 | Applicable mass and position checks |
| `joint_sweeps[]` | m, kg·m², rad, 1 | Per joint with a mass on it: the range, `samples`, `angle_step`, and the envelope (`min`, `max`, `min_angle`, `max_angle`) of `center_of_mass`, `inertia_diagonal` and `principal_moments`, and `principal_change`, the largest of (max − min) / written-pose value over the three principal moments, and `largest_principal_spread`, the sample with the largest difference between the largest and smallest principal moment (`spread`, its `angle` and its inertia tensor `inertia`; the written pose is a candidate). Absent when no part has a joint |
| `joint_combination` | m, kg·m², rad | With several joints that move a mass: `joints`, the number of poses `samples`, the grid step `angle_step`, and the envelope (`min`, `max`, `min_angles`, `max_angles`: one angle per joint in the order of `joints`) of `center_of_mass` and `inertia_diagonal`, and `largest_principal_spread` (`spread`, `angles`, `inertia`). Absent otherwise |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `mass` (optional) | $M_{\mathrm{lim}}-M$ in kg, un-grown total of mass × count, no system margin | Margin below 0 | — |
| Centre-of-mass box (library, optional) | Smallest of half-extent / absolute offset − 1 over axes with nonzero offset | An offset beyond its half-extent | — |

| `joint_envelope` (one per joint) | — | — | — (verdict `ok`: it reports the range, the samples, the largest change of a principal moment and of the centre of mass) |
| `joint_envelope_combined` | — | — | — (verdict `ok`: with several joints, the number of poses, the range of the centre of mass, the largest difference of principal moments and the step of the combinations) |

`mass` is the only check that can fail; the joint checks are information. Neither joint check exists for a design without a joint.

### Worked example

Run `fune -C target-wt/structure-demo analyze structure.mass_properties --json` on a private copy of `fixtures/demo-6u`. The 38 parts with a mass are included. Most parts sit in mirror pairs about $x=0$ (such as `SP_MX` and `SP_PX`) and cancel in $\sum M_i x_i$.

| Quantity | Equation | Value |
|---|---|---|
| $M$ | (1) | 5.548 kg |
| `mass` margin | — | $12-5.548=6.452$ kg |
| Remaining $M_i x_i$ (kg·m) | (1) | `RW_X` −0.003040, `RW_Y` −0.003000, `RW_Z` 0.003300, `SAP_PY` 0.009000, `CELL_MOD_1` to `_4` 0.002704, `SS_MY` −0.001050, `SS_MZ` −0.001050 |
| $x_{\mathrm{cm}}$ | (1) | $0.006864/5.548=0.001237203$ m |
| $\mathbf r_{\mathrm{cm}}$ | (1) | $(0.001237203,0.006576154,-0.002667087)$ m |
| `BUS_FRAME` $xx$ term (0.62 kg, box 0.1 × 0.226 × 0.366 m) | (1) | $0.009559987+0.000031223=0.009591210$ kg·m² |
| `BUS_FRAME` mass fraction | — | $0.62/5.548=0.111752$ |
| `CELL_MOD_1` $xx$ term (0.013 kg, box 0.3018 × 0.05 × 0.0003 m, turned 90° about $Y$) | (1) | $0.000101382+0.000243818=0.000345200$ kg·m² |
| Vehicle $J_{xx}$ | (1) | 0.112770067 kg·m² |

The demo's paddle `SAP_PY` has a sun-tracking joint (axis $+Y$, range ±90°), so the output also carries `joint_sweeps` (37 samples, 5° step) while the table above stays at the written pose. Turning the paddle by 90° moves its 0.366 m width onto the $X$ axis, so the smallest principal moment, the one about $Z$, rises from 0.044331 to 0.046724 kg·m² (written pose 0.044331). Hand check of the rise: the substrate adds $m w^2/12=0.18\times0.366^2/12=0.002009$ kg·m² and the four cell modules $4\times0.013\times0.3018^2/12=0.000395$ kg·m², about 0.0024 kg·m² in total (program 0.002393). The principal moments change by up to 5.40 % of their written-pose values, and the centre of mass moves by at most 37.5 µm in one coordinate ($x$ from 1.218 to 1.237 mm, $z$ from -2.686 to -2.648 mm).

**Panel on a drive (hand calculation of the joint test).** A 9 kg bus box $0.2\times0.3\times0.1$ m at the origin and a 1 kg thin panel $0.6\times0.4$ m at $(2,0,0)$ m on a joint about $Z$ through the origin ($M=10$ kg). The centre of mass is $0.2(\cos\theta,\sin\theta,0)$ m: a circle of radius $mr/M=0.2$ m, so $x$ runs from $-0.2$ to $0.2$ m. The bus is $\operatorname{diag}(0.075,0.0375,0.0975)$ and the panel $\operatorname{diag}(0.16,0.36,0.52)/12$ kg·m². At $\theta=0$ the offsets are $0.2$ m (bus) and $1.8$ m (panel), so $J_{xx}=0.075+0.16/12=0.088333$, $J_{yy}=0.0375+9(0.04)+0.03+3.24=3.6675$, $J_{zz}=0.0975+0.36+0.52/12+3.24=3.740833$ kg·m². At $\theta=90°$ the panel lies along $Y$ and its own inertia swaps: $J_{xx}=0.075+0.36+0.03+3.24=3.705$, $J_{yy}=0.0375+0.16/12=0.050833$, $J_{zz}$ unchanged. The program's diagonal envelope has these as minimum and maximum, at $0$ and $\pm90°$. A part mounted on the panel moves with it: a 0.5 kg point at $(3,0,0)$ m takes the $x$ minimum to $-3.5/10.5$ m, and held fixed it would give $(-2+1.5)/10.5$ m.

For `BUS_FRAME` the offset is $\mathbf d=(-0.001237203,-0.006576154,0.002667087)$ m. For the turned `CELL_MOD_1` the long side lies along body $Z$, so its local $zz$ moment is the body $xx$ moment.

### Limits

- Box dimensions do not capture non-uniform mass distribution, internal cavities or offsets of a part's centre of mass.
- Repeated copies at one point omit their physical spacing.
- Products of inertia are exact for the boxes but only as good as each box's placement.
- The envelope is for rigid parts turning about one axis through the part origin, and its stated error is the one of the grid step. Several joints are also searched in combination. When their number makes the grid coarser than 5°, the refinement finds the extreme near the best grid point, not necessarily the largest over all angles. A `fixed` joint is applied at its `angle` in both the headline and the envelope (the law in effect: of the configuration, else of the case's mode, else of the part); a `sun_tracking` joint is at $\theta=0$ in the headline. The launch analyses take the placement of the launch configuration (or the base placement) and turn no part by a joint, because deployables are held down at launch. How the natural frequencies of the deployed spacecraft change with a joint angle is out of scope. A joint reaches them only through the propellant mass, when they compute the tank loads from the maneuvers (no written load) and an RCS thruster names a tank: the unloading propellant comes from `aocs.rw_unloading`, which applies the `fixed` angles. The AOCS analyses take their worst case from this envelope, not from the headline (see [aocs.md](aocs.md)).

### Verification and source

`mass_properties.rs` tests a single box, two point masses (parallel axis), nonzero products of inertia, a rotated box that swaps axes, the principal axes of a rotated rod, and count scaling with the mass check, all against hand results. `mass_properties/joint_sweep/tests.rs` checks the panel-on-a-drive hand values above, the mounted part, a written range, a design without a joint (no new field, the same summary), the note for several joints, and the step error against a 0.05° sweep; `fixed_joint_pose.rs` (projection) checks the headline at a fixed angle, chained fixed joints and a tracking joint mounted on a fixed one against hand values; `mass_properties/attitude/tests.rs` checks what the attitude analyses take from the envelope (in aocs.md) with the same hand values. Source: [mass properties](../../crates/lib/analysis/src/structure/mass_properties.rs), [projection](../../crates/app/projection/src/mass_geometry.rs), [symmetric eigenanalysis](../../crates/lib/astro/src/math/eigen.rs).

## structure.external_geometry — External geometry

### What it answers

What cross section does the vehicle present by direction, where is its projected centroid, and how much box surface is exposed?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Oriented part boxes | Silhouette union (2) | Projected area $A$ | — |
| Projection directions | Centroid (2) | Centroid $\mathbf c$ | |
| | Hemisphere mean (2) | Mean $\overline A$, sampled extremes | |
| | Exposed faces (2) | Exposed area $A_{\mathrm{exposed}}$ | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Oriented boxes | $B_i$ | m | `size`, mount pose, configuration | At least one usable box required |
| Projection directions | $\hat{\mathbf d}$ | 1 | Body axes and standard quadrature in the analysis | 3 axes and 384 quadrature directions |

A part without a positive `size` is listed and left out. If no part has a box, the projection reports a missing input.

### Equations

The silhouette of one box along $\hat{\mathbf d}$ is the convex hull of its eight corners projected onto the plane through the body origin perpendicular to $\hat{\mathbf d}$. The projected area is the exact area of the union of these silhouettes, so boxes that hide each other are not counted twice. The union is swept in slabs cut at every vertex height and edge crossing, so there is no grid and no resolution parameter.

![Two overlapping silhouettes cut into horizontal slabs, with the union interval and centroid marked](../assets/figures/structure-silhouette.svg)

*The union is measured exactly by cutting the plane into slabs at every vertex height and edge crossing.*

The centroid of the union is a point in body coordinates on that plane. The aerodynamic and solar-pressure torque analyses use it as the centre of pressure for a uniform load on the silhouette, and their torque arm is its difference from the centre of mass projected on the same plane.

$\mathcal U$ is the projected silhouette, $\mathbf x$ a point on its plane in m, $A$ its area in m² and $\mathbf c$ the centroid in m. $A_f$ is a box face area and $A_{\mathrm{covered},f}$ the area of the union of the footprints of other boxes on that face, both in m². $\theta$ and $\varphi$ are polar and azimuth angles in rad. $A(\theta,\varphi)=A(-\hat{\mathbf d})$ is equal for opposite directions, so the mean over the sphere is an integral over a hemisphere.

```math
\begin{aligned}
\mathcal U &= \bigcup_i (\mathbf I_3-\hat{\mathbf d}\hat{\mathbf d}^{\mathsf T}) B_i,\quad
A=\int_{\mathcal U}dA,\quad \mathbf c=\frac{\int_{\mathcal U}\mathbf x\,dA}{A},\\
\overline A&=\frac1{2\pi}\int_0^{2\pi}\int_0^{\pi/2} A(\theta,\varphi)\sin\theta\,d\theta\,d\varphi,\qquad
A_{\mathrm{exposed}}=\sum_f(A_f-A_{\mathrm{covered},f}).
\end{aligned}\tag{2}
```

**Directions.** The three body axes are evaluated first, then a product Gauss–Legendre rule on the hemisphere: 12 polar points with the $\sin\theta$ weight and 8 azimuth points in each of 4 quadrants ($12\times32=384$ directions; the quadrant boundaries hold the kinks of a box's projected area). The minimum and maximum are taken over all 387 directions, so the maximum is a lower bound and the minimum an upper bound of the true extremes.

**Exposed area.** It is measured face by face. A box whose eight corners lie within 0.1 mm inside another single box is internal and neither exposes faces nor covers others. On each face of a non-internal box, the cross sections of other boxes crossing its plane and the contact footprints of boxes touching it within 0.1 mm are united and subtracted. Opposite-facing contact areas are subtracted from both faces. When outward faces overlap in the same plane, the shared area belongs to the box whose part ID sorts first. Each exposed face is binned by the axis along which its normal is largest, with its sign.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `projected` | m², m | Area and centroid for X, Y and Z |
| `mean_projected_area`, `min_projected`, `max_projected` | m², 1 | Directional mean and sampled extremes with directions |
| `exposed_area`, `exposed_by_direction`, `exposed_by_part` | m² | Exposed face totals |
| `internal_parts`, `skipped`, `repeated` | — | Containment and geometry diagnostics |

### Checks and verdicts

`external_geometry` is an `ok` summary with no area threshold or margin. Unusable boxes are listed, and with no usable box the analysis stops with an input error.

### Worked example

Run `fune -C target-wt/structure-demo analyze structure.external_geometry --json` (base placement, paddle `SAP_PY` deployed; 36 boxes). `EPT` is a box 0.09 × 0.09 × 0.06 m centred at $(0,0.06,-0.155)$ m, so it spans $z=-0.185$ to $-0.125$ m. It is not internal because it sticks 2 mm out of `BUS_FRAME` ($z\ge-0.183$ m). Its $-z$ face lies 1 mm outside `PANEL_MZ` ($z=-0.184$ to $-0.182$ m), more than the 0.1 mm tolerance, so it is fully exposed. On each side face the part with $z<-0.184$ m is a strip 1 mm × 0.09 m uncovered by the frame or the panel. The $+z$ face is covered.

| Quantity | Equation | Value |
|---|---|---|
| X projected area | (2) | 0.1671386 m² |
| X centroid | (2) | $(0,0.111115881,-0.000189005)$ m |
| Mean $\overline A$ | (2) | 0.108375879 m² |
| Sampled minimum (along $Z$), maximum | (2) | 0.02501535 m², 0.17238271 m² |
| Directions | — | $3+12(4\times8)=387$ |
| Internal parts | — | 15, for example `BAT` inside `BUS_FRAME` |
| `EPT` exposed area | (2) | $0.0081+4(0.00009)=0.00846$ m² |
| Exposure by direction | (2) | $2(0.39113060+0.11142686+0.02501535)=1.05514562$ m², equal to `exposed_area` |

### Limits

- Sampled extremes bound the observed range only.
- A box enclosed jointly by several boxes, but by no single box, can still contribute exposed faces.
- The centroid assumes uniform projected loading and no face-dependent coefficients.
- The 384-direction mean agrees with the closed form for one box to about $10^{-15}$ (axis-aligned) and $10^{-3}$ (general angle), from tests on 40 random orientations in the code comments.

### Verification and source

`external_geometry/tests/report.rs` checks a single 0.3 × 0.2 × 0.1 m box: projected areas 0.02, 0.03 and 0.06 m², mean $(xy+yz+zx)/2=0.055$ m² and surface 0.22 m². Other tests check the hemispherical mean against that closed form, rigid-motion invariance, and exposed area against hand-counted surfaces. Source: [report](../../crates/lib/analysis/src/structure/external_geometry.rs), [geometry](../../crates/lib/analysis/src/structure/external_geometry/geometry.rs), [exposed area](../../crates/lib/analysis/src/structure/external_geometry/exposed.rs).

## structure.interference — Part interference

### What it answers

Which unrelated part boxes overlap more than the tolerance, and which shallow, slender overlaps look like edge contact?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Boxes, mount chains | Projection radius, gap (3) | Penetration $d_{\mathrm{pen}}$ | `overlap:<first>:<second>` |
| Tolerance $\delta$ | Penetration depth (3) | Overlaps, edge contacts | `interference` |
| Accepted findings | Edge-contact test | Minimum clearance | `joint_clearance` |
| Joints, ranges | Sweep over the range (3a) | Overlaps over each joint range | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Oriented boxes and mount relationships | $\mathbf r_A,\hat{\mathbf u}_{Ai},h_{Ai}$ | m, 1, m | `size`, poses, mount chains | Parts without usable boxes are skipped |
| Penetration tolerance | $\delta$ | m | `analysis.structure.interference_tolerance` | 0.0001 m |
| Accepted findings | — | — | `analysis.structure.acknowledged`, `finding = "interference"` | None |
| Joint, axis, pivot, range | $\mathbf a,\mathbf p,[\theta_{\min},\theta_{\max}]$ | 1, m, rad | `[joint]` of a part ([model.md §7.12](../model.md)), axis in body axes, pivot = the part origin | None: written pose only. A zero axis is a missing input naming the joint. A `sun_tracking` joint without `range` is a full turn (a range wider than four turns is an input error); a `fixed` joint is evaluated at its written `angle` only (nothing is added when that angle is 0) |
| Parts moved by a joint | — | — | The jointed part and everything mounted on it (`pose::moving_joints`) | — |

### Equations

Two convex boxes are disjoint if some axis separates their projections. For boxes it is enough to test the face normals of both and the cross products of their edge directions (the separating-axis theorem, at most 15 axes). The largest gap over those axes is the signed separation. A negative value is the penetration depth, and moving one box that far along the axis separates them. For disjoint boxes the largest gap is a lower bound of the true distance, exact when two faces face each other.

![Two boxes projected on a candidate axis, with the half-lengths s_A and s_B and the gap g](../assets/figures/structure-sat.svg)

*On each candidate axis the gap is the centre distance minus the two projection radii.*

For each candidate unit axis $\hat{\mathbf n}$, box $A$ has centre $\mathbf r_A$, unit local axes $\hat{\mathbf u}_{Ai}$ and half-lengths $h_{Ai}$. $s_A$ is the projection radius, $g$ the signed axis gap and $d_{\mathrm{pen}}$ the penetration, all in m. Box $B$ uses the same notation.

```math
s_A(\hat{\mathbf n})=\sum_i h_{Ai}|\hat{\mathbf n}\cdot\hat{\mathbf u}_{Ai}|,\qquad
g(\hat{\mathbf n})=|\hat{\mathbf n}\cdot(\mathbf r_B-\mathbf r_A)|-s_A-s_B,\qquad
d_{\mathrm{pen}}=\max(0,-\max_{\hat{\mathbf n}}g).
\tag{3}
```

Unordered pairs are scanned in ID order. Pairs on one mount chain (one part an ancestor of the other) are not judged, while siblings and parts on different branches always are. If $d_{\mathrm{pen}}\le\delta$ the pair is not an overlap, and its gap $\max(0,g)$ is a candidate for the minimum clearance (touching pairs give 0).

**Edge contact.** Panel boxes are centred on the face of their mount, so they overlap by half a thickness at shared corners. An overlap is reported as an edge contact, even beyond the tolerance, if it is a sliver along one edge of both boxes. Let $e_k$ be the length along axis $k$ of the interval of the other box's projection that overlaps the box range, $t$ the smaller of the two boxes' shortest sides and $\epsilon=\max(\delta,10^{-9}\,\mathrm{m})$. In both boxes the axis with the longest interval is the edge direction and the other two are the cross section. Both cross-section intervals must satisfy $e_k\le t+\epsilon$ and end at the box edge within $\epsilon$. The edge-direction length must be at least 4 times the larger cross-section interval, and the smaller volume bound $\prod_k e_k$ at most 2% of the smaller box volume. Other overlaps are reported by decreasing depth and matched with acknowledged pairs in either order.

**Over a joint range.** The result above is for the written pose ($\theta=0$) and is not changed. For each joint with a range the analysis also turns the boxes the joint moves (the jointed part and its mount-chain descendants) about the axis $\mathbf a$ through the pivot $\mathbf p$ with `RigidMotion`, the same motion the mass properties sweep, the power shadows and the thermal shadows use, $\mathbf r_i\to\mathbf p+\mathbf R(\mathbf a,\theta)(\mathbf r_i-\mathbf p)$ and $\mathbf R_i\to\mathbf R(\mathbf a,\theta)\mathbf R_i$, on the **same grid of angles as the mass properties sweep** (`structure::joint_range`: both ends of the range, step at most 5°), and judges every pair of one moved box and one box that does not move by (3), with the same tolerance, the same edge-contact rule and the same mount-chain exclusions. Pairs in which both boxes move together do not change and are not swept. This sweep turns each joint alone, with the others at the written pose.

*Several joints together.* A pair whose relative position depends on more than one joint is also judged with those joints turned together. A joint that moves both boxes is left out, because it does not change their relative position. The motion of each box composes the remaining joints of its mount chain, child first and then parent. The angles are every combination of the angles of the sweeps, and a `fixed` joint contributes only its written angle. The number of combinations of one pair is limited to 20 000. Two full turns at 5° fit (5 329). A larger product is thinned evenly, both ends kept, and the deepest pose found is refined by moving one joint at a time over all its 5° angles. A thinned grid can miss a contact that lies between its points. Pairs whose reachable spheres do not meet are skipped, which cannot change the result. The deepest pose becomes the `joints_combined` row of the pair when it is deeper than the written pose and every single-joint angle. The check `joint_clearance_combined` gives the number of pairs, the number of poses and the step. The extra work is cut by two tests that only skip pairs that cannot touch: a pair is skipped for the whole joint if the sphere around the moved box, swept about the pivot, misses the sphere around the other box, and at each angle if the two spheres around the boxes are apart.

**Step error.** A point at distance $R$ from the axis moves by the chord $2R\sin(\Delta\theta/2)$ when the joint turns by $\Delta\theta$. With grid step $h$ every angle of the range lies within $h/2$ of a sample, so no point of a moved box is farther than

```math
m=2R\sin\frac{h}{4}
\tag{3a}
```

from where it is at the nearest sample (between two adjacent samples it moves $2R\sin(h/2)$). $R$ is the largest distance from the axis of the spheres around the moved boxes (reported as `reach`). An overlap deeper than $\delta+m$ at some angle still exceeds the penetration tolerance at the nearest sample. If that sample is classified as edge contact, the interference finding can still be missed. The reported intervals group consecutive overlap samples, and the result states $m$ per joint (`miss_margin`) and in each range finding.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `parts_judged`, `pairs_judged`, `pairs_in_mount_chain` | 1 | Counts of usable parts, comparisons and mount exclusions |
| `overlaps` | m, 1 | Penetration, separating direction and acknowledgement (written pose) |
| `edge_contacts`, `min_clearance` | m | Slivers, and the smallest gap among pairs that do not overlap by more than the tolerance |
| `joint_overlaps[]` | m, rad | Pairs that overlap at some angle of a joint range: `first`, `second`, `at_written_pose` (the pair also overlaps at the written pose, has its row in `overlaps` and is listed only if the overlap changes over the range), acknowledgement, and per joint `by_joint[]`: `intervals` (`from_angle` to `to_angle`: consecutive overlap samples), `worst_depth`, `worst_angle`, `separation_axis`. Worst first. `joints_combined` is the deepest pose with several joints moved together (`angles` per joint, `worst_depth`, `separation_axis`), present only when it is deeper than the other values; a pair that meets only then has an empty `by_joint`. Absent without a joint |
| `joint_sweeps[]` | rad, m | Per swept joint: range, `samples`, `angle_step`, `items_swept` (pairs compared), `reach`, `miss_margin`. Absent without a joint |
| `joint_combination` | rad, 1 | With several swept joints: `pairs` (the pairs that depend on more than one joint and can meet), `samples` (poses judged), `angle_step` (the coarsest step), `unsearched_pairs` (pairs with too many joints to combine) |
| `skipped`, `repeated`, `checks` | — | Coverage and verdicts |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `overlap:<first>:<second>` | — | None | Each unacknowledged overlap |
| `interference` | — | None | `ok` summary if there are no overlaps, even with fewer than two boxes (it also says when the joint ranges were swept) |
| `joint_clearance` (one per swept joint) | — | None | `ok`: the range, the samples, the pairs compared and the step limit $m$ |
| `joint_clearance_combined` | — | None | `ok`: with several joints, the pairs and poses judged with the joints moved together, and the step |

**An overlap over a joint range follows the rule of an overlap at the written pose.** A pair that is clear at the written pose but overlaps at some swept angle gets the same check key `overlap:<first>:<second>` (the pair is the same finding) with a warning whose text names the joint, the angle intervals, the worst depth and its angle, and $m$. A pair that also overlaps at the written pose keeps its row and check; if the overlap changes over the range, the check text gains the range. An acknowledgement is per pair, so an acknowledged pair stays acknowledged over the range (an `ok` check that starts with the reason), and `acknowledged.stale` counts a range-only pair as a live finding. An acknowledged overlap stays in the output with an `ok` check whose text starts with the reason. Edge contacts and contacts within the tolerance produce no check, over the range either.

### Worked example

Run `fune -C target-wt/structure-demo analyze structure.interference --json` (base placement; 36 boxes, 57 mount-chain exclusions). `EPT` spans $z=-0.185$ to $-0.125$ m and `PANEL_MZ` $-0.184$ to $-0.182$ m. For $\hat{\mathbf n}=\hat{\mathbf z}$ the centre distance is $|-0.183-(-0.155)|=0.028$ m and the radii are $0.030$ and $0.001$ m. The $x$ and $y$ axes give gaps of about $-0.095$ and $-0.098$ m, so $z$ is the largest. `PANEL_MX` and `PANEL_MY` overlap along the shared edge by 0.75 × 0.75 × 366 mm, with each cross-section interval below $t=1.5$ mm and touching the box edge.

| Quantity | Equation | Value |
|---|---|---|
| Pairs judged | — | $36(36-1)/2-57=573$ |
| Overlaps, edge contacts | — | 5, 12 |
| `EPT`–`PANEL_MZ` gap $g$ | (3) | $0.028-0.031=-0.003$ m |
| `EPT`–`PANEL_MZ` $d_{\mathrm{pen}}$ | (3) | 3.00 mm, warns |
| Sun-sensor pairs such as `SP_MX`–`SS_MX` | (3) | 5.30 mm, warn |
| `SAP_PY`–`SP_PY` | (3) | 1.00 mm, acknowledged, `ok` check |
| `PANEL_MX`–`PANEL_MY` | (3) | 0.75 mm, edge contact (length 488 times the cross section, volume 0.17% of the smaller box), no check |
| Minimum clearance | — | 0 m (first pair `PANEL_MZ`–`SAP_PY`) |

**Panel on a joint (hand calculation of the joint test).** A panel box $1.0\times0.02\times0.2$ m centred at $(0.5,0,0)$ m on a joint about $Z$ through the origin, and a fixed cube of side 0.1 m centred at $(0.8,0.2,0)$ m (its lower face at $y=0.15$ m, $x$ from 0.75 to 0.85 m). At $\theta=0$ they are 0.14 m apart. The upper face of the panel ($0.01$ m from its mid-plane) meets the lower right corner $(0.85,0.15)$ of the cube when $0.15\cos\theta-0.85\sin\theta=0.01$, that is $\theta_0=\arccos(0.01/R)-\operatorname{atan2}(0.85,0.15)$ with $R=\sqrt{0.15^2+0.85^2}$, about 9.3°. The lower face leaves the upper left corner $(0.75,0.25)$ at $\theta_1=\arccos(-0.01/R')-\operatorname{atan2}(0.75,0.25)$, $R'=\sqrt{0.25^2+0.75^2}$, about 19.2°. With a range of 0 to 30° (step 5°) the program reports one interval, 10° to 15°: it starts within one step of $\theta_0$ and ends within one step of $\theta_1$ (the samples inside the overlap). The depth at a sample is the gap along the panel normal, $0.01+0.05(\cos\theta+\sin\theta)-|0.2\cos\theta-0.8\sin\theta|$, and the test compares the reported worst depth and angle with it. The sphere around the panel reaches $0.5+\sqrt{0.5^2+0.01^2+0.1^2}$ m from the axis, which gives $m$ by (3a).

### Limits

- Bounding boxes can overpredict interference.
- Minimum clearance is a separating-axis gap, which can differ from the shortest Euclidean distance.
- The edge heuristic does not inspect real mating geometry.
- A child that sticks out of its ancestor's box is not seen, because ancestors are not judged.
- Joint ranges are sampled (step error (3a)): a contact between samples can be missed if it is shallower than $\delta+m$ or if the nearby samples are classified as edge contacts. Several joints are also judged in combination, on a grid that is coarser than 5° when a pair depends on many joints. A `fixed` joint is evaluated at its written angle only, and the headline result (the written pose) does not apply that angle. Stops, cable runs and the timing of a motion are not modelled: an angle in the range is treated as reachable. A configuration can fix a joint with a `[joint.<PART>]` table, and then only that angle is evaluated. The demo's `STOWED` (paddle folded flat onto the +X face) writes none, so it is swept over the whole range and reports overlaps at angles the folded, latched paddle cannot reach; read those rows as what a drive that were released would do.

### Verification and source

`interference/tests.rs` checks cube penetration and axis, the tolerance boundary, the smallest clearance, excluded ancestors, acknowledgements, panel-corner slivers versus a sensor sunk into a panel, and input-order independence. `interference/range_tests.rs` checks the panel-on-a-joint hand values above (start and end of the interval within one step, the worst depth and angle), the step-error bound against a 0.1° sweep, a clear range, acknowledged pairs, a `fixed` joint, a pair that already overlaps at the written pose, pairs that move together, the shared grid, and a design without a joint (no new field); the projection test `interference_joint.rs` checks that the moved boxes, the carriers and the joint pivot, axis and range come from `pose::moving_joints` and `pose::joint_motion`. Source: [interference analysis](../../crates/lib/analysis/src/structure/interference.rs), [box separation](../../crates/lib/analysis/src/structure/interference/obb.rs), [edge classification](../../crates/lib/analysis/src/structure/interference/edge_contact.rs), [joint sweep](../../crates/lib/analysis/src/structure/interference/swept.rs), [shared joint grid](../../crates/lib/analysis/src/structure/joint_range.rs).

## structure.cone_clearance — Plume and field-of-view clearance

### What it answers

Does a spacecraft part box enter a thruster plume, sensor field of view or antenna beam? The sensor roles are `star_tracker`, `sun_sensor` and `camera`.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Carrier axis, half-angle | Apex (4) | Apex $\mathbf p_0$ | `obstruction:<carrier>:<part>` |
| Carrier, obstacle boxes | Cone membership (4) | Obstruction distance, angle | `cone_clearance` |
| Range $R_{\mathrm c}$ | Nearest in-cone point | | `joint_clearance` |
| Joints, ranges | Sweep over the range | Intrusions over each joint range | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Carrier axis and half-angle | $\hat{\mathbf a},\theta$ | 1, rad | Thruster `direction` reversed and `plume_half_angle`. Sensor `boresight` and `fov_half_angle`. Antenna `boresight` and half the full half-power `beamwidth` | Required for a carrier to be judged |
| Cone apex | $\mathbf p_0$ | m | `cone_apex` (part frame), or a nozzle's `position` | Where the axis leaves the carrier's own box |
| Nozzles | $\hat{\mathbf a},\theta,\mathbf p_0$ | 1, rad, m | Thruster `nozzles`: `exhaust`, `half_angle`, `position` of each named nozzle | One plume from `direction`. A nozzle without `half_angle` uses `plume_half_angle`, without `position` the `cone_apex` |
| Carrier and obstacle boxes | $B_i$ | m | `size`, mount pose and configuration | Unsized obstacles skipped. Unsized carrier uses part origin |
| Range | $R_{\mathrm c}$ | m | `analysis.structure.cone_clearance_range` | Diagonal of the body-aligned bounding box of usable boxes, carrier origins and the written apex of every carrier and nozzle (its `position`, or else `cone_apex`; also when it is listed in `skipped_carriers`), and, for each joint except a `fixed` one at angle 0, the whole sphere about its pivot that the boxes, carrier origins and written apexes it moves can reach (so the default drops nothing at any joint angle; a written value applies to the sweep as well) |
| Accepted findings | — | — | `analysis.structure.acknowledged`, `finding = "cone_clearance"` | None |
| Joint, axis, pivot, range | $\mathbf a,\mathbf p,[\theta_{\min},\theta_{\max}]$ | 1, m, rad | `[joint]` of a part ([model.md §7.12](../model.md)) | None: written pose only. A zero axis is a missing input naming the joint. A `sun_tracking` joint without `range` is a full turn (a range wider than four turns is an input error); a `fixed` joint is evaluated at its written `angle` only |
| Parts moved by a joint | — | — | The jointed part and everything mounted on it (`pose::moving_joints`); a carrier on such a part turns its cone | — |

A carrier without an axis, with a zero axis, without a half-angle or with one outside $(0,\pi/2)$ is listed in `skipped_carriers` and not judged. If carriers were given but every one was skipped, so that no cone was judged, the `cone_clearance` summary is a `warning` (not `ok`) and says that nothing could be judged.

### Equations

The cone is a circular cone with apex $\mathbf p_0$, cut off by a sphere of radius $R_{\mathrm c}$ about the apex. The apex is the written `cone_apex` (or the `position` of the nozzle), turned and moved to the body frame with the part's pose. When neither is written, it is where the forward ray from the carrier centre first crosses a face of its own box. Without a box, the apex is the part origin. The carrier's own box and its mount-chain relatives are excluded, except a mount ancestor whose box does not contain a written apex: that box is judged like any other.

![Carrier box, apex on the exit face, cone with half-angle and range cap, and an obstacle box crossing the cone](../assets/figures/structure-cone.svg)

Without a written apex, the box face crossed by the axis sets it. The analysis tests the finite cone against each candidate obstacle box in the body frame.

$\mathbf p_0$ is the apex in m, $\mathbf r_0$ the carrier centre, and $\mathbf q=\mathbf x-\mathbf p_0$ the vector to a point $\mathbf x$ of an obstacle box, in m. The carrier box axes and half-lengths are $\hat{\mathbf u}_i,h_i$. The equation for $\mathbf p_0$ gives the default apex. A point lies in the finite cone when both the angle condition (with $\cos\theta$) and the range condition (with $R_{\mathrm c}$) hold.

```math
\mathbf p_0=\mathbf r_0+\hat{\mathbf a}\min_{i:\,|\hat{\mathbf a}\cdot\hat{\mathbf u}_i|>0}\frac{h_i}{|\hat{\mathbf a}\cdot\hat{\mathbf u}_i|},\qquad
\mathbf q\cdot\hat{\mathbf a}\ge\lVert\mathbf q\rVert\cos\theta,\qquad
\lVert\mathbf q\rVert\le R_{\mathrm c}.
\tag{4}
```

**Search.** In coordinates centred on the apex, a box that contains the apex has distance and angle zero. Otherwise the least angle to the axis is angle 0 if the forward axis hits the box (slab ray test), else it lies on one of the 12 box edges. If it is within the half-angle, the nearest in-cone point of the box (from vertices, edge and face candidates) gives the obstruction distance. A box beyond $R_{\mathrm c}$ is not reported. The reported minimum angle uses the entire box, even where the range clips it. Obstructions are sorted by distance, then part ID.

**Over a joint range.** The result above is for the written pose and is not changed. For each joint with a range the analysis repeats the test of (4) at the angles of the **same grid as the mass properties sweep** (`structure::joint_range`), turning with `RigidMotion` either the boxes the joint moves (obstacles) or, when the carrier is on the jointed part or mounted on it, the cone (the apex as a point, the axis as a rotation; the half-angle and the range do not change). A carrier and a box that move together do not change and are not swept; the carrier's own box and its mount-chain relatives are excluded as before (for a written apex, a mount ancestor is excluded only at the angles where its box contains the apex). This sweep turns each joint alone, with the others at the written pose. A (carrier, box) pair whose relative position depends on more than one joint is also judged with those joints turned together, by the same rules as in the interference check (the joints chosen per pair, the limit of 20 000 combinations and the refinement). The pose nearest to the axis becomes the `joints_combined` row, and the check `joint_clearance_combined` gives the step. Pairs are skipped without testing only when they cannot touch (the sphere about the apex with radius $R_{\mathrm c}$ against the sphere around the box, for the whole joint when swept about the pivot and at each angle). The measure is the existing one: the least angle to the axis (smaller is deeper; 0 when the axis hits the box) and the nearest in-cone distance; the worst sample is the one with the smallest angle, then the smallest distance.

**Step error.** As for interference: with grid step $h$ and $R$ the largest distance from the axis of the moved items (the box spheres, or the apex distance plus $R_{\mathrm c}$ for a moved cone), the moved item is at most $m=2R\sin(h/4)$ from where it is at the nearest sample. An intrusion deeper than $m$ in that sense is found at a sample; a shallower one between two samples can be missed, and interval ends are uncertain by one step. The result states $m$ per joint (`miss_margin`) and in every range finding.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `range`, `cones` | m, rad, 1 | Range and each cone's apex, angle and axis, and `nozzle` when the cone belongs to a named nozzle (also in `joint_obstructions` and `skipped_carriers`) |
| `cones[].obstructions` | m, rad | Nearest in-cone distance, least angle and acknowledgement (written pose) |
| `joint_obstructions[]` | m, rad | Parts that enter a cone at some angle of a joint range: `carrier`, `part`, `at_written_pose` (the part is also in the cone at the written pose, has its row in `obstructions` and is listed only if it changes over the range), acknowledgement, and per joint `by_joint[]`: `intervals` (`from_angle` to `to_angle`: sample angles, ends uncertain by one step), `worst_min_angle`, `worst_min_distance`, `worst_angle`. `joints_combined` is the pose nearest to the axis with several joints moved together (`angles` per joint, `worst_min_angle`, `worst_min_distance`), present only when it is nearer than the other values. Absent without a joint |
| `joint_sweeps[]` | rad, m | Per swept joint: range, `samples`, `angle_step`, `items_swept`, `reach`, `miss_margin`. Absent without a joint |
| `joint_combination` | rad, 1 | As in the interference check, for the (carrier, box) pairs |
| `unswept_joints[]` | — | A joint whose values cannot be swept (for example a non-finite fixed angle): `id` and `reason`. Absent when every joint was swept. Read this, not the exit code, to tell "swept, no hit" from "not swept". While it is not empty and no unacknowledged hit is flagged, the obstruction KPI shows no value instead of an all-clear count |
| `skipped_carriers`, `skipped`, `checks` | — | Missing data and findings |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `obstruction:<carrier>:<part>` | — | None | Each unacknowledged hit, including tangency within tolerance. Nozzles of one carrier that hit the same part share one check |
| `cone_clearance` | — | None | `ok` summary if there are no hits (it also says when the joint ranges were swept); `warning` if there are no hits but a joint could not be swept (`unswept_joints`), or if carriers were given but none could be judged |
| `joint_clearance` (one per swept joint), `joint_clearance_combined` | — | None | `ok`: the range, the samples, the pairs compared and the step limit; with several joints, the pairs and poses judged with the joints moved together, and the step. `warning` for a joint that could not be swept, with its name and the reason |

**A hit over a joint range follows the rule of a hit at the written pose.** A part that is outside a cone at the written pose but inside it at some swept angle gets the same check key `obstruction:<carrier>:<part>` with a warning that names the joint, the angle intervals, the nearest angle and distance and the step limit. A part that is also in the cone at the written pose keeps its row and check, and the text gains the range if it changes. An acknowledgement matches an ordered pair (carrier, part) and records the same hit with `ok`, over the range too. One that names a configuration applies only when that configuration is in effect. There is no signed clearance margin. A joint whose values cannot be swept (for example a non-finite fixed angle) is left out of the sweep, listed in `unswept_joints` and given a `joint_clearance` warning that names it and the reason; the result at the written pose is kept. When there are no hits (the only case in which the summary `cone_clearance` is produced), that summary becomes a warning that says the joint's range was not swept (so a part that enters a cone only there is not ruled out); when there are hits, their `obstruction` checks stand in for the summary, and the `joint_clearance` warning and `unswept_joints` remain. The exit code stays 0 for a warning, so automation reads `unswept_joints`. (`structure.interference` differs: a joint that moves a judged box and cannot be swept fails the analysis.)

### Worked example

Run `fune -C target-wt/structure-demo analyze structure.cone_clearance --json` (base placement). The star tracker `STT` (half-angle 10°) has its axis along $-Y$ and its box centre at $y=-0.068$ m. Its 0.09 m side lies along the axis, so the distance to the exit face is $0.045$ m. The `SP_MY` box centre is at $y=-0.115$ m with thickness 0.0016 m along $y$. No sun sensor is obstructed at the written pose. Over the joint range of the paddle `SAP_PY`, the cone of the sun sensor `SS_PX` (half-angle 60°) is entered by the paddle and its cell modules at the larger turning angles (the table below is for `STT`). The sun sensor `SS_PY`, which stood on the +Y face next to the hinge, was in the paddle's swept region (it overlapped `SAP_PY` between −15° and −5°) and in its cone at every angle, so the demo has it on the −Z face as `SS_MZ`; `SS_PX` and `SS_MX` sit at $y=-80$ mm, away from the paddle.

| Quantity | Equation | Value |
|---|---|---|
| Cones judged, obstructed (`STT` at the written pose, `SS_PX` over the joint range) | — | 7, 2 |
| Range $R_{\mathrm c}$ | — | 0.883827092 m |
| `STT` apex | (4) | $y=-0.068-0.045=-0.113$ m |
| `SP_MY` face nearest the apex | — | $y=-0.115+0.0016/2=-0.1142$ m |
| Obstruction distance, angle | (4) | $0.1142-0.113=0.0012$ m, 0 |

### Limits

- Cones approximate the field, beam or plume, and boxes can overstate the obstruction. Whether a point is inside the cone is decided by its angle to the axis (tolerance 1e-12 rad), not by a length tolerance, so a very narrow cone does not take in points outside it.
- A written apex is used as it is: one placed away from the real opening moves the cone with it.
- The mount-chain exclusion hides obstruction by the carrier's own mount, unless the apex is written and lies outside the box of the mount.
- Sidelobes, reflections, plume spread beyond the cone and changes between configurations are not modelled.
- Joint ranges are sampled (with the step error of the grid): an intrusion between two samples shallower than $m$ can be missed. Several joints are also judged in combination, on a grid that is coarser than 5° when a pair depends on many joints. A `fixed` joint is evaluated at its written angle only, and the headline result does not apply that angle. Stops and the timing of a motion are not modelled: any angle in the range counts as reachable, unless the law in effect is `fixed` (the configuration's, else the mode's, else the part's; the demo's folded `STOWED` paddle writes none and is swept over its range too).

**Cone swept by a joint (hand calculation of the joint test).** A sensor at the origin with its axis along $+X$ and half-angle 30°, and a 1 mm box on a joint about $Z$ through $(3,0.4,0)$ m, at $(3,2.4,0)$ m at $\theta=0$ (38.7° from the axis, outside). Its centre is $(3-2\sin\theta,\;0.4+2\cos\theta)$ and crosses the cone edge $y=x\tan30°$ at $\theta=30°+\arccos\!\big((3\tan30°-0.4)\cos30°/2\big)\approx84.8°$. With a range of 0 to 90° the first sample inside is 85°, within one step, and the worst sample is the end of the range, 90° (centre $(1,0.4)$, 21.8° from the axis). For a moving cone, a sensor at the origin on a joint about $Z$ through the origin with half-angle 20° and a fixed 1 mm box at 47° (3 m): the cone reaches it when $\theta+20°\ge47°$, $\theta=27°$, and the nearest sample to 47° is 45°, 2° from the axis.

### Verification and source

`cone_clearance/range_tests.rs` checks the two hand calculations above (first sample within one step, worst sample and angle), a cone that does not reach the part, an acknowledged pair, a `fixed` joint, a carrier and a part that move together, and a design without a joint (no new field). `cone_clearance/cone/tests.rs` checks on-axis distance, edge tangency just inside and outside the cone, a minimum on an interior face (distance 4 for a cube at $(3,2.5,0)$), a box behind the apex, radial cut-off, a thin plate and a rotated box. Source: [cone analysis](../../crates/lib/analysis/src/structure/cone_clearance.rs), [cone geometry](../../crates/lib/analysis/src/structure/cone_clearance/cone.rs), [joint sweep](../../crates/lib/analysis/src/structure/cone_clearance/swept.rs), [projection](../../crates/app/projection/src/structure/cone_clearance.rs), [joint projection](../../crates/app/projection/src/structure/joints.rs).

## structure.static_load — Quasi-static loads

### What it answers

How much load does each connection carry at launch, and what margin remains against the specified allowables?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Dry and loaded masses, mount tree | Subtree mass | Axial, lateral and resultant loads | `interface:<mount>`, `connection:<part>` |
| Mount points and subtree centres of mass | Bending moment (5) | Interface moment | |
| Fastener counts, allowables and safety factors | Margin of safety (5) | Per-fastener forces and margins | |

### Inputs

| Quantity | Unit | Design data and defaults |
|---|---|---|
| Part and tank mass | kg | Dry `mass × count` and the tank's effective load from `propulsion.propellant`. The load is a point mass at the tank origin and is counted once per tank record. A part without a `mass` attribute in the middle of a mount chain is passed on with mass 0, so the mass behind it reaches the launch interface. |
| Axial and lateral acceleration | g₀ | `conditions.launch.load_axial` and `load_lateral`, then dispenser and launcher catalog `launch_load_axial` and `launch_load_lateral` (read on the side the case's `side` selects, as for part values). A written value with a unit must be an acceleration (a mass unit is a missing input). Required. |
| Connection allowables and fastener count | N, N·m, 1 | `[mount.load]` on the carried part. Omitted count assumes a single fastener. `analysis.structure.fastener_allowable` is the default yield shear allowable when neither shear allowable is written. |
| Launch interface allowables | N, N·m | `launch_allowable_axial`, `launch_allowable_lateral`, `launch_allowable_moment` and corresponding `launch_ultimate_*` values from the selected dispenser or, in its absence, the selected launcher. These are whole-interface allowables. |
| Safety factors | 1 | `conditions.launch.safety_factor_yield` applies to `allowable_*` and the default shear allowable (default 1.25). `safety_factor_ultimate` applies to `ultimate_*` only (default 1.4). |

### Equations

A connection carries its part and all descendants. Let $M_m$ be the carried mass, $g_0=9.80665$ m/s², $n_{a,k}$ and $n_{l,k}$ the case load factors, and $N$ the number of fasteners. The height $h_i$ is the absolute difference in body-axis $Z$ between subtree centre of mass and mount point. For `LV` (the launch vehicle; `LV` is reserved, so a part cannot be named `LV`, and in a direct input a `mount` must name a listed part or be left out for the launch vehicle; otherwise the input is rejected), the height runs from the body origin to the whole vehicle's launch centre of mass. The reported bending moment of a receiving part sums the modeled connection moments.

```math
\begin{aligned}
F_a &= M_m g_0\max_k |n_{a,k}|,\quad F_l = M_m g_0\max_k |n_{l,k}|,\\
F_{r,i} &= M_i g_0\max_k\sqrt{n_{a,k}^2+n_{l,k}^2},\quad
B_m = g_0\max_k|n_{l,k}|\sum_i M_{i,\mathrm{sub}}h_i,\\
D_a &= F_a/N,\quad D_l=F_l/N,\quad D_m=B_m,\quad
\mathrm{MS}=L/(sD)-1.
\end{aligned}\tag{5}
```

The model assumes equal sharing of axial and lateral forces across fasteners. It checks shear, tension and whole-connection moment independently and uses the lowest applicable margin across both allowable bases. Catalog forces use the whole `LV` load directly.

### Outputs

| Output | Meaning |
|---|---|
| `items` | Axial, lateral and resultant forces in N from each part's launch mass. |
| `mounts` | Receiving-part totals and individual connection rows identified by `part`. Connection rows include `tension_per_fastener` and `shear_per_fastener`. |
| `safety_factor`, `safety_factor_ultimate`, `checks` | Yield factor, ultimate factor when used, and check results. |

### Checks and verdicts

A negative margin violates the allowable. A zero corresponding load leaves the margin absent. When no child of a receiving part has `[mount.load]`, the legacy row compares the default shear allowable with the whole lateral force and leaves the internal moment at zero. If any child has mount load data, the receiving row reports totals and the individual rows carry the checks. An internal check with a missing count adds a single-fastener note when it carries **more than 25%** of total launch mass. This note by itself cannot cause a violation.

If a yield or ultimate moment allowable applies to an interface with lateral load, each child carrying mass through that interface needs a known moment arm (`cg_height` in library or JSON input). The analysis returns an input error naming the child and its mount when an arm is missing. A known arm of zero is valid.

The `LV` row has no margin or pass/fail verdict when the selected catalog interface gives no allowable. Its check reports the missing allowable and any catalog support type, such as `rails`. The design-wide default no longer applies to `LV`. `LV` is reserved for the launch vehicle: no part or group can have that ID (`fune check` reports an existing one as an error; rename it), so for a design the `LV` row and the check key `interface:LV` always mean the launcher. Input given to the analysis directly (the library or a JSON input) is checked for this ID too: a part named `LV` is rejected as an input error, so the `LV` row always means the launcher there as well.

When the tank loads lack [RCS unloading propellant that cannot be computed](propulsion.md#propulsionpropellant--propellant), the check `unloading_propellant` warns, and every mount that carries such a tank gets a warning instead of `ok`.

### Worked example

A 1 kg bracket supports a tank of dry mass 2 kg and loaded propellant 2 kg. The bracket and tank origins are 1 m and 3 m along $Z$ from the bracket mount point. At 6 g axial and 2 g lateral, a mount with four fasteners carries 5 kg. Its demand is 73.549875 N in tension and 24.516625 N in shear per fastener. The bending moment is $(1\times1+4\times3)\times2g_0=254.9729$ N·m. An 80 N yield shear allowable gives $80/(1.25\times24.516625)-1\approx1.611$. Ultimate tension and moment allowables of 100 N and 300 N·m with factor 1.5 give margins of approximately −0.094 and −0.216.

### Limits

The inputs are checked before the run: load factors and `cg_height` must be finite, part IDs must be unique (a repeated ID would count its mass twice), and each interface allowable must match a mount that has parts on it (and, with `part`, a part mounted there); otherwise the analysis returns an input error instead of ignoring the value. The scalar moment models lateral acceleration acting through a body-axis height. It omits axial eccentricity, joint stiffness, preload, prying, the distribution of bending within a bolt group, and shear–tension interaction. Material strengths do not imply connection allowables. The launch analyses use tank loads allocated by the propulsion analysis. A propulsion requirement with no assigned tank contributes to the launch-fit mass total, with no location for the static or modal model.

### Verification and source

The projection tests check the worked example, the tank mass along the mount chain, catalog allowables and the legacy default. Library tests check the multi-case load envelope, zero-load margins and cycle rejection. [Projection](../../crates/app/projection/src/structure/static_load.rs) · [Static-load analysis](../../crates/lib/analysis/src/structure/static_load.rs).

## structure.modal_estimate — Natural frequency estimate

### What it answers

What first-mode frequencies follow from idealised panel and cantilever models? Which known minimum frequencies do applicable estimates meet?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Panel sides, thickness | Rigidity, areal density (6) | Panel $f_{11}$ | Frequency limit (beams) |
| Material, mounted mass | Plate frequency (6) | Beam $f_l,f_a$ | |
| Beam data, limits | Beam roots | Margin $f/f_{\mathrm{req}}-1$ | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Panel sides and thickness | $a,b,t$ | m | Panel `size` (the two longest sides), `thickness` | Required |
| Elastic and mass properties | $E,\nu,\rho$ | Pa, 1, kg/m³ | `material`, and `analysis.structure.material.<name>.youngs_modulus`, `poisson_ratio`, `density` | Required |
| Added panel mass | $m_{\mathrm{ns}}$ | kg | Direct children's `mass` and `count` | 0 |
| Cantilever geometry, rigidities and masses | $L,EI,EA,m,M_t$ | m, N·m², N, kg, kg | Library `beams` | None from the design. Tip mass 0 kg |
| Minimum frequencies | $f_{\mathrm{req}}$ | Hz | `min_frequency_lateral`, `min_frequency_axial` (launcher or dispenser), verification requirements | No check without a limit. Beams only |

### Equations

Loaded propellant is smeared over the nearest panel on its tank’s mount chain. Frame-mounted tank mass falls outside the local panel model.

The panel is a uniform isotropic thin plate (Kirchhoff theory) with four simply supported edges. Directly mounted part masses are smeared uniformly over its area. The first mode is the lowest out-of-plane mode, one half-wave in each direction, which is Leissa's formula with $m=n=1$. Panel dimensions, modulus and density must be positive and $0\le\nu<0.5$. $D$ is plate flexural rigidity in N·m, $\mu$ areal density in kg/m² and $f_{11}$ the first panel frequency in Hz.

```math
D=\frac{Et^3}{12(1-\nu^2)},\qquad
\mu=\rho t+\frac{m_{\mathrm{ns}}}{ab},\qquad
f_{11}=\frac{\pi}{2}\left(\frac1{a^2}+\frac1{b^2}\right)\sqrt{\frac{D}{\mu}}.\tag{6}
```

The library also models a uniform Euler–Bernoulli cantilever with an optional tip point mass (no shear deformation or rotary inertia), which represents the whole vehicle as a clamped bar. For a beam with nonzero mass $m$, the lowest positive root $x$ of the frequency equation determines the lateral frequency $f_l$ in Hz. When both $EA$ and $M_t$ are present and $M_t>0$, the axial root $y$ determines $f_a$ in Hz. The roots are found by bisection on $[10^{-9},1.9]$ (bending) or $[10^{-9},\pi/2]$ (axial).

```math
\begin{aligned}
0&=1+\cos x\cosh x+(M_t/m)x(\cos x\sinh x-\sin x\cosh x),&
f_l&=\frac{x^2}{2\pi}\sqrt{\frac{EI}{mL^3}},\\
0&=y\sin y-(m/M_t)\cos y,&
f_a&=\frac{y}{2\pi}\sqrt{\frac{EA}{mL}}.
\end{aligned}
```

With zero beam mass, the tip-only lateral and axial frequencies are $\sqrt{3EI/(L^3M_t)}/(2\pi)$ and $\sqrt{EA/(LM_t)}/(2\pi)$. With nonzero beam mass and zero tip mass, the lateral root is $x=1.8751$ and the axial frequency is $\sqrt{EA/(mL)}/4$. Axial frequency requires $EA$.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `results` | Hz, 1 | Frequency by element and type, optional required frequency and margin |
| `checks` | 1 | Comparisons where limits exist |
| check `modal_estimate_scope` | — | States why there is no axial or lateral verdict (verdict ok; it only informs). Present when the input has no beam |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| Frequency limit | $f/f_{\mathrm{req}}-1$, $f$ the estimate in Hz | Margin below 0 | — (zero band) |

The design path returns local panel rows with no requirement check. It has no whole-body beam, so it gives no axial or lateral verdict, and the check `modal_estimate_scope` says so and points to `structure.modal_fem`. The whole-body frequencies come from the finite-element analysis, and [launch fit](#structurelaunch_fit--launch-vehicle-fit) compares them with the launcher's requirement.

When the tank loads lack [RCS unloading propellant that cannot be computed](propulsion.md#propulsionpropellant--propellant), the check `unloading_propellant` warns and no frequency limit is `ok`.

### Worked example

Run `fune -C target-wt/structure-demo analyze structure.modal_estimate --json`. For `PANEL_MX`, $a=0.366$ m, $b=0.226$ m, $t=0.0015$ m, $E=68.9\times10^9$ Pa, $\nu=0.33$ and $\rho=2700$ kg/m³. Mounted mass is $0.21+0.035=0.245$ kg.

| Quantity | Equation | Value |
|---|---|---|
| $D$ | (6) | $68.9\times10^9(0.0015)^3/(12\times0.8911)=21.7463$ N·m |
| $\mu$ | (6) | $2700\times0.0015+0.245/0.082716=7.0118$ kg/m² |
| $f_{11}$ | (6) | $\frac{\pi}{2}(7.4653+19.5787)\sqrt{21.7463/7.0118}=74.81$ Hz |
| $f_{11}$, unrounded | (6) | 74.8102603 Hz, matching the panel row |

### Limits

- The first plate mode represents one simply supported plate with smeared mass. Vehicle joints, support rails and concentrated components can require the coupled finite-element model.
- The beam model has no shear deformation.

### Verification and source

`modal_estimate.rs` checks a simply supported square plate by hand ($D=52.37$ N·m, $\mu=5.4$ kg/m², 244.6 Hz, and a factor $1/\sqrt2$ when the mounted mass equals the plate mass), the uniform cantilever root $x=1.875104$, the tip-mass limit against the Rayleigh formula $M+33m/140$, and the verdict. Source: [closed-form estimates](../../crates/lib/analysis/src/structure/modal_estimate.rs), [panel inputs](../../crates/app/projection/src/structure/panel.rs), [bisection](../../crates/lib/astro/src/math/roots.rs).

## structure.modal_fem — Finite-element modal analysis

### What it answers

What are the lowest coupled modes of the structure under the selected launch support, and which carry appreciable whole-body participation?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Panels, frame members | Shell and beam stiffness | Frequencies $f$ | — |
| Masses, mesh, joints | Lumped mass matrix | Mode classes | |
| Launch support | Eigenproblem (7) | Effective mass $\eta_d$ | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Panel geometry, elasticity, mass | $a,b,t,E,\nu,\rho,m$ | m, m, m, Pa, 1, kg/m³, kg | Panel `size`, `thickness`, `material` (as in modal estimate), `mass`, `count`, mount tree, `analysis.structure.modal.tie.<part>` | Required. Mass: density × thickness × area. Tie optional |
| Frame geometry and section | — | m | Structure part `size`, `member_width`, `member_wall`, `material`, `mass` | No width: no member stiffness. No wall: solid |
| Mesh interval, merge tolerance | $h,\delta$ | m | `analysis.structure.modal.mesh_size`, `analysis.structure.modal.joint_tolerance` | Smaller of 0.025 m and shortest panel side / 4. Larger of 0.001 m and half the thickest panel thickness + 0.0005 m |
| Launch support | — | — | `conditions.launch.launch_constraint`, `conditions.launch.launch_constraint_face` or catalog attributes | Required, with face where needed |
| Requested mode count | $n$ | 1 | Library `mode_count` | 6 standalone, 12 for launch fit |

Library-only inputs are `distributed_mass`, `drilling_factor` (default 0.1), and lumped masses with a footprint (the footprint is sampled on a grid over the bounding rectangle of the footprint box projected on the panel, so a diagonal footprint is spread more coarsely than its true shape). A mesh interval so small that the estimated node count exceeds 200 000 is rejected as an input error before the mesh is built (the estimate counts the grid lines that the edges of other panels add to the shared grid, so panels offset by a small distance are counted at their real size).

### Equations

Panel mid-surfaces are modelled with four-node flat shell elements (six DOFs per node, bilinear shape functions, 2 × 2 Gauss integration) and frame members with two-node Euler–Bernoulli beam elements without shear deformation. The model is linear, for trends.

**Shell element.** The stiffness sums membrane (plane stress), bending (Reissner–Mindlin), transverse shear (MITC4, with $k_s=5/6$, which prevents shear locking) and a drilling penalty with $\gamma_d=0.1$. Frame sections are solid or tubular.

![Four-node shell element with local axes, six DOFs per node, Gauss points and the MITC4 tying points](../assets/figures/structure-fem-element.svg)

*The element used for every panel.*

**Mass and mesh.** The mass matrix is lumped: each shell gives a quarter of its mass to every node with rotary inertia $(m_e/4)t^2/12$, and beam and component masses are translational only. Panels (role `panel`) on a common grid per axis (cells at most $h$) share nodes at edges and T-junctions, so they are rigidly joined. Positions closer than the merge tolerance $\delta$ are one grid line. In a box of thick plates butted together, a panel's edge lies half a thickness from its neighbour's mid-surface, so $\delta$ must exceed $t_{\max}/2$ for the edges to join. When `joint_tolerance` is not written, $\delta=\max(1\,\mathrm{mm},\;t_{\max}/2+0.5\,\mathrm{mm})$ with $t_{\max}$ the thickest panel, so the 0.5 mm allowance absorbs rounding and small placement errors. A written value is used as it is. Skewed panels join only where nodes coincide. For a skewed panel, the actual grid spacing along each side must exceed the merge tolerance. The analysis rejects a finer or equal spacing because adjacent nodes can merge. Parts of role `structure` with a `member_width` become beam members along their box edges. A component mass is tied to the panel named in `analysis.structure.modal.tie`, else the first panel or frame on its mount chain, else the nearest panel, and added to the nodes of the containing element without stiffness. Loaded propellant is a separate point mass at the tank origin and follows the tank’s attachment. Modal masses exclude growth allowances.

![Shell-panel grid, frame members and support rails with axial and lateral restraints](../assets/figures/structure-fem.svg)

*Shared panel nodes join the shells. The rail support fixes transverse translations at the nodes of the four axial edges and axial translation at their corners.*

**Boundary conditions.** The support type and face come from `conditions.launch.launch_constraint`, else the dispenser, else the launcher. The launch axis is body $Z$. Each type fixes DOFs of the nodes on faces or edges of the bounding box of all nodes, within the joint tolerance (at most half the mesh interval, so a thick panel does not fix the next column of nodes):

| Type | Fixed DOFs |
|---|---|
| `base_fixed` | All six DOFs on the selected face |
| `rails` | Both lateral translations on the four edges parallel to $Z$, and $Z$ at the eight corners |
| `tabs` | Three translations on the two edges of the face parallel to $Z$ |
| `fixed` | Three translations on the selected face |
| `free` | None. Six rigid-body modes appear |

Types other than `rails` and `free` need a face, and a face parallel to $Z$ for `tabs`. Each tab edge must have at least one node within the support selection tolerance. An empty edge causes an input error identifying that edge.

**Rails without a node on the edge.** If no node lies on a rail edge (or at its corner) within the tolerance, which happens when panel edges stop short of the outer box edge, the rails fix the nearest nodes: those within the tolerance of the smallest distance found, provided that distance is at most one tenth of the shorter side of the box across the launch axis. The result carries a check `modal_fem_rail_reach` (verdict `ok`) that lists each edge or corner served this way with its distance. If no node is within that reach the analysis stops with an error that names the edge and says to make the panel edges meet at the corners, raise `analysis.structure.modal.joint_tolerance` or choose another support. It never falls back to another support type.

With the global stiffness $\mathbf K$ and diagonal mass $\mathbf M$ assembled in body axes, the modes solve the generalised eigenproblem on the free DOFs. $\boldsymbol\phi$ is a mass-normalised mode, $\lambda$ its eigenvalue in s⁻² and $f$ its frequency in Hz. For axis $d$, $\mathbf r_d$ selects free translational DOFs on that axis and $M_{\mathrm{tot}}$ is total model mass in kg including mass at fixed DOFs. The fractions of one axis add up to at most 1 over all modes.

```math
\mathbf K\boldsymbol\phi=\lambda\mathbf M\boldsymbol\phi,\quad
\boldsymbol\phi^{\mathsf T}\mathbf M\boldsymbol\phi=1,\quad
f=\frac{\sqrt{\max(0,\lambda)}}{2\pi},\qquad
\eta_d=\frac{(\mathbf r_d^{\mathsf T}\mathbf M\boldsymbol\phi)^2}{M_{\mathrm{tot}}}.\tag{7}
```

The lowest $n$ modes come from shifted inverse subspace iteration with Rayleigh–Ritz projection ([solver](../../crates/lib/astro/src/math/subspace.rs)). A Sturm count checks that no eigenvalue below the largest returned one was missed, otherwise the analysis returns an error, and `cluster_split` is set if the same eigenvalue continues beyond the last returned one. Modes below 0.01 Hz are `rigid`. Of the others, those whose largest $\eta_d$ is below 0.05 are `local`, and the rest are `axial` when the $Z$ fraction is at least the larger lateral fraction, else `lateral`.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `modes`, `lowest_axial`, `lowest_lateral` | Hz, 1 | Frequencies, classes, dominant axis and effective mass fractions |
| `checks` | 1 | Cautions about the model (see below). Absent when there are none |
| Other outputs | — | `model`, `iterations`, `cluster_split`, `joints`, `attachments`, `frames`, `total_mass`, optional `detail`. See `fune analyze structure.modal_fem --json` |

### Checks and verdicts

| Check | Verdict | When |
|---|---|---|
| `modal_fem_unconnected_panels` | Warning | A panel shares no node with any other panel or frame member. The text names the panels, the tolerance used and whether it was written or the default |
| `modal_fem_rail_reach` | `ok` | Rails used the nearest nodes (see above) |
| `unloading_propellant` | Warning | The tank loads lack [RCS unloading propellant that cannot be computed](propulsion.md#propulsionpropellant--propellant), so the real frequencies may be lower |

Panels that are not joined move as loose plates, so a model made only of such panels gives rigid-body modes and no first frequency. Close the gap in the placement or raise `analysis.structure.modal.joint_tolerance`.

The standalone analysis reports modes without a launcher frequency check. Frequency compliance is evaluated by [launch fit](#structurelaunch_fit--launch-vehicle-fit).

### Worked example

Run `fune -C target-wt/structure-demo analyze structure.modal_fem --json`. The demo uses `STOWED` and `rails`, with mesh size 0.025 m. `BUS_FRAME` is hollow, 8 mm wide, 1.5 mm wall.

| Quantity | Equation | Value |
|---|---|---|
| DOFs | — | 502 nodes: $502\times6=3012$, 136 fixed, $3012-136=2876$ free |
| Elements | — | 500 shell elements, 116 beam members on 12 edges of `BUS_FRAME` |
| Model mass, iterations | — | 5.61521868 kg, 8 iterations, six modes |
| Mode 1 | (7) | 145.0150 Hz, local (largest mass fraction 0.00435744, below 0.05) |
| Mode 2 | (7) | 158.2731 Hz, first lateral, $\eta_X=0.0748493$ |
| Mode 4 | (7) | 232.9084 Hz, first axial, $\eta_Z=0.0512819$ |

### Limits

- Joints and restraints are idealised, rigid and linear, and frame members omit eccentricity and beam shear deformation.
- Frequencies depend on mesh, boundary assumptions and simplified mass distribution. Without a member section they tend to be low.
- A written `joint_tolerance` below half the panel thickness joins nothing in a box of butted plates. The warning above says so.
- The plate constants used in verification ($\lambda^2=35.99$ and $3.494$) were taken from memory and are not independently checked against the literature.

### Verification and source

`modal_fem/tests/panel_box.rs` builds a closed box of six butted plates (cube of 0.3 m, 6 mm aluminium, mid-surfaces offset by half a thickness). With the written tolerance 1 mm nothing joins and the warning names all six panels. With the default tolerance all twelve edges join and, on rails, the first frequency lies between two plate estimates: the simply supported square plate ($\lambda^2=2\pi^2$, an expected lower side because the neighbouring plates restrain edge rotation) and a Rayleigh upper bound. The upper bound uses the clamped trial shape $w=\sin^2(\pi x/a)\sin^2(\pi y/a)$ for one plate with the others at rest, which satisfies the supports and joints. Integrating by hand gives $\lambda^2=\pi^2\sqrt{128/9}\approx37.2$ for $a=L-t$, independent of $\nu$. The model gives 419 Hz between 340 Hz and 640 Hz.

`modal_fem/tests/plates.rs` compares the simply supported first mode with the closed form $f_{11}$ of the modal estimate (2% at the default mesh) and the first-mode effective mass with the continuum value $64/\pi^4$. Source: [FEM analysis](../../crates/lib/analysis/src/structure/modal_fem.rs), [mesh](../../crates/lib/analysis/src/structure/modal_fem/mesh.rs).

## structure.launch_fit — Launch vehicle fit

### What it answers

Does the launch configuration meet the mass, stowed envelope and minimum global frequency constraints?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Launch selection, masses | Launch mass (8) | Launch mass $M_{\mathrm{launch}}$ | `mass` |
| Envelope, mass limit | Envelope span (8) | Spans $S_d$ | `envelope:<axis>` |
| Frequency minima, modes | Margins (8) | Frequencies $f_d$ | `frequency:<direction>` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Launch selection | — | — | `conditions.launch.launcher`, `conditions.launch.dispenser`, `conditions.launch.configuration` | Launcher or dispenser required |
| Mass and growth | $M_i,g_i,M_{\mathrm{prop}}$ | kg, 1, kg | `mass`, `count`, maturity and `budget/policy.toml` `[growth]`, loaded propellant of `propulsion.propellant` (a written `propellant_mass` if any) | Growth 0 if unmatched, propellant 0 kg without propulsion |
| Mass capacity | $M_{\mathrm{lim}}$ | kg | `max_payload_mass` (read on the side the case's `side` selects), mass budget requirement, applicable `payload_mass_by_c3` (the departure C3 is asked of `propulsion.maneuvers` only when the launcher has a curve and a transfer departs by the launcher; if that analysis lacks an input, the input is reported instead of dropping the curve) | Compared only if a limit or curve exists |
| Envelope | $L_d,S_d$ | m | `launch_envelope`, part `size` and placements, or root box | Optional limit. Measurable size if judged |
| Frequency minimum and evidence | $f_{\mathrm{req}},f_d$ | Hz | `min_frequency_lateral`, `min_frequency_axial`, verification requirements, FEM and modal estimate | Optional per direction |

### Equations

The mass budget includes growth on dry parts and the loaded propellant without growth. The envelope is the body-axis bounding box of all parts with a size in the active configuration (else the root part's `size`; several candidates for the root is a missing input only when an allowed envelope is set, because no envelope is judged without one), compared axis by axis without rotation, as lengths. A dispenser attribute takes precedence over the launcher for an envelope or a base frequency limit. Each limit may also come from a requirement, and the strictest applies: the smallest mass, the largest frequency. A dated transfer with departure provided by the launcher can use a payload capability curve at departure characteristic energy $C_3$ (m²/s²), read piecewise linearly (0 kg above the last point, flagged as beyond capability). The loaded propellant excludes the launcher-provided burn, and the system margin does not reduce the launch limit.

$M_{\mathrm{launch}}$ is mass in kg with growth and propellant. For axis $d$, $x_{\min,d},x_{\max,d}$ are the extrema of all used box corners and $S_d$ their span in m. The margins are dimensionless.

```math
\begin{aligned}
M_{\mathrm{launch}} &= \sum_i M_i(1+g_i)+M_{\mathrm{prop}},\quad S_d=x_{\max,d}-x_{\min,d},\\
M_{\mathrm{mass}}&=M_{\mathrm{lim}}/M_{\mathrm{launch}}-1,\quad
M_{\mathrm{size},d}=L_d/S_d-1,\quad
M_{\mathrm{freq},d}=f_d/f_{\mathrm{req}}-1.
\end{aligned}\tag{8}
```

**Frequency evidence.** The FEM is asked for 12 modes and the modal estimate is run. Per direction the lowest global FEM mode is used first, then a whole-body beam estimate (the design projection supplies no beams). Panel modes are local. If neither exists, a valid FEM search bound that reaches the required minimum is used, since the Sturm count shows that no mode below the highest returned frequency was missed. Otherwise an unverified warning is issued.

```mermaid
flowchart TD
    A[Resolve launch selection and configuration] --> B[Check mass and capability]
    A --> C[Check stowed envelope]
    A --> D[Compute FEM and simple estimates]
    D --> E{Global mode in direction?}
    E -- Yes --> F[Compare FEM or beam frequency]
    E -- No --> G{Search reaches limit?}
    G -- Yes --> H[Pass by lower bound]
    G -- No --> I[Warn that frequency is unverified]
    B --> J[Report checks and sources]
    C --> J
    F --> J
    H --> J
    I --> J
```

*Launch fit judges the three constraints independently and records the evidence behind each frequency check.*

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `mass` | kg, m²/s², 1 | Bare and launch mass, selected limit, margin and capability data |
| `envelope` | m, 1 | Size, allowance, margin, bounding parts and centre offset |
| `frequencies` | Hz, 1 | Estimates or search bounds, origins and margins |
| Other outputs | — | `envelope_source`, `unavailable`, `checks`. See `fune analyze structure.launch_fit --json` |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `mass` | $M_{\mathrm{mass}}$ | Below 0, or beyond the capability curve | — |
| `envelope:<axis>` | $M_{\mathrm{size},d}$ | Below 0 | — |
| `frequency:<direction>` | $M_{\mathrm{freq},d}$ | Below 0 | Search unavailable or insufficient |
| `envelope_incomplete` | — | — | A part has a size that cannot be used (not positive and finite, or written but unreadable), so it is missing from the measured envelope. Parts without a size are reported by this check without a warning |
| `unloading_propellant` | — | — | The launch mass lacks [RCS unloading propellant that cannot be computed](propulsion.md#propulsionpropellant--propellant). `mass` and `frequency:<direction>` are then a warning instead of `ok` |

Nonnegative margins are `ok`. The coverage check gives the number of parts left out of the envelope. Their IDs and reasons appear in `skipped`. Local modes and signed envelope centre offsets are diagnostic. If no check can be formed, the analysis returns an input error.

### Worked example

Run `fune -C target-wt/structure-demo analyze structure.launch_fit --json`. In `STOWED` the mass limits are 14 kg (dispenser) and 12 kg (requirement `R_MASS`), and the smaller applies. The frequency limits are the larger of the dispenser value (45 Hz and 90 Hz) and the requirements, and both come from FEM.

| Quantity | Equation | Value |
|---|---|---|
| $\sum M_i(1+g_i)$, propellant | (8) | 6.2349 kg, 0.06721868 kg |
| $M_{\mathrm{launch}}$ | (8) | 6.30211868 kg (bare 5.61521868 kg) |
| $M_{\mathrm{mass}}$ | (8) | $12/6.302118682-1=0.904121551$ |
| $X$ span $S_X$ | (8) | `SS_MX` $x=-0.0565$ m to folded `SAP_PY` $x=0.0602$ m: 0.1167 m |
| Envelope against allowance | (8) | $(0.1167,0.2355,0.374)$ m against $(0.125,0.245,0.380)$ m |
| Mode 2 (lateral) | (8) | 158.2731 Hz against 50 Hz: $158.2731/50-1=2.1655$ |
| Mode 4 (axial) | (8) | 232.9084 Hz against 100 Hz |

### Limits

- The envelope comparison uses spans, so clearance to a specific interface, shape detail and insertion path need separate analysis.
- Frequency checks depend on the support and mode classification, and a search lower bound is not an estimate.
- Scalar payload limits and capability curves represent only the selected input conditions.

### Verification and source

`launch_fit/tests.rs` checks a hand-calculated fit (mass $4\times1.2+2\times2+1.5=10.3$ kg, margin $11/10.3-1$), growth, propellant, curve interpolation, frequency source precedence and search bounds. Source: [launch fit](../../crates/lib/analysis/src/structure/launch_fit.rs), [frequency selection](../../crates/lib/analysis/src/structure/launch_fit/frequency.rs).

## References

- A. W. Leissa, *Vibration of Plates*, 1969. [Published report](https://ntrs.nasa.gov/citations/19700009156).
- S. P. Timoshenko, D. H. Young and W. Weaver Jr., *Vibration Problems in Engineering*, 4th edition, 1974.
- K. J. Bathe, *Finite Element Procedures*, 1996.
- T. J. R. Hughes, *The Finite Element Method: Linear Static and Dynamic Finite Element Analysis*, 1987 (the Reissner–Mindlin plate and the lumped mass matrix).
- K. J. Bathe and E. N. Dvorkin, "A four-node plate bending element based on Mindlin/Reissner plate theory and a mixed interpolation", *International Journal for Numerical Methods in Engineering* 21, 1985 (MITC4).
