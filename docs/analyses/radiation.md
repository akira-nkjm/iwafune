# Radiation analyses

These analyses estimate the ionising dose that trapped protons and electrons deposit in a part behind a given aluminium shield, and compare the dose accumulated over the mission with the dose the part tolerates.
They answer early design questions such as "how much shielding does this electronics box need in a 550 km orbit?" and "is the margin to the part's total dose tolerance positive?"

| ID | Purpose | Main inputs | Main outputs |
|---|---|---|---|
| `orbit.trapped_flux` | Orbit-averaged and peak flux above each energy, and mission fluence | Earth orbit, mission duration, belt maps | Flux, peak flux and fluence per map and energy |
| `orbit.trapped_dose` | Dose rate in silicon behind aluminium of a given thickness | Earth orbit, belt maps, SHIELDOSE-2 tables | Dose rate versus thickness for solar minimum and maximum |
| `orbit.total_dose` | Mission dose of each part and margin to its tolerance | Phases (durations, orbits), part shielding and tolerance | Part doses, margins, verdicts |

The environment is the NASA AP-8 (protons) and AE-8 (electrons) trapped-particle model, and the dose conversion is SHIELDOSE-2. Both are static, empirical models (see [Limits](#limits-of-the-radiation-analyses)).
The data files are not in the repository; the analyses report them as missing inputs until `fune data fetch radiation` has installed them. Background and data sources are in [trapped-radiation.md](../trapped-radiation.md).

## Common ground

### What is computed and in which order

```mermaid
flowchart LR
    A[Orbit samples, 1 day] --> B[ECEF position]
    B --> C[Field line trace: L and B/B0]
    C --> D[Map lookup: flux above E]
    D --> E[Time average: flux, fluence]
    E --> F[Differential spectrum]
    F --> G[SHIELDOSE-2: dose vs depth]
    G --> H[Part dose and margin]
```

*`orbit.trapped_flux` ends at the time average. `orbit.trapped_dose` continues to the dose curve. `orbit.total_dose` uses that curve for each phase.*

The [orbit conventions](orbit.md#common-ground) define epochs, frames and the daily grid. The radiation analyses use these points:

- The orbit is sampled for one day (`daily_sampling`: span 86 400 s, step at most 600 s; the demo orbit uses 30 s and 2 881 samples), and a case beta override changes the sampled orbit as in the other orbit analyses.
- Each sample is rotated into Earth-fixed axes (ECEF) at its epoch, because the geomagnetic field is fixed in the Earth.
- Only orbits about the Earth are supported. The one-day average represents the whole mission: orbit evolution, seasons and the solar cycle are not followed.

Data each analysis needs:

| Analysis | Belt maps (`ap8min`, `ap8max`, `ae8min`, `ae8max`) | Legacy field files (`jensen_cain_1960`, `gsfc_1966`) | `shieldose2` | `igrf14` |
|---|---|---|---|---|
| `orbit.trapped_flux` | yes | yes | no | no |
| `orbit.trapped_dose` | yes | yes | yes | no |
| `orbit.total_dose` | only when a leg has no environment table of its own | same | same | no |

The IGRF-14 file is installed with the group but only a test uses it.

### Geomagnetic field

AP-8 and AE-8 are tables in the coordinates $(L, B/B_0)$ of a specific geomagnetic field model, so they must be read with coordinates computed from the same field. The field is therefore a spherical-harmonic model (6 degrees for the Jensen–Cain file, reference radius 6 371.2 km, same recursion as the gravity field), not the tilted dipole used elsewhere in iwafune.
Each map has its own field, frozen at its own epoch (the orbit epoch only sets the Earth rotation), the pairing used by SPENVIS and IRBEM. The legacy files are converted to Schmidt coefficients with the IGRF sign; the GSFC 12/66 coefficients are extrapolated to 1970 with a quadratic secular term (the $\tfrac12$ on the second derivative is an assumption about the file).

| Map | Particle | Solar condition (map epoch) | Field used | Field epoch |
|---|---|---|---|---|
| `ap8min` | Proton | Minimum (1964) | Jensen & Cain | 1960.0 |
| `ap8max` | Proton | Maximum (1970) | GSFC 12/66, extrapolated | 1970.0 |
| `ae8min` | Electron | Minimum (1964) | Jensen & Cain | 1960.0 |
| `ae8max` | Electron | Maximum (1970) | Jensen & Cain | 1960.0 |

### Field-line tracing and McIlwain's L

For a point P the shell parameter $L$ and the ratio $B/B_0$ index the maps. Following McIlwain (1961), the second adiabatic invariant $I$ of a particle that mirrors at P, with field magnitude $B_m$ at P, is integrated along the field line, and a function $\mathcal F$ defined for a centred dipole gives $L$:

![Dipole line and mirror points](../assets/figures/radiation-dipole.svg)

*The arc between the two mirror points (highlighted) has $B\le B_m$. In a centred dipole, $L$ is the equatorial distance in units of $a$.*

```math
I=\int_{\mathrm{mirror\ 1}}^{\mathrm{mirror\ 2}}\sqrt{1-\frac{B(s)}{B_m}}\;ds,\qquad
x=\frac{I^{3}B_m}{M},\qquad
L=\frac1a\left(\frac{\mathcal F\!\left(x^{1/3}\right)M}{B_m}\right)^{1/3} \tag{1}
```

$s$ is the arc length, $a=6\,371\,200$ m the reference radius and $M=b_0a^3$ a dipole moment. $\mathcal F$ is solved numerically from the centred-dipole relation (not a polynomial fit; see the [line tracing source](../../crates/lib/astro/src/geomag/lshell.rs)).
AP-8 and AE-8 take the fixed moment $b_0=0.311653\times10^{-4}$ T, so the equatorial field of shell $L$ is $B_0=b_0/L^3$ and the map coordinate is $B/B_0=B_mL^3/b_0$ (the field's own dipole strength is not used).
The line is traced by DOP853 from P to its minimum and on to the conjugate mirror point. A point beyond $16a$, an open line or a $v$ outside the range of $\mathcal F$ gives no $L$.
A sample "without $L$" is outside the model: it counts as zero flux and is reported in `samples_without_l`. For the demo orbit about 10.6 % of the samples (306 of 2 881) have none, at high latitude where the line is open.

### Belt maps and the lookup

A map is an integer file (NSSDC data set PT-11B) holding, for each energy, the integral flux above $E$ as polylines in $B/B_0$ at a grid of $L$ nodes: $\log_{10}F$ falls by $1/4$ over each stored increment of $B/B_0$, and the flux is zero after the last one.

![Sampled orbit in belt coordinates](../assets/figures/radiation-bl.svg)

*An orbit sample $(L,B/B_0)$ lies between two $L$ nodes of a sub-map. Each node is a polyline in $B/B_0$.*

The lookup follows NSSDC RADBELT (`TRARA1`, `TRARA2`), including its single-precision arithmetic, and returns the integral omnidirectional flux $F(>E)$ in cm⁻² s⁻¹. At each of the two energies around $E$ the two $L$ nodes around the sample give an interpolated contour in $B/B_0$, and $\log_{10}F$ is then interpolated linearly in $E$ (not $\ln E$), extrapolating linearly beyond the ends and never below 0.
A flux of 1 cm⁻² s⁻¹ or less is reported as zero, and so is non-finite input, $L\le0$ or $E\le0$.

## orbit.trapped_flux — Trapped particle flux and fluence

### What it answers

How many trapped particles above each energy threshold cross a unit area per second on average in this orbit, how large the peak is, and what fluence accumulates over the mission if that average persists.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Orbit samples | Field-line trace $L$, $B/B_0$ (1) | Mean flux $\bar F$ | — |
| Belt maps, paired fields | Map lookup | Peak flux $F_\mathrm{peak}$ | |
| Mission duration | Average, fluence (2) | Fluence $\Phi$ | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Orbit samples | $\mathbf r(t_i)$ | m | Effective `[orbit]` (a case beta is applied) | required |
| Mission duration | $T$ | s | `at_least` requirement with `input = "mission_duration"` | required |
| Belt maps and paired fields | — | — | `fune data fetch radiation` | must be installed |
| Sample span and step | $S,\ \Delta t$ | s | `daily_sampling` | see Common ground |

The energy thresholds are fixed lists: 0.1, 0.5, 1, 2, 5, 10, 20, 30, 50, 100, 200, 400 MeV for protons and 0.04, 0.1, 0.25, 0.5, 1, 1.5, 2, 3, 4, 5, 6, 7 MeV for electrons.

### Equations

AP-8 and AE-8 give a static, omnidirectional integral flux as a function of $(L,B/B_0,E)$. There is one map for solar minimum (epoch 1964) and one for solar maximum (epoch 1970) for each particle, and the analysis reports all four (in the order proton minimum, proton maximum, electron minimum, electron maximum).
The orbit samples one day, and the result is assumed to hold for the mission.

For each of the two fields, $(L,B/B_0)$ is traced at every sample, and for each paired map and threshold the flux $F_i$ is looked up at sample time $t_i$; samples without $L$ have $F_i=0$. With $S=t_N-t_0$:

```math
\bar F=\frac1S\sum_{i}\frac{(t_{i+1}-t_i)\,(F_i+F_{i+1})}{2},\qquad
\Phi=\bar F\,T,\qquad F_\mathrm{peak}=\max_i F_i \tag{2}
```

The mean uses the trapezoid rule, the fluence multiplies the mean by the mission duration, and the nonzero fraction is the trapezoid mean of the indicator $[F_i>0]$.
$F$ is in m⁻² s⁻¹ (the map's cm⁻² s⁻¹ times $10^{4}$) and $\Phi$ in m⁻².

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `cases[].spectrum[].mean_flux`, `peak_flux` | m⁻² s⁻¹ | $\bar F$ and $F_\mathrm{peak}$ at threshold `energy_mev` |
| `cases[].spectrum[].fluence` | m⁻² | $\Phi$ |
| `cases[].spectrum[].time_fraction` | 1 | Fraction of the span with nonzero flux |
| `cases[].l_min`, `l_max`, `samples_without_l` | 1, 1, count | Range of $L$ and number of samples outside the model |
| `used` | — | Span, step, number of samples and mission duration |

The CLI prints flux in cm⁻² s⁻¹ and fluence in cm⁻².

### Checks and verdicts

There is no verdict. A missing map, field or mission duration makes the analysis a missing input. A non-positive mission duration or an orbit about another body is an error.

### Worked example

Demo orbit: circular, 550 km, sun-synchronous (inclination 97.6°), epoch 2027-04-01, 2 881 samples at 30 s, mission duration 31 557 600 s (one Julian year).
For `ap8min` the field is Jensen & Cain; 306 samples have no $L$ and $L$ ranges from 1.003 to 15.999. `ap8max` (GSFC field) has 309 such samples.

| Quantity | Equation | Value |
|---|---|---|
| $\bar F$ (0.1 MeV, `ap8min`) | (2) | 1193 cm⁻² s⁻¹ printed; in SI 11 925 384.09 m⁻² s⁻¹ ($=1192.54$ cm⁻² s⁻¹) |
| $F_\mathrm{peak}$ | (2) | 157 623 cm⁻² s⁻¹ |
| Nonzero fraction | (2) | 14.6 % |
| $\Phi$ | (2) | $11\,925\,384.09\times31\,557\,600=3.76336501\times10^{14}$ m⁻² $=3.763\times10^{10}$ cm⁻², equal to the program's $3.76\times10^{10}$ cm⁻² |

### Limits

- The result is for trapped particles only and for the one-day sample. Storms, the phase of the solar cycle, secular field change and orbit evolution are not modelled.
- Near the atmospheric cut-off of the proton belt (large $B/B_0$ at low $L$) the flux changes strongly with $L$ and $B/B_0$, so the coordinate definition matters (see [trapped-radiation.md](../trapped-radiation.md)).
- A sample without $L$ counts as zero flux, which can lower the average at high-latitude orbits.

### Verification and source

`equatorial_circular_orbit_matches_hand_calculation` in `orbit/trapped_flux/tests.rs` checks an equatorial circular orbit at $L=2$ in a centred-dipole field and a synthetic map against the analytic flux, linear interpolation in $E$, unit conversion and fluence $=\bar F T$. `radiation/tests/nasa.rs` checks the lookup against the tabulated AE8MIN integral fluxes of the NASA sample output (73 values, relative $5\times10^{-4}$) when the data are installed, and `geomag/lshell_tests.rs` checks that $L$ equals the equatorial distance in units of $a$ for a centred dipole.
Source: [analysis](../../crates/lib/analysis/src/orbit/trapped_flux.rs), [line tracing and L](../../crates/lib/astro/src/geomag/lshell.rs), [lookup](../../crates/lib/astro/src/radiation/flux.rs).

## orbit.trapped_dose — Trapped particle dose versus shielding depth

### What it answers

The dose rate in silicon behind a given equivalent thickness of aluminium, split into trapped protons, trapped electrons and electron bremsstrahlung, for solar minimum and maximum.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Orbit-average flux above $E$ | Differential spectrum (3) | Dose rates $D(d)$ by species | `differential_spectrum` |
| SHIELDOSE-2 tables | Slab dose integral (4) | Total dose rate | |
| Thickness list, geometry | Sphere centre (5) | Worst-case table | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Orbit samples | $\mathbf r(t_i)$ | m | Effective `[orbit]` | required |
| Maps, fields, SHIELDOSE-2 tables | — | — | `fune data fetch radiation` | must be installed |
| Thickness list | $d$ | mm | Analysis input | 0.1, 0.2, 0.5, 1, 1.5, 2, 3, 4, 5, 7, 10, 15, 20 |
| Geometry, proton nuclear option | — | — | Analysis input | `sphere_centre`, `none` |
| Detector | — | — | Fixed | silicon |

A given thickness list needs at least three positive, strictly increasing values. `geometry` is `sphere_centre`, `semi_infinite_slab` or `finite_slab`; `nuclear` is `none`, `local` or `local_with_neutrons`.

### Equations

SHIELDOSE-2 (Seltzer 1994) tabulates the dose versus depth in aluminium for monoenergetic protons and for electrons with their bremsstrahlung photons, with ratios to the detector material. The method integrates these kernels over the spectrum, with depth as the areal density $z=\rho_\mathrm{Al}\,d$ ($\rho_\mathrm{Al}=2.70$ g/cm³).
The geometries are the semi-infinite slab and the finite slab (both one-sided incidence) and the sphere centre (the default: the centre of a solid sphere, all directions).

![Slab and spherical shielding](../assets/figures/radiation-shielding.svg)

*Slab: radiation arrives through one face and the dose is taken at depth $z$. Sphere: the point is the centre of a solid sphere of radius $d$ irradiated from all directions.*

The orbit-averaged integral flux $F_i$ above $E_i$ (cm⁻² s⁻¹, from the lookup and the average (2)) is taken on a log-spaced grid of 25 points per decade over the map range. The differential spectrum places the flux per energy at the geometric mean of neighbouring points; only the first contiguous run of positive differences is kept. If fewer than three differential points remain, the dose of that species is zero.

```math
j_i=\frac{F_i-F_{i+1}}{E_{i+1}-E_i},\qquad E_i^{*}=\sqrt{E_iE_{i+1}} \tag{3}
```

For slab geometries the dose rate at areal depth $z$ is, with $C=1.6021892\times10^{-10}$ Gy·g/MeV and $w(E,z)$ the dose kernel (MeV·cm²/g, detector ratio included; the factor $\tfrac14$ turns omnidirectional flux into the crossing rate through one face):

```math
D_\mathrm{slab}(z)=\frac{C}{4}\int j(E)\,w(E,z)\,E\,d\ln E \tag{4}
```

The integral is done in $\ln E$ with Simpson's rule on 1 001 log-spaced energies from a spline of $\ln j$. The kernels $w$ come from the tables for protons, electrons and bremsstrahlung (zero where the particle stops before depth $z$).
`none` uses ionisation only for protons. `local` uses the second proton table (nuclear attenuation, secondaries deposited locally), and `local_with_neutrons` adds a neutron term. Options 2 and 3 are less tested than option 1.

The sphere is derived from the semi-infinite slab curve with the straight-ahead approximation. SHIELDOSE-2 prints this as the "1/2 dose at the centre of aluminium spheres" in the one-sided normalisation, so the full-sphere dose is twice the printed value:

```math
D_\mathrm{half}(z)=D_\mathrm{semi}(z)\left(1-\frac{d\ln D_\mathrm{semi}}{d\ln z}\right),\qquad
D_\mathrm{sphere}=2\,D_\mathrm{half} \tag{5}
```

At zero depth $D_\mathrm{sphere}=\phi S$ (flux times stopping power). The analysis reports the full sphere (`sphere_centre`); to compare with a tool that prints the SHIELDOSE-2 value unchanged, divide by 2 or use `semi_infinite_slab`.
The proton, electron and bremsstrahlung rates are added. Solar minimum pairs `ap8min` with `ae8min`, and solar maximum pairs `ap8max` with `ae8max`.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `cases[]` | — | One case for solar minimum, one for solar maximum |
| `cases[].table[].shielding` | m | Equivalent aluminium thickness $d$ |
| `cases[].table[].protons`, `electrons`, `bremsstrahlung`, `total` | Gy/s | Dose rates in silicon; `total` is their sum |
| Other outputs | | `used` (see `fune analyze orbit.trapped_dose --json`) |

`worst_case_table()` keeps, at each thickness, the larger total of the two cases and stops at the first thickness where it is not positive; `orbit.total_dose` uses it.

### Checks and verdicts

Missing maps, fields or SHIELDOSE-2 data make the analysis a missing input. If the first run of positive differences starts after the first interval and leaves only two differential points, SHIELDOSE-2 cannot integrate the spectrum. The `differential_spectrum` warning names the omitted species and map. Omitting electrons also omits their bremsstrahlung.

### Worked example

Demo orbit as above, default settings. Printed dose rates, solar minimum (`ap8min`, `ae8min`), in Gy/yr:

| Aluminium | Protons | Electrons | Bremsstrahlung | Total |
|---|---|---|---|---|
| 100 µm | 16.0 | 509 | 1.10 | 526 |
| 500 µm | 3.65 | 75.4 | 0.250 | 79.3 |
| 1.00 mm | 2.37 | 30.1 | 0.128 | 32.6 |
| 2.00 mm | 1.68 | 10.0 | 0.0632 | 11.8 |
| 5.00 mm | 1.22 | 0.774 | 0.0234 | 2.02 |
| 10.0 mm | 0.952 | 0.00777 | 0.0125 | 0.973 |

Solar maximum (`ap8max`, `ae8max`) at 1.00 mm: 1.45, 55.0, 0.256 and 56.7 Gy/yr.

| Quantity | Equation | Value |
|---|---|---|
| Total at 1 mm ($z=0.270$ g/cm²), solar minimum | (4) | $7.5012562\times10^{-8}+9.5497309\times10^{-7}+4.0582473\times10^{-9}=1.0340439\times10^{-6}$ Gy/s, the printed `total`; $\times31\,557\,600=32.63$ Gy/yr |
| Solar maximum against minimum | — | At 1 mm the maximum total ($1.7975695\times10^{-6}$ Gy/s) exceeds the minimum; at 7 mm the minimum ($3.8831728\times10^{-8}$ Gy/s) exceeds the maximum ($3.0198972\times10^{-8}$ Gy/s) |

Electrons dominate at small depth and are gone beyond about 15 mm, so which case is worse depends on the depth.

### Limits

- Trapped protons, trapped electrons and bremsstrahlung only: no solar energetic protons, galactic cosmic rays, displacement damage or single-event effects,.
- The shield is aluminium in one of three simple geometries; the real mass distribution around a part is not modelled, and the sphere formula is the straight-ahead approximation.
- The spectrum is the one-day orbit average, and the minimum and maximum maps use different fields.

### Verification and source

`proton_dose_near_zero_depth_matches_the_integral_of_flux_times_stopping_power` in `orbit/trapped_dose/tests.rs` checks that, for a synthetic proton map, the near-zero-depth dose agrees within 1.5 % with an independent integral over the range table; `radiation/shielding/tests.rs` reproduces the NBS TN 1116 exponential-spectrum sample (integral flux $2.2719\times10^{10}$, mean energy 28.50006 MeV), and `radiation/shielding/tests/tn1116_electron.rs` compares the electron and bremsstrahlung doses of its electron sample within the differences NISTIR 5477 publishes between SHIELDOSE and SHIELDOSE-2, and against the output of the original SHIELDOSE-2 program.
`two_positive_differential_points_after_the_first_interval_warn` checks the warning using a synthetic integral spectrum. Source: [analysis](../../crates/lib/analysis/src/orbit/trapped_dose.rs), [spectrum preparation](../../crates/lib/analysis/src/orbit/trapped_dose/spectrum.rs), [dose integral and sphere](../../crates/lib/astro/src/radiation/shielding/dose.rs).

## orbit.total_dose — Total ionising dose

### What it answers

The dose each part accumulates over the mission behind its equivalent aluminium shielding, and whether the part's total dose tolerance covers that dose with the design margin.

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Phase orbits, durations | Leg dose-rate curve | Part dose $D$ | `dose:<part>` |
| Part shielding $d$ | Rate at thickness | Margin $\mathcal R$ | `phases_left_out` |
| Tolerance, design margin | Dose sum, margin (6) | | `environment_source` |

### Inputs

A part enters the analysis when it has `shielding` or `tid_tolerance`. The curve is a `curve` value (thickness as argument, dose rate as value; strictly increasing thicknesses, positive rates), e.g. `fune set conditions.orbit.dose_rate_by_shielding "0.5:400 1:120 2:30 (mm -> Gy/yr)"` (see [model.md](../model.md)).

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Leg durations; dose-rate curve | $T_\ell$, $q_\ell(d)$ | s, Gy/s | Phase `duration` (else the `mission_duration` requirement); `dose_rate_by_shielding` in the leg's `[orbit]` | required for one usable leg; computed trapped environment |
| Part shielding; tolerance | $d$, $D_\mathrm{tol}$ | m, Gy | Part attributes `shielding` (else `analysis.common.radiation.default_shielding`), `tid_tolerance` | shielding required to evaluate a part; tolerance optional, finite and non-negative when supplied (a written value that cannot be read, such as a range, an unknown unit or a unit of another dimension, is a missing input, not an absent tolerance); a dose-rate curve whose arguments and values differ in number is a missing input |
| Radiation design margin (RDM) | $f$ | 1 | `analysis.common.radiation.design_margin` | 2.0 (echoed in the output) |

### Equations

Each part is a point inside a spherical aluminium shell of one equivalent thickness, and the dose rate comes from a curve of rate against thickness for each leg.
A leg is a phase when any phase has a `duration`, and otherwise a single leg: the design orbit over the mission duration. A phase with its own `[orbit]` has its own orbit and curve. For each leg:

1. A written `dose_rate_by_shielding` always wins (`environment_source = user_table`).
2. Otherwise, if the data are installed and the leg has a duration, `orbit.trapped_dose` computes the curve for that leg's orbit with its defaults: at each thickness the larger of the solar-minimum and solar-maximum totals (`computed_trapped`). If a written case input of the orbit sampling cannot be read (for example a case `beta` in a mass unit, or an `epoch` that is not a date), it is a missing input; no curve is computed without it. A leg whose own orbit fields are not written (for example a phase `[orbit]` without an epoch) is not a missing input of this analysis: that leg simply has no curve, and the other legs are still computed. Requests for the same orbit that arrive together are computed once.
3. Otherwise the leg has no curve and is left out (listed in `legs[].status` as `no_duration` or `no_environment`). At least one leg must have both a duration and a curve.

```mermaid
flowchart LR
    A[Phase orbit] --> B[orbit.trapped_dose]
    B --> D[Larger of min and max]
    E[User curve] --> F[Leg curve]
    D --> F
    F --> G[Rate at part thickness]
    G --> H[Rate times duration, sum]
    H --> I[Margin with RDM]
```

*A user curve always replaces the computed one for its leg.*

For a part at thickness $d$ the rate $q_\ell(d)$ is interpolated linearly in thickness and logarithmically in rate (the geometric mean at the midpoint, no extrapolation):

```math
D=\sum_{\ell}q_\ell(d)\,T_\ell,\qquad
\mathcal R=\frac{D_\mathrm{tol}}{f\,D}-1 \tag{6}
```

$D$ is the part's total dose (Gy) and $\mathcal R$ the margin (the common ratio margin; undefined when $D=0$). A part outside a curve's thickness range is not evaluated (`outside_table`, or `no_shielding`). The part with the smallest margin is `worst`.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `parts[]` | m, Gy/s, Gy, 1 | Shielding, per-leg rate and dose (`phases`), `total`, `tolerance`, `margin`, `verdict`, reason if not evaluated |
| `legs[]` | s, Gy/s, Gy | Phase, status, duration, environment source, rate and dose at the reference thickness |
| Other outputs | | `reference_shielding`, `worst`, `design_margin` (see `fune analyze orbit.total_dose --json`) |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| `dose:<part>` | $\mathcal R$ | $\mathcal R<0$ | No shielding and no default, or shielding outside a curve (no tolerance: a dose, no verdict) |
| `phases_left_out` | — | — | Any leg is left out (the totals are lower bounds) |
| `environment_source` | — | — | An included leg uses a computed curve (trapped particles only; lower bound) |

The KPI is the smallest margin.

### Worked example

The stock demo has no part with `shielding` or `tid_tolerance`, so the analysis reports a missing input (`<part>.tid_tolerance`). For this example a private copy of the demo was changed with the CLI:

```text
fune set OBC.shielding "2.5 mm"
fune set OBC.tid_tolerance "100 Gy"
```

The demo has three phases without a user curve: `LEOP` (30 d) and `NOMINAL_OPS` (730 d) in the 550 km design orbit, and `DISPOSAL` (180 d) in a 250 km orbit. All use the computed curve (the `environment_source` warning appears), and the RDM is the default 2.

| Quantity | Equation | Value |
|---|---|---|
| Rate at 2 mm and 3 mm (550 km, solar maximum), and at 2.5 mm | — | $6.3428862\times10^{-7}$ and $2.7794688\times10^{-7}$ Gy/s; geometric mean $\sqrt{6.3428862\times10^{-7}\times2.7794688\times10^{-7}}=4.19879\times10^{-7}$ Gy/s, the program's rate for both legs ($4.198792\times10^{-7}$) |
| `LEOP` dose (2 592 000 s) | (6) | $4.198792\times10^{-7}$ Gy/s, 1.08833 Gy |
| `NOMINAL_OPS` dose (63 072 000 s) | (6) | $4.198792\times10^{-7}$ Gy/s, 26.48262 Gy |
| `DISPOSAL` dose (15 552 000 s) | (6) | $1.384739\times10^{-7}$ Gy/s (program, at 2.5 mm), 2.15355 Gy |
| $D$ | (6) | $1.08833+26.48262+2.15355=29.7245$ Gy, the program's total of 29.7 Gy |
| $\mathcal R$ | (6) | $100/(2\times29.7245)-1=0.6821$ (68.2 %), verdict `ok` |

The design margin demands 59.4 Gy. Because the curve covers trapped particles only, the dose is a lower bound.

### Limits

- A computed leg covers trapped particles and the SHIELDOSE-2 secondaries, not solar energetic protons, galactic cosmic rays, displacement damage or single-event effects. Legs without duration or curve are omitted, so totals can be lower bounds.
- The shielding is one equivalent aluminium thickness per part (a uniform spherical shell).
- The design margin is a design input, and the environment is static (no belt variation, no storms).

### Verification and source

`orbit/total_dose/tests.rs` checks rate times duration with $D_\mathrm{tol}/(fD)-1$ (10 Gy/yr for 2 yr, tolerance 100 Gy, RDM 2 gives 1.5) and the log-linear midpoint (`the_table_is_read_log_linearly_and_not_extrapolated`: 100 and 4 Gy/yr at 1 and 3 mm give 20 Gy/yr at 2 mm).
Source: [analysis](../../crates/lib/analysis/src/orbit/total_dose.rs), [checks](../../crates/lib/analysis/src/orbit/total_dose/checks.rs), [table interpolation](../../crates/lib/astro/src/math/table.rs).

## Limits of the radiation analyses

- The models are static: one map for solar minimum (1964) and one for solar maximum (1970) per particle, with no solar-cycle phase, no magnetic-storm variation and no secular field change.
- Solar energetic protons and galactic cosmic rays are not included, and neither is any time variation of the environment.
- AE-8 is known to be inaccurate for the outer belt and for the newest observations, and AP-8 is known to overestimate the low-energy proton flux at solar maximum in the South Atlantic Anomaly region ([trapped-radiation.md](../trapped-radiation.md)). The numbers are for concept design.
- Displacement damage and single-event effects are not computed.

## References

- C. E. McIlwain, *Coordinates for Mapping the Distribution of Magnetically Trapped Particles*, J. Geophys. Res., 1961. [Paper](https://doi.org/10.1029/JZ066i011p03681)
- D. M. Sawyer and J. I. Vette, *AP-8 Trapped Proton Environment for Solar Maximum and Solar Minimum*, NSSDC/WDC-A-R&S 76-06, 1976.
- J. I. Vette, *The AE-8 Trapped Electron Model Environment*, NSSDC/WDC-A-R&S 91-24, 1991.
- D. C. Jensen and J. C. Cain, *An interim geomagnetic field*, J. Geophys. Res., 1962 (the 1960 coefficients).
- J. C. Cain, W. Hendricks, R. A. Langel and W. V. Hudson, *A proposed model for the International Geomagnetic Reference Field – 1965*, J. Geomag. Geoelectr., 1967 (GSFC 12/66).
- S. Chapman and J. Bartels, *Geomagnetism*, Oxford University Press, 1940 (Gauss functions).
- S. M. Seltzer, *Updated Calculations for Routine Space-Shielding Radiation Dose Estimates: SHIELDOSE-2*, NISTIR 5477, 1994. [Report](https://nvlpubs.nist.gov/nistpubs/Legacy/IR/nistir5477.pdf)
- S. M. Seltzer, *SHIELDOSE: A Computer Code for Space-Shielding Radiation Dose Calculations*, NBS Technical Note 1116, 1980.
- [Trapped-radiation model and data notes](../trapped-radiation.md).
