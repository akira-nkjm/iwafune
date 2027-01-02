# Thermal analyses

Use these analyses to size radiating surfaces and heaters, screen component temperature limits, and estimate the temperature swing through sunlight and eclipse.

| Analysis | Purpose | Main inputs | Main outputs |
|---|---|---|---|
| `thermal.steady` | Find the equilibrium temperatures in each environment condition | Network, surface optics, orbit, attitude, mode | Node temperatures, heater duty, case envelope |
| `thermal.transient` | Follow temperatures through one selected condition | Same network, orbit history, initial temperatures | Temperature history, extrema, heater switching |

## Common ground

### Frames and signs

Normals and illumination directions use the spacecraft body frame. Surface normals point outwards, the Sun vector $\hat{\mathbf s}$ points towards the Sun, and the nadir direction points towards the central body. Heat flow into a node is positive. All fourth powers use absolute temperature in kelvin.

### Orbit, attitude and cases

Both analyses build a time series of the spacecraft state (position, Sun direction, sunlit fraction, attitude) from the selected orbit. The attitude comes from the thermal condition's mode, `analysis.aocs.law.<mode>`, or the phase's `law.<mode>` override. With no thermal mode, exactly one attitude law must apply. See the [design model](../model.md#51-condition-selection-for-analysis-cases) and the [power analyses](power.md) for the shared orbit and attitude inputs.

The sunlit fraction $f_\odot$ is 1 in full sunlight and 0 in the umbra. It comes from the conical shadow of the central body, which varies continuously through the penumbra (Montenbruck and Gill); it is the smaller of that and the conical shadow of the other shadowing body, if there is one (the Earth for a Moon orbit, the Moon for an Earth orbit), taken at each sample's time. With the Sun as central body there is no eclipse ($f_\odot = 1$).

A thermal condition is one `[case.<id>]` table in `analysis/thermal.toml`. It holds the environment values (`solar_flux`, `albedo`, `planet_ir`, an optional `preset`), a `mode`, and an optional `beta`. The mode selects the attitude and the mode-average heat loads. The β angle (Sun elevation above the orbital plane) overrides the analysis case's β on orbits given by elements. The written `solar_flux`, `planet_ir` and background temperature must be finite and not negative, and `albedo` must lie between 0 and 1; anything else stops the analysis with an input error (a negative flux would cancel dissipation in the balance). Nothing else distinguishes a hot from a cold condition: hot pairs strong heating with a high-dissipation mode, cold or safe mode pairs weak heating with low dissipation and a long eclipse. `thermal.steady` solves every condition. `thermal.transient` solves the one chosen by the analysis case's `thermal_case`. The selected configuration sets the positions of the part boxes, which drive obscuration, contact area, facing-surface view factors and cavity geometry.

### Network of isothermal nodes

![Parts lumped into nodes and a plate split into cell nodes](../assets/figures/thermal-nodes.svg)

*A node is a part or a group of parts with one temperature. A plate can be split into a grid of cell nodes.*

- **Parts to nodes.** Every part has a node of its own, named after the part, unless it is listed in `[nodes]` of `analysis/thermal.toml`. A listed part belongs to that node only. A node name must not equal the ID of an unlisted part.
- **Lumping.** The node capacity is $C_i=\sum_p N_p m_p c_p$ with the count $N_p$, the unit mass $m_p$ and the specific heat $c_p$ of each part. A free node needs a positive capacity. A zero-mass part that is not listed in `[nodes]` is lumped into the node of the part it is mounted on (the mount chain is followed to the first node with a positive capacity), carrying its surfaces, mount couplings and dissipation, so the energy balance equals that of the same dissipation written on the parent; `fune check` names each such part as the note `thermal.massless_lumped`. A node of a part split by `[subdivide.<part>]` is skipped as a lumping target (a split plate takes only its own part), so a zero-mass part mounted only on such a plate stays a node of its own and is reported as the missing input `<part>.mass`. An explicit `[conductive.*]` or `[radiative.*]` endpoint that names a lumped zero-mass part is read as the node it was lumped into, unless a node of that name exists (a `[nodes]` key or a per-part node): the name wins, as it does for `[heat_node]`. When a `[nodes]` key equals the ID of a part that is lumped into another node, that name means the node and not the part, and `fune check` gives the warning `thermal.node_shadows_part`, which names the node, the part and the node the part is in (whether or not a link uses the name; a node made automatically for each part never triggers it). A link that reads as a node joined to itself, or that repeats another link between the same two nodes after this reading, is reported as the missing input of the written link instead of being passed on. A zero-mass part with no such ancestor gives the warning `thermal.zero_capacity` in `fune check`, and both analyses report it as the missing input `<part>.mass`.
- **Subdivided plates.** `[subdivide.<part>]` with `u` and `v` splits one part into a uniform grid of cell nodes named `PART[i,j]` (indices start at 0). The grid lies in the plane of the two longest box dimensions, and the thinnest dimension is the normal. The in-plane axes follow the normal cyclically: normal $x$ gives $(u,v)=(y,z)$, normal $y$ gives $(z,x)$, normal $z$ gives $(x,y)$. The cell rules are under Equations of `thermal.steady`.

![Exterior and interior nodes with conductive and radiative links, environmental inputs and heat rejection](../assets/figures/thermal-network.svg)

*The exterior node absorbs environmental heat and radiates to space. Both nodes can receive internal heat and exchange heat through the links.*

## thermal.steady — Thermal (steady state)

### What it answers

What temperature does each node reach under orbit-averaged heating, and how much heater power holds the lower set point?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Network, surface optics | Node balance (1) | Node temperature $T_i$ | `range_low:<node>:<kind>` |
| Orbit, attitude, environment | Surface heat (2), exposure (3) | Heater power and duty | `range_high:<node>:<kind>` |
| Dissipation, heaters | Margin (4) | Case envelope | `heater:<part>` |
| Limits, margin policy | | | `shadow_loss` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Nodes, mass, count, specific heat | $i,m_p,N_p,c_p$ | —, kg, 1, J/(kg·K) | `analysis.thermal.nodes.<node>`, `mass`, `count`, `specific_heat` | One node per part. Mass required, 1, 900 |
| Plate cells, conductivity | $n_u,n_v,k$ | 1, 1, W/(m·K) | `analysis.thermal.subdivide.<part>.u`, `.v`, `size`, `material`, `analysis.structure.material.<name>.thermal_conductivity` | Unsplit. All required to split |
| Surface area, normal, optics | $A,\hat{\mathbf n},\alpha,\epsilon$ | m², 1, 1, 1 | `area`, `normal`, `count`, `absorptivity`, `emissivity`, or `analysis.thermal.surface.<part>.<coating>` and `analysis.thermal.coating.<coating>.absorptivity`, `.emissivity` | Required for surfaces |
| Box obscuration | $\ell,c,F_{ab},e$ | 1 | `analysis.thermal.shadowing`, part `size` and placement | Enabled when boxes exist |
| Joint of a surface or shadow box | $\theta$ | rad | `[joint]` on the part or a mount ancestor, with the law of the configuration, else of the condition's mode, else of the part ([model.md §7.12](../model.md)) | Written pose without a joint |
| Conduction | $G_{ij},h$ | W/K, W/(m²·K) | `analysis.thermal.contact_conductance`, `.conductive.<node>.<node>`, `.contact_conductance_per_area` | Mount value required, others optional |
| Radiation exchange | $E_{ij}$ | m² | `analysis.thermal.radiative_coupling`, `.radiative.<node>.<node>`, `.enclosure.emissivity`, `.view_factors.emissivity` | None unless written |
| Environment | $S,a,I,\beta$ | W/m², 1, W/m², rad | `analysis.thermal.case.<id>.solar_flux`, `.albedo`, `.planet_ir`, `.beta`, `.preset`, orbit, mode attitude | Condition and orbit required |
| Dissipation | $\bar P_p,\bar P_{\mathrm{RF},p},f_p$ | W, W, 1 (shown as %) | `analysis.thermal.case.<id>.mode`, state `power`, `rf_output`, `heat_fraction`, `analysis.thermal.heat_node.<part>` | RF 0 W. Heat to the part's node |
| Thermostat | $T_{\mathrm{on}},T_{\mathrm{off}},P_{\max}$ | K, K, W | Heater `setpoint` (`{ min, max }`), on-state `power`, `count` | No `setpoint`: ordinary load |
| Temperature limits | $L,U$ | K | `temp_survival`, `temp_op`, `temp_perf`, requirements on `range_low:<node>:<kind>`, `range_high:<node>:<kind>` | None: no check |
| Margin policy, other | $u,b,T_{\mathrm{space}}$ | K | `analysis.thermal.margin.uncertainty`, `.warning_band`. Library: space temperature, duty warning | 0, 5, 3 K. Duty warning 0.8 |

Presets give forcing only, and written values override them. The flux applies at the Earth and the Moon, albedo and infrared at the Earth only. Without a preset the Earth has albedo 0.30 and infrared 237 W/m², the Moon albedo 0.12. Other planets need `albedo` and `planet_ir` written, and a preset also needs `solar_flux`.

| Preset | Solar flux (W/m²) | Earth albedo | Earth infrared (W/m²) |
|---|---:|---:|---:|
| `hot` | 1414 | 0.35 | 258 |
| `cold`, `safe_mode` | 1322 | 0.25 | 217 |

### Equations

The model is a lumped network of isothermal nodes. Heat enters from the environment, dissipation and heaters, moves by conduction and radiation, and leaves to space. The inputs are averaged over one orbit and the balance is solved once per condition (Newton's method).

**Node balance.** $C_i$ is the capacity (J/K), $G_{ij}$ (W/K) and $E_{ij}$ (m²) are the symmetric conductive and radiative links, $A_s e_s$ is the exposed area of surface $s$, $\sigma=5.670374419\times10^{-8}$ W/(m²·K⁴). The steady state has $H_i=0$.

```math
\begin{aligned}
C_i &= \sum_p N_p m_p c_p,\\
C_i\frac{dT_i}{dt} &= H_i = Q_{\mathrm{ext},i}+Q_{\mathrm{int},i}+Q_{\mathrm{htr},i}
+\sum_j G_{ij}(T_j-T_i)
+\sigma\sum_j E_{ij}(T_j^4-T_i^4)
-\sigma\sum_s \epsilon_s A_s e_s(T_i^4-T_{\mathrm{space}}^4),
\end{aligned}\tag{1}
```

**Surface heat.** With $Q_{\mathrm{ext},i}=\sum_s Q_s$, $[x]_+=\max(0,x)$, $\hat{\mathbf r}$ from the planet centre to the spacecraft and $F_{\mathrm{body}}$ the planet view factor of the face (Howell C-9):

```math
Q_s=A\left[\alpha S f_\odot [\hat{\mathbf n}\cdot\hat{\mathbf s}]_+\,\ell
+ e\,F_{\mathrm{body}}\bigl(\alpha S a[\hat{\mathbf r}\cdot\hat{\mathbf s}]_+ + \epsilon I\bigr)\right].
\tag{2}
```

The flux is the written or preset $S$, or $S_1(\mathrm{AU}/d)^2$, $S_1=1361$ W/m². Albedo uses the solar zenith cosine at the sub-satellite point as a proxy for the lit planet. The Moon's $I$ is the larger of the dayside re-emission $(1-a)S[\hat{\mathbf r}\cdot\hat{\mathbf s}]_+$ and a nightside floor of $0.95\sigma(100\ \mathrm{K})^4\approx5.39$ W/m². For the demo orbit (550 km) a nadir-facing face has $F_{\mathrm{body}}=(6378.137/6928.137)^2=0.8475$.

**What is counted.** Only the Sun and the central body are sources. The shadow of another body (the Earth for a Moon orbit, the Moon for an Earth orbit) changes the sunlit fraction, but that body's own infrared and reflected sunlight are not added. For an orbit about the Moon this leaves out the Earth. The far-sphere view factor at the mean Earth–Moon distance ($d=384\,400$ km) is $(R_E/d)^2=2.75\times10^{-4}$, so a face looking at the Earth would receive $237\,(R_E/d)^2=0.065$ W/m² of infrared and, with the Earth fully lit, $1361\cdot0.30\,(R_E/d)^2=0.112$ W/m² of albedo, 0.178 W/m² in all. That is $1.3\times10^{-4}$ of the direct flux (1361 W/m²) and $1.4\times10^{-4}$ of the Moon's own terms for a nadir face at 100 km on the hot dayside (about 1264 W/m²). Only on the lunar night side, where the Moon's own infrared is $0.95\sigma(100\ \mathrm{K})^4\cdot0.894=4.8$ W/m², does it reach 3.7 %. It moves the equilibrium of a face that has nothing else by $q/(4\sigma T^3)\approx0.1$ K at 200 K (0.23 K at 150 K), 20 to 50 times below the default warning band of 5 K, so it is not worth a second flux routine and is documented as a limit. The Earth is the only parent in the body tables that emits: the other bodies have the Sun as parent, which is counted directly. The Earth–Moon distance varies by about ±5.5 %, which changes these numbers by about ±11 %.

![Sunlight, a planet with its shadow and a spacecraft on its orbit, with the direct sunlight, albedo and infrared paths](../assets/figures/thermal-orbit-input.svg)

*Direct sunlight uses the Sun direction and the face normal. Albedo and infrared use the planet view factor (the angle between the normal and the nadir) and, for albedo, the Sun angle at the sub-satellite point.*

A `[joint]` on a surface part or a mount ancestor rotates the effective configuration’s normal for direct solar, albedo and planetary infrared. The fixed angle, tracking law, travel limits and drive rate limit (`max_rate`) are shared with power. The rate limit is applied from one output sample to the next, and in the transient analysis from the last output sample to each time the right-hand side is evaluated. Rotations along a mount chain are composed from parent to child. When the Sun lies along the axis, the joint holds its angle from the preceding output sample. If the tracking angle is undefined and there is no preceding sample, as in a fixed exposure without a Sun direction, it uses the initial angle within the travel limits. When enabled, direct-solar shadowing rotates the receiver faces and casting boxes with the same joint poses, using the same box rotation and the same shadow-angle rounding as the power shadows (see [Power](power.md)): the normals use the exact angle, while the shadow geometry of a tracking joint uses the nearest 5° grid angle (a fixed angle is used as is), prepared once per angle and reused. The covered and facing fractions ($c$ and $F_{ab}$ in equation (3)) follow the same rounded pose: the boxes are moved to it and the covers and facing boxes are found again on the moved boxes, so $e$ in equations (1) and (2) is the value of the pose at each time. The albedo and infrared input and the emission to space therefore change when a joint uncovers or covers a face. In the transient analysis the emission coefficient $\sum_s\epsilon_s A_s e_s$ of the pose is used at each right-hand-side evaluation. In the steady analysis, and in the orbit-average initial state of the transient analysis, the coefficient is averaged over the same samples as the absorbed heat (with one node temperature the mean emission is the mean coefficient times $T^4$, as for the heat).

**Joint law per case.** A case of `thermal.steady` can carry `joint_laws`, a map from a joint ID to the law that the joint has in this case. It replaces the laws of the listed joints, and the other joints keep the law of the network. With no map or an empty one, the input and the results are those of the network's own laws. An ID that is not a joint of the network and a law that its joint cannot hold (such as a fixed angle outside the travel limits) are input errors. In a run of a design, the map holds the laws that a mode sets, except for a joint whose law the configuration sets ([model.md §7.12](../model.md)).

**Exposure.** Part boxes reduce the heat on a face: other boxes above the face plane cast shadows along the Sun direction, boxes in contact cover it, and parallel boxes over a gap block part of its view (view factor $F_{ab}$, summed and capped at 1). For a credited part, its own footprint is removed from its shadow before the shadows are united. Another part can shade that footprint, including when its own footprint is also credited. Without a box, $\ell=e=1$.

![A shadow, a contact cover and a facing box on an outer face](../assets/figures/thermal-exposure.svg)

*A box off the face shadows it along the Sun direction. A box in contact covers part of it. A parallel box with a gap blocks part of its view.*

```math
\ell = 1-\frac{\left|\bigcup(\text{shadows}\cup\text{covers})\right|}{A},\qquad
c=\frac{\left|\bigcup\text{covers}\right|}{A},\qquad
e=(1-c)\Bigl(1-\min\bigl(1,\textstyle\sum_b F_{ab}\bigr)\Bigr).\tag{3}
```

$|\cdot|$ is area in m². Rectangle and planet view factors and the cavity and enclosure exchange areas are in [view factors](../../crates/lib/astro/src/view_factor/rect.rs), [planet models](../../crates/lib/analysis/src/thermal/planet.rs) and [enclosure](../../crates/lib/analysis/src/thermal/enclosure.rs).

**Links and heaters.** A mount conducts its `contact_conductance` (several add, or $hA_{\mathrm{contact}}$ with the per-area option), and an explicit pair replaces it (0 disconnects). Split plate cells conduct with $G=k\,t\,L_{\mathrm{edge}}/d_{ij}$ and share the capacity equally. The exchange area $E_{ij}$ comes from the first source that applies: an explicit `radiative` pair, the enclosure, the cavity view factors, then `radiative_coupling`. Each cavity blocker is shrunk by up to 0.1 mm per side to let grazing rays pass. The shrink is capped at half the half-width along each axis, so thin panels still block sight lines through their interiors. A part dissipates $f_p\bar P_p$ if `heat_fraction` is written, otherwise $\bar P_p-\bar P_{\mathrm{RF},p}$.

![A node temperature between the lower and upper set points while a heater switches](../assets/figures/thermal-heater.svg)

*A thermostat heater switches on below $T_{\mathrm{on}}$ and off above $T_{\mathrm{off}}$ and keeps its state in between.*

A part with a `setpoint` is a thermostat heater, and at most one per node. Its capacity is $P_{\max}=N_{\mathrm{on}}$ times the on-state power, where $N_{\mathrm{on}}$ is the number of units powered in the mode: `count` when the case has no mode or the mode does not assign the heater or does not set `active`, and otherwise the `active` units plus the spares that are powered at the same time. A cold spare is off and is not counted; a warm spare is counted unless its spare state is `off`. A heater whose mode leaves no powered unit is disabled and supplies nothing; its reported capacity is then the full `count`. In steady state it supplies the power $P$ ($0\le P\le P_{\max}$) that holds the node at $T_{\mathrm{on}}$: `off` if the node is at or above $T_{\mathrm{on}}$ without it, `saturated` if full power is not enough, `regulating` otherwise. The duty is $P/P_{\max}$.

**Margins.** For the node extrema $T_{\min},T_{\max}$, limits $L,U$, uncertainty $u$ and warning band $b$ (K), with $T_{\min}=T_{\max}$ in one steady case:

```math
M_{\mathrm{low}}=T_{\min}-L-u,\qquad M_{\mathrm{high}}=U-T_{\max}-u.\tag{4}
```

### Outputs

| Field | Unit | Meaning |
|---|---|---|
| `cases[].nodes` | K, W | Temperature, absorbed external power, internal power, ranges, verdict |
| `cases[].heaters` | W, K, 1 | Capacity, power, duty, set point, state |
| `envelope`, `checks` | K | Node extrema across cases, verdicts |
| Other outputs | | `environment`, `couplings`, `shadowing`, `detail` (see `--json`) |

### Checks and verdicts

A node's range of each kind (storage, operating, performance) is the intersection over the parts it applies to in the case's mode. A requirement can tighten a range but not widen it. A split plate is judged by its hottest and coldest cells. A margin of at least $b$ is `ok`.

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `range_low:<node>:<kind>` | $M_{\mathrm{low}}$ (4), worst case | $<0$ | $<b$ |
| `range_high:<node>:<kind>` | $M_{\mathrm{high}}$ (4), worst case | $<0$ | $<b$ |
| `heater:<part>` | Duty $P/P_{\max}$, worst case | Saturated | Duty $>0.8$ |
| `shadow_loss` | Heat intercepted by parts without a surface | — | $>2\,\%$ |

### Worked example

Run `fune -C <copy of fixtures/demo-6u> analyze thermal.steady --json`. The demo writes 0.5 W/K per mount and 0.002 m² per mounted pair. In `cold` (mode `SAFE`, 1322 W/m², albedo 0.25, infrared 216 W/m², β 0°, Sun pointing, 550 km) the Newton solver finds the steady equilibrium. `BAT` (3 W) is regulated at 293.15 K with neighbours `BUS` 271.54015 K and `PANEL_MZ` 268.83391 K. `PANEL_PZ` at $T=272.15806$ K has one surface (0.0226 m², $\epsilon=0.85$, $e=1$).

| Quantity | Equation | Value |
|---|---|---|
| `BAT` conduction to `BUS`, `PANEL_MZ`: $0.05\,(271.54015-293.15)$, $0.03\,(268.83391-293.15)$ | (1) | −1.08049, −0.72948 W |
| `BAT` radiation to `BUS`: $\sigma\cdot0.002\,(271.54015^4-293.15^4)$ | (1) | −0.22097 W |
| `BAT` sum, so the heater supplies | (1) | 2.03094 W (program 2.030943431 W, duty 0.676981144) |
| `PANEL_PZ` conduction to `CAM`, `BUS` | (1) | +4.959684, −0.308958 W |
| `PANEL_PZ` radiation to `BUS`, `CAM`; enclosure radiation | (1) | +0.003489, +0.129641 W |
| `PANEL_PZ` radiation to space: $0.85\,\sigma\cdot0.0226\,(T^4-3^4)$ | (1) | −5.976183 W |
| `PANEL_PZ` absorbed external heat, and sum of all terms | (2) | +1.192327 W, 0.000000 W |
| `CAM` in `hot`: $288.064633-278.15-5$ ($u=5$ K) | (4) | 4.914633 K, `warning` (below 5 K) |

### Limits

- Internal view factors follow the joint. When a pose moves a box inside a cavity, moves the cavity, or brings a box into it, the exchange areas of the pairs are calculated again from the moved boxes, at the same rounded angles as the shadows, and the priority of the couplings does not change. The transient uses the exchange areas of the pose at each time; the steady case uses their mean over the orbit, like the emission to space. The couplings listed in the result are those of the written pose.
- Enclosure radiation (the box model of the shell) and conductive links use the written pose: a hinge or a slip ring keeps its written conductance at every angle, and a contact area taken from the boxes is the one of the written pose. The GUI thermal image turns the parts to the joint angles: for the transient, those of the chosen sample (`joint:<part>` in `series`); for a steady case or the worst case, which have no single time, a `fixed` joint at its written angle and a tracking joint at the written pose. A joint that moves no external surface, shadow box or view-factor box is not in the thermal input, so the transient image keeps it at the written pose. The `joint_pose` check records this scope. The covered, facing and exposed fractions in the shadowing report are means over the sunlit samples, and the lists of covering and facing parts include a part that covers or faces at the written pose or at any sampled pose.
- The grid rounding of tracking shadows changes a lit fraction by at most the bound stated under Quantisation error in [Power](power.md); near grazing incidence the fraction can change by up to 1.
- Orbit averaging removes the temperature swing (see `thermal.transient`).
- Input values are checked before the network is built: the consumed power of a heat source must be finite and not negative (also when `heat_fraction` is written), and the mount conductance, the per-area contact conductance and the radiative exchange area must be finite and not negative, so a negative value cannot cancel a positive mount on the same node pair. A `power`, `rf_output` or `heat_fraction` that is written but cannot be read is a missing input naming the part, not an absent value (an unreadable `rf_output` does not matter when `heat_fraction` is given). The same holds for `setpoint`, the temperature ranges (`temp_survival`, `temp_op`, `temp_perf`) and the `area`, `absorptivity` and `emissivity` of an outer surface.
- The box approximation omits inclined blockers, and stacked facing boxes overcount. The facing-part list includes every box in the sum, even when the sum is capped at 1. The cavity model omits reflections off third faces, and the enclosure ignores blockers inside.
- Albedo uses one sub-satellite Sun angle for the whole visible disc, and presets are design conditions to check against the mission.
- Only the central body's albedo and infrared are counted. For an orbit about the Moon the Earth's infrared and reflected sunlight (about 0.18 W/m² at most, see "What is counted") are left out.
- A split plate has no through-thickness gradient.

### Verification and source

`thermal_validation_equilibrium.rs` compares plates and a cube with closed-form equilibria, and `thermal_validation_orbit.rs` checks a nadir plate by hand. Sources: [steady analysis](../../crates/lib/analysis/src/thermal/steady.rs) and [orbit heating](../../crates/lib/analysis/src/thermal/orbit_heat.rs).

`thermal_validation_joints.rs` checks the orbit mean, fixed angle, planetary heat, moving shadows, and covered and facing faces in the joint pose against hand calculations, and verifies transient energy conservation across eclipse contacts. The unit tests of `orbit_heat` check the covered fraction, the emission coefficient, its orbit mean and the transient cooling rate in the joint pose by hand (a wing that covers half of a face at 0° and uncovers it at 90°).

## thermal.transient — Thermal (transient)

### What it answers

How do node temperatures and heater states evolve over the requested orbit span, and how close do the sampled extrema come to the temperature limits?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Network, orbit history | Node balance (1) integrated | Temperature history | `range_low:<node>:<kind>` |
| Initial temperatures, span | Thermostat switching | Extrema $T_{\min},T_{\max}$ | `range_high:<node>:<kind>` |
| Heater set points | Duty and mean power (5) | Duty $D$, mean power $\overline P$ | `heater:<part>` |
| | | Switch count | `shadow_loss`, `plate_step:<part>` |

### Inputs

The network, geometry, optics, environment, dissipation, limits and margins are those of [thermal.steady](#thermalsteady--thermal-steady-state).

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Environment selection | — | — | `cases.<id>.thermal_case`, `analysis.common.default_case`, `analysis.thermal.case.<id>` | The sole condition, else required |
| Span | $t_{\mathrm{end}}$ | s | Orbit; the case's `orbits`, else `analysis.thermal.orbits` | 3 orbits (1 for a Sun-centred periodic orbit). A one-off trajectory uses its span |
| Output interval | $\Delta t_{\mathrm{out}}$ | s | `analysis.thermal.time_step` | Larger of 30 s and one cycle / 200 |
| Initial temperature | $T_i(0)$ | K | `analysis.thermal.initial_temperature` | Orbit-average steady solution |
| Integrator controls | — | 1, K, s | Library inputs `rel_tol`, `abs_tol`, `max_step` | $10^{-8}$, $10^{-6}$ K, no limit (with a very small `max_step`, a long smooth interval is split into equal parts so that the fewest steps `max_step` allows in each part (its length / `max_step`, rounded up) is at most half of the per-call step cap; error control can still shrink or reject steps, so the steps actually taken can exceed that half. The cap applies to each call of the integrator: a heater switching restarts the integrator inside the same smooth interval, so the steps over a whole interval can exceed the cap. A request whose split would add more than 1000 boundaries between two output samples, counted over all the intervals between them, is rejected before any of those boundaries is added) |

### Equations

The design passes one heat phase from the selected condition's mode (the library also accepts repeating phases with their own modes and durations, default 86 400 s). Internal heat is constant in each phase. The external heat of equation (2) is evaluated inside the integrator at each trial time from the orbit, Sun, attitude law and eclipse, including the joint pose between output samples. The integrator advances equation (1) with the Dormand–Prince 8(5,3) method (DOP853, Hairer and Wanner) under adaptive error control. The reporting grid includes additional times around the central body and parent shadow contacts. The integration splits at phase changes and at the contacts located by the same geometric search as the season analysis.

**Thermostats.** Heaters are bang-bang with hysteresis, and the mode is read per phase. An enabled thermostat switches on when its node falls to $T_{\mathrm{on}}$ and off when it rises to $T_{\mathrm{off}}$, and keeps its state in between. A heater whose node starts below $T_{\mathrm{on}}$ starts on, and inside the dead band it starts off. After each accepted step the event margin ($T_{\mathrm{off}}-T_i$ for an on heater, $T_i-T_{\mathrm{on}}$ for an off one) is tested, the crossing is located by bisection on the dense output, and the integration restarts from the switched state. The powered units are read at the middle of each integration segment, the first one included, so a phase boundary closer than 1 µs to the previous one cannot leave the heater in the state of a phase that has no duration. The reported capacity is the largest heat any phase allows.

**Duty and mean power.** For a heater with on-time $t_{\mathrm{on}}$, simulated duration $t_{\mathrm{run}}$ (s) and heat $P_k$ (W) in each on-interval $k$ of length $\Delta t_k$ (the unit power times the units powered in the phase, so it changes with the phase):

```math
D=t_{\mathrm{on}}/t_{\mathrm{run}},\qquad \overline P=\frac{1}{t_{\mathrm{run}}}\sum_k P_k\,\Delta t_k.\tag{10}
```

The run starts from the orbit-average steady state, which removes most of the start-up transient, and finishes at the requested span. There is no periodic-steady-state test, so compare corresponding samples of successive orbits to see whether the transient has decayed. Extrema come from the output samples, and means are trapezoidal time means.

### Outputs

| Field | Unit | Meaning |
|---|---|---|
| `series` | s, K, W, rad | Sample times, node temperatures, total absorbed external heat (`absorbed`), heater power (`heater:<part>`) and the joint angles used for the external heat (`joint:<part>`) |
| `nodes` | K, s | Sampled minimum, maximum, time mean, times of the extrema, range checks |
| `heaters` | 1, W, s | Full-run and last-cycle duty, mean power, switch count, longest on-period, saturation flag |
| `integration` | 1, K, s | Segment, accepted, rejected and event counts, right-hand-side evaluations, tolerances |
| `orbit_plane`, `shadowing`, `couplings`, optional `detail` | m, 1, W/K, m², K | Orbit display geometry, obscuration, link values, per-cell extrema and final field |

### Checks and verdicts

Range checks use (4) with the extrema of the sampled series, and the range selection covers the modes of all projected phases. The selection is the union over all phases, so a limit that applies only in one mode is also checked against the temperatures of the other modes, which errs on the conservative side.

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `range_low:<node>:<kind>` | $M_{\mathrm{low}}$ (4) | $<0$ | $<b$ |
| `range_high:<node>:<kind>` | $M_{\mathrm{high}}$ (4) | $<0$ | $<b$ |
| `heater:<part>` | Last-cycle duty | Saturated: enabled at the end, no off interval in the last cycle, on for some time, node's maximum stays below $T_{\mathrm{on}}$ | Last-cycle duty $>0.8$ |
| `shadow_loss` | As in the steady analysis, time-weighted using the actual sample intervals | — | $>2\,\%$ |
| `plate_step:<part>` | Smallest cell time constant $C_i/\sum_jG_{ij}$ (conduction only) of a split plate | — | $<0.1\,\Delta t_{\mathrm{out}}$ (many small explicit steps) |

The design warnings for the modes apply as well.

### Worked example

Run `fune -C <copy of fixtures/demo-6u> analyze thermal.transient --json`. The demo selects `hot_imaging` (condition `hot`, mode `MISSION`), starts all nodes at 293.15 K and propagates the 5738.99 s orbit through 28694.964075 s. The 30 s reporting grid includes additional samples around the eclipse contacts.

| Quantity | Equation | Value |
|---|---|---|
| `HTR_BAT` (capacity 3 W) switch count | | 16 |
| `HTR_BAT` full-run duty, last-orbit duty | (5) | 0.3127821023, 0.2584188718 |
| `HTR_BAT` mean power: $3\times0.3127821023$ | (5) | 0.938346307 W |
| `CAM` sampled maximum | | 297.834069 K at 2640 s |
| `CAM` upper-side margin: $303.15-297.834069-5$ (performance ceiling 303.15 K, $u=5$ K) | (4) | 0.315931 K, a `warning` (raw `margin_high` 5.315931 K) |

The demo's solar paddle has a sun-tracking joint, so in `MISSION` (nadir pointing) the cells and substrate follow the Sun and absorb more of it; part of that heat reaches the body through the hinge, so `CAM` peaks 0.25 K higher and the battery heater works less (last-orbit duty 0.3307 without the joint, 16 instead of 17 switchings).

### Limits

- Output samples can miss a thermal peak between reporting times. A heater crossing followed by a return inside one integration step can also be missed.
- There is no implicit integrator, so strong links to small capacities and finely subdivided plates force very small steps.
- A saturated thermostat cannot hold its band.
- A heat interval list with a single entry has no switching points inside the run (its heat does not change at the cycle boundary), so a very short interval does not make the integrator stop at every boundary. With several very short intervals the integrator still has to stop at each boundary.
- The initial temperatures of a per-node list must name nodes of the network; a plate's parent part ID is rejected with an error (give its cell nodes). The design projection only builds the uniform and orbit-average initial states.
- The heater table is the same for every case in the design projection; a table that differs by case can be given only to the library.
- The thermostat's thermal duty is not fed back to the electrical budget.

### Verification and source

`thermal_validation_integration.rs` compares nonlinear radiative cooling with the exact solution and checks eclipse entry and exit against the analytic geometry, and `transient/heater_tests.rs` compares the switching times and duty of a hysteretic heater with the exact first-order solution. Main sources: [transient analysis](../../crates/lib/analysis/src/thermal/transient.rs), [simulation](../../crates/lib/analysis/src/thermal/transient/simulate.rs) and [DOP853](../../crates/lib/astro/src/ode/dop853.rs).

## References

- J. R. Howell, *A Catalog of Radiation Heat Transfer Configuration Factors*, 3rd edition (online, C-9, C-11 and C-14). [thermalradiation.net](https://www.thermalradiation.net/calc/index.html).
- B. Gebhart, *A New Method for Calculating Radiant Exchanges*, 1959.
- A. K. Oppenheim, *Radiation Analysis by the Network Method*, 1956 (the grey-surface radiation network behind the two-surface exchange of the cavity model).
- O. Montenbruck and E. Gill, *Satellite Orbits: Models, Methods and Applications*, 2000 (conical shadow model).
- E. Hairer, S. P. Nørsett and G. Wanner, *Solving Ordinary Differential Equations I: Nonstiff Problems*, 2nd edition, 1993.
