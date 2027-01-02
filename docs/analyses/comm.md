# Communications analyses

These analyses answer three questions about the radio link and the data it carries. Does a link close with enough margin at the worst distance? When can a ground station see the spacecraft? Can the downlink carry the data that the spacecraft generates and stores? Command and data handling (CDH) provides the data generation and storage model, so `cdh.data_budget` is documented on this page as well.

| ID | Purpose | Main inputs | Main outputs |
|---|---|---|---|
| `comm.link_budget` | Size a radio link | Frequency, gains, losses, orbit, data rate | Link margin, power flux density, supportable rate |
| `comm.visibility` | Find ground contacts | Orbit, station coordinates and mask | Passes, contact time, gaps |
| `comm.data_throughput` | Compare transfer and generation | Passes, link settings, daily production | Capacity, sent data, backlog |
| `cdh.data_budget` | Size data storage | Part rates, mode shares, retention | Daily data, required capacity |

## Common ground

**Orbit.** All three comm analyses read the orbit in `conditions/orbit.toml`, or the orbit of the phase that applies to the case. Spacecraft states are propagated in an inertial frame. For a ground station they are translated to Earth-centred coordinates (for a spacecraft around the Moon or a planet, the position of that body is added) and rotated into the Earth-fixed frame.

**Case.** An explicit case can select a phase orbit. `comm.visibility` and `comm.data_throughput` also read the case `epoch` (the start of the search window) and the case `beta`. For an orbit given by elements, `beta` replaces the right ascension of the ascending node. `comm.link_budget` uses the phase orbit but ignores the case epoch and `beta`. The link budget and the lunar throughput closure measure range from the epoch of the orbit over the mission span. The case epoch and `beta` still apply to the throughput pass search.

**Stations.** Ground stations are chosen by `analysis.comm.stations`. An empty or absent list selects every station in `conditions/ground/`. A station is described by geodetic latitude, longitude, altitude (default 0 m above the reference ellipsoid) and a minimum elevation, the mask (default 0 rad).

**Margins.** A margin in dB is a difference. A ratio margin is `capability / demand − 1`. The definitions of verdicts and margins are in the [analysis entry page](index.md#read-a-result).

## comm.link_budget — Link budget

### What it answers

For each link and ground station, how much $E_b/N_0$ margin is left at the farthest distance? For a downlink, does the power flux density at the surface stay within its limit at the nearest distance?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Transmit power, gains, losses | Slant range (1) | Margin $M$ | `margin` |
| Frequency, bit rate | Link equation (2)–(7) | Maximum rate $R_\mathrm{max}$ | `pfd` |
| Orbit, elevation mask | Power flux density (8) | Power flux density $F$ | `solar_conjunction` |

### Inputs

`link` is `analysis.comm.link.<name>` and `band` is `conditions.ground.<ID>.link.<band>`. A loss is a dimensionless quantity (a plain number is a linear ratio, `dB` is a decibel value); a loss written in another unit, such as a length, is a missing input. Each pair of a link and a station that has that band is one row of the result.

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Frequency, bit rate | $f,R$ | Hz, bit/s | Frequency from transceiver `frequency_*`. Rate from `link.data_rate` | Rate defaults to transceiver `data_rate_down` or `data_rate_up` by direction |
| Transmit power | $P_\mathrm{tx}$ | W | Downlink: transceiver `tx_power`. Uplink: `band.tx_power` | required |
| Antenna gain | $G_\mathrm{tx},G_\mathrm{rx}$ | dBi | Spacecraft: `antenna_gain`. Ground: `band.antenna_gain` | required |
| Feed loss | $L_\mathrm{tx},L_\mathrm{rx}$ | dB | `link.line_loss`, `band.line_loss` | 0 |
| Noise temperature | $T$ | K | Downlink: `band.noise_temperature`. Uplink: transceiver | required (not if G/T is given) |
| Receiver G/T | $\Gamma$ | dB/K | Downlink only: `band.g_over_t` | optional |
| Other losses | $L_\mathrm{extra}$ | dB | Sum of `link.atmospheric_loss`, `polarization_loss`, `pointing_loss`, `implementation_loss` | 0 each (an unwritten `pointing_loss` of an antenna on a `station_tracking` joint is (8a)) |
| Required $E_b/N_0$ | $Q_\mathrm{req}$ | dB | `link.ebn0_required` | required |
| Required margin | $M_\mathrm{req}$ | dB | Requirement on `margin` | 3 |
| Orbit radius, body radius | $a,R_\mathrm{b}$ | m | Orbit and central body | orbit required |
| Elevation mask | $e$ | rad | Station `min_elevation` | 0 |
| Occupied and reference bandwidth | $B_\mathrm{occ},B_\mathrm{ref}$ | Hz | `link.occupied_bandwidth`, `link.pfd_reference_bandwidth` | optional, 4000 |
| Flux limit | $F_\mathrm{lim}$ | dBW/m² | Requirement on `pfd` | none (no check) |

### Equations

This is the standard link equation (Friis, 1946). The losses are fixed values that the design supplies, and the analysis does not compute them, except the pointing loss of an antenna that a joint turns toward the station (8a).

**Distance.** For an Earth orbit, the slant range at elevation $e$ is used. The farthest distance is at the mask elevation, and the nearest is at zenith ($d=h$). For an orbit around the Moon, the station-to-spacecraft distance is sampled over the span, only at the samples where the spacecraft is visible from the station (elevation at or above the mask, and the line of sight not blocked by the Moon, as in `comm.visibility`), and its maximum and minimum are used. The span is the mission duration, one year if there is none, and the step is that of the Earth-centre distance below. A station that never sees the spacecraft in the span has no contact, so its link uses the Earth-centre distance instead (the result's `distance_model` says which). For an orbit around a planet or the Sun, and for an orbit with no altitude (state vector, libration), the Earth-centre-to-spacecraft distance is sampled over the span, and its maximum and minimum are used.

```math
d(e)=\sqrt{(R_\mathrm{b}+h)^2-R_\mathrm{b}^2\cos^2 e}-R_\mathrm{b}\sin e,\qquad h=a-R_\mathrm{b}
\tag{1}
```

![Station horizon, elevation and slant range](../assets/figures/comm-slant-range.svg)

**Margin.** It is evaluated at the farthest distance $d$. $c$ is the speed of light and $k$ the Boltzmann constant.

```math
\begin{align}
I &= 10\log_{10}P_\mathrm{tx}+G_\mathrm{tx}-L_\mathrm{tx} &&\tag{2}\\
L_\mathrm{fs} &= 20\log_{10}\!\left(4\pi d f/c\right) &&\tag{3}\\
L_\mathrm{extra} &= L_\mathrm{atm}+L_\mathrm{pol}+L_\mathrm{point}+L_\mathrm{impl} &&\tag{4}\\
\Gamma &= G_\mathrm{rx}-L_\mathrm{rx}-10\log_{10}T \quad \text{(unless G/T is given)} &&\tag{5}\\
N &= I-L_\mathrm{fs}-L_\mathrm{extra}+\Gamma-10\log_{10}k &&\tag{6}\\
Q &= N-10\log_{10}R,\qquad M=Q-Q_\mathrm{req} &&\tag{7}
\end{align}
```

**Maximum rate and power flux density.** $F$ is evaluated at the nearest distance from the EIRP without losses (the worst case).

```math
R_\mathrm{max}=10^{(N-Q_\mathrm{req}-M_\mathrm{req})/10},\qquad
F=I-10\log_{10}(4\pi d^2)-10\log_{10}\max\!\left(1,\frac{B_\mathrm{occ}}{B_\mathrm{ref}}\right)
\tag{8}
```

**Pointing loss of an antenna on a joint.** When the link writes no `pointing_loss` and the antenna is on a joint with the law `station_tracking` ([model.md](../model.md) §7.12), the loss comes from the largest angle $\psi$ between the boresight and the direction to the station, over the samples of one day (the span and step of `comm.visibility`, with the attitude law of the case's mode) in which the joint follows that station. $\psi$ is what one axis cannot reach and what the travel limits leave. With a `max_rate`, the turn to the station at the start of a contact is not counted, and a contact that ends before the drive reaches the station is only reported.

```math
L_\mathrm{point}=12\left(\frac{\psi}{\theta_\mathrm{3dB}}\right)^2
\tag{8a}
```

$\theta_\mathrm{3dB}$ is the full half-power `beamwidth` of the antenna: the loss is 3 dB at half of it. A written `pointing_loss` is used as it is.

![Link terms in the demo waterfall](../assets/figures/comm-link-waterfall.svg)

*The terms of the demo S-band downlink (dB). They add up to the margin M of 5.95 dB.*

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `slant_range`, `range_min` | m | Farthest and nearest distance |
| `distance_model` | — | `earth_orbit` (slant range), `station_to_body` (lunar orbit, distance from the station while visible) or `earth_to_body` (Earth centre) |
| `eirp_dbw`, `fspl_db`, `extra_loss_db`, `g_over_t_dbk` | dBW, dB, dB, dB/K | $I$, $L_\mathrm{fs}$, $L_\mathrm{extra}$, $\Gamma$ |
| `c_over_n0_dbhz`, `eb_n0_db`, `margin_db` | dBHz, dB, dB | $N$, $Q$, $M$ |
| `max_data_rate`, `light_time` | bit/s, s | $R_\mathrm{max}$ and the one-way light time $d/c$ |
| `pfd_dbw_m2`, `pfd_margin_db` | dBW/m², dB | $F$ and the margin to the limit (downlink) |
| `solar_conjunction` | rad, s | Minimum Sun–Earth–probe angle and the time below 3° (not for Earth orbits) |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `margin:<link>@<station>` | $M$ | $M<0$ | $M<M_\mathrm{req}$ |
| `pfd:<link>@<station>` | $F_\mathrm{lim}-F$ | negative | below 1 dB |
| `solar_conjunction` | minimum angle / 3° − 1 | — | below 3° |
| `pointing:<link>@<station>` (an antenna on a `station_tracking` joint, no written `pointing_loss`) | — | — | $\psi>\theta_\mathrm{3dB}/2$, a contact that the drive does not reach, or no loss counted because the `boresight`, the `beamwidth` or the attitude law is missing or the station is never followed |

### Worked example

The demo `s_down` (S-band downlink, `TOKYO_GS`): 2 W, 6.5 dBi, 2245 MHz, 2 Mbit/s, feed loss 0.5 dB, other losses 3.4 dB, required 9.6 dB, G/T 9 dB/K, mask 10°, altitude 550 km.

| Quantity | Equation | Value |
|---|---|---|
| $d$ | (1) | 1815.65 km |
| $I$ | (2) | 9.01 dBW |
| $L_\mathrm{fs}$ | (3) | 164.65 dB |
| $N$ | (6) | 78.56 dBHz |
| $Q$, $M$ | (7) | 15.55 dB, 5.95 dB (above the 3 dB requirement, so it passes) |
| $R_\mathrm{max}$ | (8) | 3.94 Mbit/s |
| $F$ (550 km) | (8) | −143.78 dBW/m² (limit −135, margin 8.78 dB) |

### Limits

- The slant range uses the mean altitude and one mask angle. It ignores eccentricity and the oblateness of the Earth.
- Around the Moon the distance is from the station while the spacecraft is visible. It differs from the distance to the centre of the Earth by at most the Earth's radius, 6378 km out of 356 000 to 407 000 km, so by at most 20 log10(1 + 6378/356 000) = 0.15 dB in the free-space loss. Around a planet or the Sun, and for an orbit with no altitude, the distance is still to the centre of the Earth (the difference is 0.01 % or less beyond Mars). The extremes are sampled extremes: the step can miss the true maximum by a small fraction of the orbit radius (about 70 km, 0.02 % of the distance, for a 100 km lunar orbit with the one-year step).
- The distance is taken over the whole span at the sample times where the spacecraft is visible, not over the passes of one day, so the worst case is the farthest visible moment of the span.
- Frequency is set on the transceiver.
- The pointing loss (8a) is the parabola of the main beam near its axis. Outside the half-power beam it is only an estimate. The largest loss of the day is added at the farthest distance, although the two need not happen at the same time. The pointing error of the attitude control is not in it.
- Variable atmospheric and rain loss, the tracking of the ground antenna, interference and the rise of noise near the Sun are outside the model.

### Verification and source

`comm/pointing/tests.rs` checks the pointing error by hand (a station in the plane of the joint, one 2° out of it, and the end of the travel range), and `link_pointing.rs` checks that a written loss wins and that both analyses use the same derived loss. `comm_link_rate.rs` checks the margin difference from the rate ratio for links sharing a transceiver. `hand_calculated_downlink` in `link_budget/tests.rs` compares a downlink with a hand calculation. `link_budget/station_range_tests.rs` checks that the distance of a lunar link equals the station-to-spacecraft distance at the epoch of its maximum (within the Earth's radius of the Earth-centre distance), that the free-space loss differs from the Earth-centre value by less than 0.17 dB, and that a station that never sees the Moon falls back. The implementation is in the [link equations](../../crates/lib/analysis/src/comm/link.rs) and the [link budget](../../crates/lib/analysis/src/comm/link_budget.rs).

## comm.visibility — Ground station visibility

### What it answers

When is the spacecraft above the mask of each station, how long are the contacts, and how long are the outages?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Orbit, window | Interpolated state (2) | Passes (AOS, LOS) | — |
| Station position, mask | Elevation, occultation (1) | Maximum elevation | |
| | | Contact time, gaps | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Orbit, start epoch, beta | — | epoch, rad | `conditions/orbit.toml` or phase orbit; case `epoch` and `beta` | orbit required; start at the orbit epoch or the case epoch |
| Latitude, longitude | $\phi,\lambda$ | rad | `conditions.ground.<ID>.latitude`, `conditions.ground.<ID>.longitude` | required |
| Station altitude, mask | $h_\mathrm{st},e_\mathrm{min}$ | m, rad | Station `altitude`, `min_elevation` | 0 m, 0 rad |
| Window and step | $T,\Delta t$ | s | Derived from the orbit | $T=86400$ s (or the length of a shorter one-off orbit); $\Delta t=\min(600,\max(30,T_\mathrm{cycle}/200))$ s |

### Equations

The station sits at its altitude above the reference ellipsoid (WGS84), and its local up direction is the ellipsoid normal. The spacecraft is visible when its elevation is at or above the mask. Around a body other than the Earth, the body also blocks the line of sight when its sphere (equatorial radius) meets the segment from the station to the spacecraft. Refraction and terrain are not modelled.

$\boldsymbol\rho$ is the spacecraft position minus the station position in Earth-fixed coordinates (m), and $\hat{\mathbf u}$ is the local up direction. For occultation, $d_\mathrm{seg}$ is the minimum distance from the centre of the occulting body to the sight segment, $R_\mathrm{b}$ its radius and $d_\mathrm{b}$ the distance from the station to the body centre (all in m).

```math
e=\arcsin\!\left(\operatorname{clamp}\!\left(\frac{\boldsymbol\rho\cdot\hat{\mathbf u}}{\lVert\boldsymbol\rho\rVert},-1,1\right)\right),\qquad
m_\mathrm{occ}=\frac{d_\mathrm{seg}-R_\mathrm{b}}{d_\mathrm{b}}
\tag{1}
```

The search level is $e$ for an Earth orbit and $\min(e,\,e_\mathrm{min}+m_\mathrm{occ})$ when a body can block the path. The spacecraft is visible while the level is at or above $e_\mathrm{min}$. The orbit is propagated once over the window and sampled with the step $\Delta t$. Between samples the inertial position is interpolated by cubic Hermite interpolation, with $s=(t-t_0)/h$ and $h$ the step between the states $(\mathbf r_0,\mathbf v_0)$ and $(\mathbf r_1,\mathbf v_1)$, then rotated into the Earth-fixed frame.

```math
\mathbf r(t)=(2s^3-3s^2+1)\mathbf r_0+h(s^3-2s^2+s)\mathbf v_0+(-2s^3+3s^2)\mathbf r_1+h(s^3-s^2)\mathbf v_1
\tag{2}
```

A pass starts where the level rises above the mask (AOS) and ends where it falls below (LOS). Each crossing is refined by bisection, and a pass open at the edge of the window is clipped there. A short pass that fits between two samples is found from a local maximum of the level below the mask, and the maximum elevation of each pass by golden-section search. Passes are sorted by AOS. For the combined result, overlapping intervals are merged first, so simultaneous contact is not counted twice. A pass counts on the day of its AOS, and the maximum gap includes the gaps before the first and after the last contact.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `passes` | epoch, rad, s | For each pass: station, AOS, LOS, time of maximum elevation, maximum elevation, duration |
| `stations`, `combined` | count, s, rad | Per station and over all stations: pass count, total contact, contact per day, mean and longest pass, maximum gap, maximum elevation |
| `days` | count, s | Per day: pass count and contact time |

### Checks and verdicts

Visibility reports geometry and has no pass or fail check. Missing inputs and calculation errors still appear in the execution status.

### Worked example

The demo propagates the 550 km sun-synchronous orbit with a 30 s step for 86400 s. `TOKYO_GS` is at 35.7126° N, 139.762° E, 40 m, with a 10° mask. The analysis finds three passes. Values are rounded as the program prints them.

| Quantity | Equation | Value |
|---|---|---|
| Pass 1: AOS 00:36:08.548, LOS 00:41:21.932 (UTC) | (1) | 313.38409 s, maximum elevation 16.84° |
| Pass 2: AOS 02:10:06.460, LOS 02:16:58.695 (UTC) | (1) | 412.23450 s, maximum elevation 28.57° |
| Pass 3: AOS 12:51:44.575, LOS 12:59:41.233 (UTC) | (1) | 476.65833 s, maximum elevation 80.29° |
| Total contact | sum of the passes | $313.38409+412.23450+476.65833=1202.27692$ s (20.04 min per day) |
| Largest gap (end of pass 3 to end of window) | | $86400-46781.233=39618.77$ s |
| First gap, gap between passes 2 and 3 | | 2168.5 s, 38085.9 s |

### Limits

- Refraction, terrain and horizon obstructions other than the mask are not modelled.
- For a lunar orbiter the passes are the windows in which the Moon is above the mask (a daily window, from the Earth's rotation), cut by the gaps in which the spacecraft is behind the Moon as seen from the station. For a polar orbit whose plane contains the Earth direction, the hidden part of each revolution is $2\arcsin(R_\mathrm{M}/r)/2\pi$, 39.4 % at 100 km altitude. A station away from the Earth's centre, the Earth's rotation and the Moon's motion shift each boundary by a few degrees.
- A short pass whose sampled levels are all below the mask and have no local maximum can be missed. The search tolerance concerns the interpolated orbit, not the propagation error.
- The window is one day, so passes repeat only if the orbit does. A day is not necessarily representative of a ground-track repeat cycle.

### Verification and source

`equatorial_passes_match_closed_form` in `ground/tests.rs` compares equatorial passes with a closed form, `lunar_orbiter_passes_follow_the_moon_and_are_cut_behind_it` and `lunar_orbiter_is_never_seen_while_the_moon_is_below_the_horizon` check a lunar orbiter against the Moon's elevation and the hidden fraction (visible 60.5 % against the hand value 60.6 %), `station_range_is_the_distance_from_the_station_while_visible` checks the distance range against a separate count, and `gaps_include_edges` and `combined_does_not_double_count` in `visibility.rs` check the gap rule and the merge by hand. The implementation is in [visibility](../../crates/lib/analysis/src/comm/visibility.rs), [pass aggregation](../../crates/lib/analysis/src/comm/passes.rs) and [ground geometry and search](../../crates/lib/astro/src/ground.rs).

## comm.data_throughput — Downlink capacity and backlog

### What it answers

Can the selected downlink carry the data that the spacecraft generates in a day, and how much data is left waiting?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Downlink settings, rate | Closure elevation (link budget) | Capacity $V_\mathrm{cap/day}$ | `link_closes` |
| Passes, mask | Time assignment | Backlog $B$ | `capacity` |
| Daily generation | Capacity and backlog (1) | Downlink margin | `storage` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Downlink rate, radio settings | $R$ | bit/s | `analysis.comm.data_downlink` names the link; the selected link’s `data_rate` (or transceiver `data_rate_down` if omitted) and the radio settings of the [link budget](#commlink_budget--link-budget) | first downlink in name order |
| Required link margin | $M_\mathrm{req}$ | dB | Tightest `margin` criterion over the stations that have the downlink band; a station without a criterion counts as the default (so one station with a looser criterion does not relax the others) | 3 |
| Search window | $T,\Delta t$ | s | As in visibility | as in visibility |
| Lunar closure range span | — | s | Same mission duration or one-off trajectory span as the link budget | Same as the link budget |
| Daily generation | $G$ | bit/day | `total_per_day` of `cdh.data_budget`; the warnings of that volume (for example a state without a rate, counted as 0; not the storage margin) are kept and shown among the checks (only warnings can be carried in this way; a violation in the input is rejected) | must be computable |
| Usable fraction of a pass, initial backlog | $u,B_0$ | 1, bit | `analysis.comm.usable_pass_fraction`, `analysis.comm.initial_backlog` | 1, 0 |
| Storage capacity | $C$ | bit | Tightest `at_most` requirement with `verify.budget = "data"` | optional |

### Equations

Only one downlink contributes capacity (other downlinks are named in a notice), and a station with no settings for its band is not counted. Data are generated at a constant rate $g=G/D$. During a contact the transmitter sends at the effective rate $Ru$ and can serve both the queued data and the data generated at that moment. Between contacts the queue grows at $g$. One transmitter works at a time, so when two stations see the spacecraft at once, the pass that starts first keeps the interval and the later pass gets only the time after it ends.

Before the queue is simulated, each station is limited to the elevations where the downlink closes with the required margin. This uses the link equations (2) to (7) of the [link budget](#commlink_budget--link-budget) at the full rate $R$ and the slant range of its equation (1). For an Earth orbit the closure elevation is found by bisection between horizon and zenith, so a link that fails at zenith never closes. For a lunar orbit, throughput evaluates the selected downlink at the same maximum visible station range as the link budget, with the same Earth-centre fallback if the station never sees the spacecraft during the range span. Other trajectories that use time-sampled distances use their maximum Earth-centre distance within the pass-search window. For these time-sampled models, a station with sufficient margin keeps all its visible passes. Stations that never close are dropped, and the mask of the others is raised to the larger of its own mask and the closure elevation. Passes are found and sorted by AOS as in visibility, and each pass gets the time after the end of the previously assigned pass (a fully covered pass gets none). With direct typed inputs, RF settings must name known stations and each station may occur at most once. If none are known to close and an eligible station has no RF evaluation, the aggregate is `not_evaluated` and the unevaluated station retains its geometric passes.

$D=86400$ s is one day. $t_i$ is the time assigned to pass $i$ in s, and $B$ is the backlog in bit. For an interval of duration $\delta t$ in s, the rate is $r=Ru$ during contact and $r=0$ otherwise. $V_\mathrm{sent}$ is the data sent in the interval, in bit. Intervals are split at day boundaries.

```math
V_\mathrm{cap/day}=\frac{Ru\sum_i t_i}{T/D},\qquad
V_\mathrm{sent}=\min(r\,\delta t,\;B+g\,\delta t),\qquad
B_\mathrm{next}=B+g\,\delta t-V_\mathrm{sent}
\tag{1}
```

The daily margin shown as `downlink_margin` is the ratio $V_\mathrm{cap/day}/G-1$. It is not the margin of the `capacity` check. A vertex is recorded where the queue becomes empty inside a pass, and the largest backlog is the maximum over the recorded vertices.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `link_closure`, `station_closures` | rad | Aggregate and per-station closure: `closes_above` with the elevation, `never_closes`, `not_evaluated`, `no_band_settings` |
| `station_closures[].slant_range`, `station_closures[].margin_db` | m, dB | Lunar closure distance and link margin ($E_b/N_0$ minus required $E_b/N_0$) for the station |
| `passes`, `days` | s, bit | Per pass: assigned time and capacity. Per day: generated, capacity, sent data, backlog at the end |
| `capacity_per_day`, `generated_per_day` | bit/day | Nominal service and demand |
| `downlink_margin` | 1 | $V_\mathrm{cap/day}/G-1$ |
| `max_backlog`, `final_backlog`, `series` | bit | Largest and final backlog, and the backlog at each vertex |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `pointing:<link>@<station>` | — | — | as in `comm.link_budget` (8a) |
| `link_closes` | — | every evaluated station fails to close and no eligible station remains unevaluated | a station never closes (the key names the station, and it is not counted) |
| `capacity` | capacity − generation (bit, no reserve) | negative | — |
| `storage` (only with a storage capacity) | capacity − largest backlog | negative | — |

The notice `downlinks_not_counted` (ok) names the downlinks that were not counted.

### Worked example

The first downlink in name order is `s_down` (2 Mbit/s; `uhf_down` is not counted), with a required margin of 3 dB. The closure elevation is 0.0252701 rad (1.448°), below the 10° station mask, so the passes are those of the visibility example.

| Quantity | Equation | Value |
|---|---|---|
| $d$, $L_\mathrm{fs}$ at 1.448° | link budget (1), (3) | 2548900 m, 167.5992 dB |
| Margin at 1.448° | link budget (7) | $78.5567-(167.5992-164.6528)-63.0103-9.6=3.000$ dB |
| Capacity | (1) | $2000000\times1202.2769165=2404553833$ bit/day (about 301 MB) |
| Generation $G$ | `cdh.data_budget` | 22132224000 bit/day |
| Final and largest backlog | (1) | $22132224000-2404553833=19727670167$ bit |
| `capacity` margin | — | −19727670167 bit (violation) |
| `downlink_margin` | — | $2404553833/22132224000-1=-0.8914$ |
| `storage` margin (`R_STORAGE`, 8 GB) | — | $64000000000-19727670167=44272329833$ bit (ok) |

The rate in contact (2 Mbit/s) is above the generation rate (256160 bit/s), but the queue does not become empty during any of the three passes, so all of the capacity is used. The queue ends the day at its highest point, so the final backlog is also `max_backlog`.

### Limits

- Capacity comes from the selected downlink. Assigning data types to downlinks and evaluating capacity across those links is a next step.
- Generation is uniform and the downlink rate is constant. Rate adaptation and station scheduling are not modelled.
- Closure is judged at one elevation threshold per station.
- The simulated queue is not limited by the storage capacity. If the requirement supplies a capacity, the `storage` check compares it with the largest simulated backlog. The retention estimate in `cdh.data_budget` uses average daily generation over a specified duration.

### Verification and source

`comm_link_rate.rs` checks the volume downlinked using the named link’s rate. `lunar_throughput_uses_the_link_budget_range_and_margin` in `central_bodies.rs` checks exact agreement for a visible lunar downlink and for the Earth-centre fallback. `backlog_hand_calculation` and `capacity_is_rate_times_assigned_time` in `data_throughput/tests.rs` check the queue and the capacity by hand, and `min_elevation_uses_the_central_body_radius` in `comm/link.rs` checks the closure elevation. The implementation is in [throughput](../../crates/lib/analysis/src/comm/data_throughput.rs), [closure](../../crates/lib/analysis/src/comm/data_throughput/closure.rs) and [queue evolution](../../crates/lib/analysis/src/comm/data_throughput/backlog.rs).

## cdh.data_budget — Data volume and storage

### What it answers

How much housekeeping (HK) and mission data does the spacecraft generate in a day, and how much storage is needed to hold the data until it can be sent down?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Part rates, mode shares | Mean part rate (1) | Daily data $G_\mathrm{HK}$, $G_\mathrm{mission}$ | `mode_shares` |
| HK overhead, compression | Daily volume (2) | Required capacity $B_\mathrm{req}$ | `storage_margin` |
| Storage, retention | Capacity and margin (3), (4) | Storage margin $m_\mathrm{store}$ | `downlink` |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Per-unit data rates | $r_{i,s}$ | bit/s | Part attributes `hk_rate`, `mission_rate`, by state | at least one part needs a rate |
| Mode assignments | — | — | `modes/<ID>.toml`: part state, duty, active count, spare state | a part with a rate but no assignment counts as 0 in that mode, with a warning |
| Mode share | $w_m$ | 1 (shown as %) | `analysis.power.mode_share.<mode>`; with a case mode, that mode has share 1 | required |
| HK overhead | $o$ | 1 | `analysis.cdh.packet_overhead` | 0 |
| Mission compression | $q$ | 1 | `analysis.cdh.compression_ratio` (compressed over uncompressed) | 1 |
| Storage, reserve | $C,s$ | bit, 1 | Part with role `obc`: `storage_capacity` times `count`; `analysis.cdh.storage_margin` | capacity required; reserve 0.20 |
| Retention | $T_\mathrm{ret}$ | s | `analysis.cdh.retention` | 1 day |
| Downlink volume | $V_\mathrm{down}$ | bit/day | Typed input `downlink_per_day` | not set by the design projection |

### Equations

Each part has a data rate for each state. As for the [mode load](power.md#powermode_load--mode-power-consumption), the mode definitions give the state, duty and unit count, which yields the mean rate $\bar r_{im}$ of a part in a mode. The time share of each mode gives the average over a day. A rate that is written but is neither a value nor a value per state (for example a vector), or whose unit cannot be read, is a missing input naming the part, not an empty table; the C&DH mode view shows no value for that part (no total, a warning) rather than 0. Time not assigned to any mode generates no data, and a warning reports it. A `storage_capacity` that is written but cannot be read is also a missing input naming the part, so the part is not left out of the total capacity, and `cdh.data_budget` gives no result; the data budget view (`fune budget data`) and `comm.data_throughput` do not use the capacity and still give their values. The compression ratio multiplies the mission stream, and the packet overhead is a fraction added to the HK stream. The required storage is the data generated over the retention time $T_\mathrm{ret}$, while the spacecraft cannot downlink. The data budget view (`fune budget data`, see [budgets](budgets.md)) uses the same retained volume and compares it with the requirement limit after the budget’s system reserve. The daily and retained data volumes must be finite and non-negative before the storage check is evaluated.

For part $i$ and mode $m$, the state $s'$ has time fraction $f_{ims'}$ (its duty), unit count $n_{ims'}$ and rate $r_{ims'}$, in bit/s. $\bar r_{im}$ is the weighted rate of part $i$ in mode $m$ in bit/s. $G_\mathrm{HK}$ and $G_\mathrm{mission}$ are the daily volumes in bit. $B_\mathrm{req}$ is the required capacity in bit. $m_\mathrm{store}$ is the storage margin and $m_\mathrm{warn}$ its warning boundary. $D=86400$ s.

```math
\begin{align}
\bar r_{im}&=\sum_{s'}f_{ims'}\,n_{ims'}\,r_{ims'} &&\tag{1}\\
G_\mathrm{HK}&=D\,(1+o)\sum_{m,i}w_m\,\bar r_{im,\mathrm{HK}},\qquad
G_\mathrm{mission}=D\,q\sum_{m,i}w_m\,\bar r_{im,\mathrm{mission}} &&\tag{2}\\
B_\mathrm{req}&=(G_\mathrm{HK}+G_\mathrm{mission})\,T_\mathrm{ret}/D &&\tag{3}\\
m_\mathrm{store}&=C/B_\mathrm{req}-1,\qquad m_\mathrm{warn}=\frac{s}{1-s} &&\tag{4}
\end{align}
```

$m_\mathrm{warn}$ follows from asking that $B_\mathrm{req}\le(1-s)C$, that is, the storage keeps the fraction $s$ free. With $s=0.2$, $m_\mathrm{warn}=0.25$. Parts whose state or value is unresolved are left out of (1) and a warning is returned. If $V_\mathrm{down}$ is supplied, the balance $V_\mathrm{down}-(G_\mathrm{HK}+G_\mathrm{mission})$ is also computed.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `hk_per_day`, `mission_per_day`, `total_per_day`, `average_rate` | bit/day, bit/s | Daily production and its average rate |
| `modes`, `parts` | bit/s, bit/day | HK and mission rate by mode (after the factors), and the daily volumes and share by part |
| `storage_capacity`, `storage_required`, `capacity_margin` | bit, bit, 1 | $C$, $B_\mathrm{req}$, $m_\mathrm{store}$ |
| `storage_reserve`, `required_capacity_margin` | 1 | $s$ and $m_\mathrm{warn}$ |
| `downlink_balance_per_day` | bit/day | Downlink surplus, if $V_\mathrm{down}$ is supplied |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `mode_shares` | — | shares sum above 1 by more than $10^{-9}$ (input error) | shares sum below 1 by more than $10^{-9}$ |
| `hk:<kind>:<mode>`, `mission:<kind>:<mode>` | — | — | state or assignment problem (`<kind>` is `unassigned` or `missing_value`) |
| `storage_margin` | $m_\mathrm{store}$ | below 0 | from 0 up to $m_\mathrm{warn}$ |
| `downlink` (only with $V_\mathrm{down}$) | $V_\mathrm{down}$ − daily generation (bit) | negative | — |

If $B_\mathrm{req}$ is 0 there is no ratio and `storage_margin` is ok. Only this analysis reports `storage_margin` (`comm.data_throughput` does not), so a requirement that checks it uses `verify.analysis = "cdh.data_budget"`.

### Worked example

In the demo, the HK rates of the parts that are on in each mode add up to $2000+500+1000+3\times200+1000+500=5600$ bit/s (OBC, GPS, PCDU, three reaction wheels, star tracker and UHF transceiver). The packet overhead is 0.1. The camera produces 20 Mbit/s when on. In `MISSION` it is on for half of the time, and the compression ratio is 0.5. The mode shares are 0.1 (`DOWNLINK`), 0.05 (`MISSION`) and 0.85 (`NOMINAL`). The OBC has 8 GB = 64000000000 bit and the retention is 2 days.

| Quantity | Equation | Value |
|---|---|---|
| HK rate in each mode | (1), (2) | $5600\times1.1=6160$ bit/s |
| Mission rate in `MISSION` | (1), (2) | $20\times10^6\times0.5\times0.5=5\times10^6$ bit/s |
| $G_\mathrm{HK}$ | (2) | $86400\times6160=532224000$ bit |
| $G_\mathrm{mission}$ | (2) | $86400\times0.05\times5\times10^6=21600000000$ bit |
| Daily total | (2) | 22132224000 bit (2.77 GB) |
| $B_\mathrm{req}$ | (3) | 44264448000 bit |
| $m_\mathrm{store}$ | (4) | $64000000000/44264448000-1=0.44586$ (ok) |

### Limits

- This is a retention model with average rates. It does not know when the contacts occur. The [throughput analysis](#commdata_throughput--downlink-capacity-and-backlog) uses the contact windows.
- The volume of each mode comes from fixed rates, with no queueing, file system overhead or redundancy in the storage.

### Verification and source

`cdh/data_budget/tests.rs` has `hand_calculated_budget`, `compression_and_overhead` and `storage_verdict_follows_the_reserve`, which check aggregation, the stream factors and the verdict boundaries against hand calculations. The implementation is in the [CDH calculation](../../crates/lib/analysis/src/cdh/data_budget.rs), the [mode rates](../../crates/lib/analysis/src/cdh/data_budget/mode_rates.rs) and the [projection](../../crates/app/projection/src/cdh.rs).

## References

- Harald T. Friis, *A Note on a Simple Transmission Formula*, Proceedings of the IRE 34(5), 1946.
- James R. Wertz and Wiley J. Larson (eds.), *Space Mission Analysis and Design*, 3rd edition, Microcosm Press and Kluwer, 1999.
- David A. Vallado, *Fundamentals of Astrodynamics and Applications*, 4th edition, 2013.
- [Design model](../model.md#54a-communication-settings-analysiscommtoml).
