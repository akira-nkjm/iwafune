# Budget analyses

A budget sums one quantity over the whole design and compares it with a limit. The compliance table then collects the verdicts of budgets and analysis checks for each requirement. Neither is an analysis in the `fune analyze` list. They have their own commands.

| Entry point | Purpose | Main inputs | Main outputs |
|---|---|---|---|
| `fune budget mass` | Track dry mass and loaded mass | Part masses, counts, growth, harness, loaded propellant | Rows by allocation, dry and wet totals, margins |
| `fune budget power` | Track mode consumption | Mode loads, growth, power allocations | Selected mode, rows by allocation, margin of every mode |
| `fune budget data` | Track stored data | Data rates, mode shares, retention, data allocations | Stored volume, retention and margin |
| `fune requirement compliance` | Judge requirements | Constraints, verification links, quantified cases | Verdict, decisive check and case for each requirement |

## Common ground

A budget uses the case's resolved inputs. For mass, the case `side` selects the nominal, minimum or maximum side of a part's uncertain mass. For power, the case mode selects the mode that is summed. For data, the case mode counts for the whole day, and without one the mode shares in `analysis.power.mode_share` are used. An analysis used for compliance resolves its own case as described in the [analysis entry page](index.md#common-ground).

- **Limit.** The `at_most` constraint of a requirement with `verify.budget = "<kind>"` (the smallest if several apply). No limit is built in. Without one the budget gives the total and no verdict, and `fune check` warns (`budget.limit_unset`).
- **System reserve.** `[<kind>].system_margin` in `budget/allocation.toml`, the fraction of the limit kept back by the system lead (0 or more, less than 1; default 0).
- **Allocations.** `[<kind>.alloc]` in the same file assigns a target to a subsystem, an assembly or a part, by ID.
- **Growth.** `[growth]` in `budget/policy.toml` gives one fraction per part maturity (`off_the_shelf`, `modified`, `new`) to add to an estimate. A part without a maturity, or a maturity without an entry, has growth 0.

## Budget rollup

### What it answers

How much of the usable limit is taken by the design, how much of each allocation is used, and how much room remains?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Part values, counts | Totals (1) | Total $B_\mathrm{g}$ | System verdict |
| Growth, system reserve | Usable amount, margin (1) | Margin $M$ | Row verdict |
| Limit, allocations | Row margins (1) | Row margin $M_j$ | |

### Inputs

| Quantity | Symbol | Unit | Design data | Default |
|---|---|---|---|---|
| Mass of a part | $v_i$ | kg | Part attribute `mass` for the case side | required to count (else in `uncounted`) |
| Mean sunlit power of a part in the mode | $v_i$ | W | Result of [mode load](power.md#powermode_load--mode-power-consumption), unit count included | no value: in `uncounted` |
| Stored data of a part | $v_i$ | bit | Daily data from [`cdh.data_budget`](comm.md#cdhdata_budget--data-volume-and-storage) over the retention period, unit count included | Retention of 1 day |
| Harness allowance fraction | $a$ | 1 | `[harness].allowance` in `budget/policy.toml` | 0 if omitted |
| Harness records | $\ell_k$, $\rho_k$, $c_k$ | m, kg/m, 1 | `length`, the nominal `linear_density` of the catalog item in `wire`, and `cores` of each `harness/<ID>.toml` | length and wire required to count (else in `harness_records.uncounted`); 1 core |
| Unit count | $n_i$ | 1 | Part `count` (mass only; power and data use 1) | 1 |
| Growth | $g_i$ | 1 | `[growth]` by part maturity; data, the harness and loaded propellant use 0 | 0 |
| System limit | $L$ | kg, W, bit | Tightest `at_most` requirement with `verify.budget` | none (no system verdict) |
| System reserve | $s$ | 1 | `[<kind>].system_margin` | 0 |
| Allocation | $L_j$ | kg, W, bit | `[<kind>.alloc]` entry for row $j$ | optional |

### Equations

Mass sums the dry mass of the parts and adds the harness as a separate row, equation (2). If the design has propulsion, the loaded propellant (`propulsion.propellant`) is a separate row without growth, and a wet total includes it. Power sums the growth-adjusted mean sunlit load in one mode: the case mode, or the mode with the largest total (every mode is shown too). The data budget compares the stored volume from `cdh.data_budget` with the usable limit. Each allocation uses its parts’ daily generation multiplied by retention in days.

A part goes to the first of its own allocation, the nearest ancestor assembly with one, its subsystem, and the row `Other`.

![Limit, system reserve, margin and used amount](../assets/figures/budgets-rollup.svg)

*The limit L of the demo power budget in mode `DOWNLINK` splits into the growth-adjusted total, the margin and the system reserve s·L. The usable amount U is L less the reserve.*

$B$ is the current total, $B_\mathrm{g}$ the total with growth, $U$ the usable amount and $M$ the margin, in the unit of $v_i$. $B_{\mathrm{g},j}$ is the sum over the items of row $j$.

```math
B=\sum_i n_i v_i,\qquad B_\mathrm{g}=\sum_i n_i v_i(1+g_i),\qquad
U=L(1-s),\qquad M=U-B_\mathrm{g},\qquad M_j=L_j-B_{\mathrm{g},j}
\tag{1}
```

The harness mass is the larger of the allowance and the mass of the recorded cables, so recording the first cables of a design never makes the harness lighter than the allowance. When the recorded mass is the larger one, nothing is added for cables that are not recorded yet.

```math
m_\mathrm{harness}=\max\Bigl(a\sum_i n_i v_i,\ \sum_k \ell_k\,\rho_k\,c_k\Bigr)
\tag{2}
```

The sum over $i$ covers the parts only. When every cable is recorded, set the allowance to 0 so that the recorded mass is used even if it is smaller. A cable whose length, wire or linear density is not written is not counted as 0: it is listed with what it needs. A value that is written but cannot be used (a unit of another dimension, a negative length, 0 cores, or a file that cannot be read) is a missing input, and there is no total.

Growth is applied once per item, and the system reserve once to the limit, not to allocations. The propellant is one item with count 1 and growth 0, and the wet margin uses the same $U$.

### Outputs

| Output | Unit | Meaning |
|---|---|---|
| `total`, `margin`, `limit`, `system_margin` | kg, W, bit; 1 | $B_\mathrm{g}$, $M$, $L$, $s$ |
| `rows` | kg, W, bit | Per row: $B$, $B_\mathrm{g}$, allocation, margin, verdict |
| `mode`, `modes` | W | Mode used by the power budget, and total, usable amount and margin of every mode |
| `retention` | time | Retention period used for stored data |
| `harness_allowance` | kg | The harness allowance, when it is the larger one and is included in the dry and wet totals (else null) |
| `harness_records` | kg | Mass of the recorded cables, whether it is the one in the totals (`used`), and the cables whose mass is not known (`uncounted`, with what each `needs`); null without records |
| `propellant` | kg | Loaded propellant, the wet total with margin and verdict, the tanks |
| `limit_requirement`, `verdict`, `uncounted`, `missing`, `notes` | — | Requirement that set the limit, system verdict, parts left out, missing inputs, notes |

### Checks and verdicts

| Check | Margin | Violation | Warning |
|---|---|---|---|
| System verdict | $M$ | $M<0$ | — |
| Row verdict | $M_j$ | $M_j<0$ | — |

A margin of zero or more is `ok`. A row without an allocation is `ok` with no margin, and without a limit there is no system verdict. A row can be a violation while the system is `ok`. An allocation with an invalid or dimensionally incompatible unit is an input error (exit code 2). `fune budget` exits with code 1 when inputs are missing or the system total (for mass, also the wet total) is a violation. The mass budget also exits with code 1 if propulsion inputs are missing or the propellant analysis fails. `uncounted` lists parts left out for having no value.

### Worked example

In the demo project, `fune budget mass`, `power` and `data` give the following.

| Quantity | Equation | Value |
|---|---|---|
| Mass: dry total with growth (parts 5.548 kg) | (1), (2) | $6.2349+0.05\times5.548=6.5123$ kg |
| Mass: recorded cables, less than the allowance of 0.2774 kg | (2) | $(0.35\times2+0.28\times8)\times3.2\times10^{-3}=0.009408$ kg |
| Mass: $U$ (`R_MASS` 12 kg, reserve 10 %), $M$ | (1) | $12\times0.9=10.8$ kg, $10.8-6.5123=4.2877$ kg |
| Mass: wet total (propellant 0.067219 kg), wet margin | (1) | 6.579519 kg, 4.220481 kg |
| Mass: `aocs` row (1.0981 kg with growth, allocation 1.6 kg) | (1) | $M_j=0.5019$ kg |
| Power: largest mode `DOWNLINK` | (1) | 18.72275 W |
| Power: $U$ (`R_POWER` 24 W, reserve 15 %), $M$ | (1) | $24\times0.85=20.4$ W, 1.67725 W |
| Power: `comm` row (11.27425 W, allocation 3 W) | (1) | −8.27425 W (violation; system `ok`) |
| Data: 2.766528 GB/day for 2 days, $U$ (`R_STORAGE` 8 GB, reserve 20 %), $M$ | (1) | 5.533056 GB stored, 6.4 GB usable, 0.866944 GB margin |

### Limits

- The budgets only sum values. Peak load, generated power, the battery profile and the time evolution of the backlog need the dedicated analyses.
- A mass total depends on the parts that have a mass and on the propellant result.
- Allocation margins do not include the system reserve.

### Verification and source

`mass_budget_by_hand` in `budget.rs` checks growth, count, reserve, margin and verdict by hand arithmetic. The implementation is in the [rollup](../../crates/lib/analysis/src/budget.rs) and the [budget service](../../crates/app/service/src/budget.rs).

## Requirement compliance

### What it answers

For each requirement, does the design meet it, and which case and check decide the answer?

<!-- flow -->
| Inputs | Equations | Outputs | Checks |
|---|---|---|---|
| Constraint, check key | Key matching | Row verdict | `no_link` |
| Cases | Verdict rank, margin order | Decisive case | `missing_inputs` |
| Verification target | Case ranking | Check and margin | `key_not_produced` |

### Inputs

| Quantity | Design data | Default |
|---|---|---|
| Constraint | `[constraint]` in `requirements/<ID>.toml` (`at_most`, `at_least`, `equal` or `range`) | required for a numeric criterion |
| Verification target | `verify.analysis` with optional `verify.check`, or `verify.budget` | optional (none: not verified) |
| Cases | `quantify.all_cases = true`, or `quantify.cases = [...]` | the target's own default case |
| Design input | Top-level `input`, for example `mission_duration` | optional |

### Equations

Compliance adds no formula. It does not compare a measured value with the constraint again, but reads the verdict that the analysis or budget made for each case. The verdict rank, from worst to best, is `violation`, not verified, `warning`, `ok`. Within a verdict a smaller margin (see [margins](index.md#read-a-result)) is tighter, and a missing margin comes after a finite one. A budget's margin is $M$ of equation (1) of the [budget rollup](#budget-rollup).

For each case the table runs the target on a draft design without the other requirements that share its criterion (nothing is saved), so each requirement is judged against its own constraint. A requirement's check key matches a produced key if they are equal or the requirement key is followed by `:` or `@` (`margin` covers every `margin:<link>@<station>`). Cases are `all_cases` in ID order, the named `cases` in order, or one run without a case. The worst verdict, then the smallest margin, picks the check (for a budget, between the wet and dry totals) and then the case. That case is the decisive case, and its check and message are the row's.

### Outputs

| Output | Meaning |
|---|---|
| `verdict`, `reason`, `detail` | Verdict of the row, and the reason and detail for missing evidence |
| `value`, `margin`, `check` | Budget total, margin of the decisive check or budget, and the decisive check (key, label, owner) |
| `decisive_case`, `cases` | Case that decided the row, and the result for each case |
| `summary` | Number of requirements and number by verdict |

In the GUI, the budget panels on the Overview show totals and limits, and the `Compliance` tab of Requirements shows verdicts, checks and cases.

### Checks and verdicts

The row verdict is that of the decisive case, and a requirement is not `ok` if any case could not be verified. A row that is not verified has a reason.

A budget case with uncounted parts is not verified and lists the part IDs in `detail`. The same holds for a mass case with cables of unknown mass, unless the harness allowance is used. For power, this includes unassigned parts and parts without a calculable average in the mode the budget uses for that case. A mass case also reports missing propellant inputs or a failed propellant analysis. A design without propulsion is evaluated on dry mass. A known budget violation takes precedence.

| Reason | Meaning |
|---|---|
| `no_link` | No analysis or budget named |
| `design_input` | Gives an analysis input, nothing to verify |
| `missing_inputs` | Inputs missing (in `detail`), or a budget has no limit |
| `failed` | An analysis failed or the budget returned an error |
| `key_not_produced` | No check with that key (produced keys in `detail`) |
| `unknown_target` | The analysis, budget or case does not exist |
| `criterion_not_applied` | The check takes its criterion from requirements, but this requirement is not used as one (its direction or dimension does not match), so a check of the same key that ran on defaults or on another limit is not taken as its evidence |
| `unreadable_file` | The requirement file cannot be read (file name and line in `detail`) |

`fune requirement compliance` exits with code 1 when a requirement is violated or its file cannot be read, and `--deny-unverified` also fails for not verified rows. Warnings never fail it.

### Worked example

The demo includes a storage violation in the all-day imaging case.

| Quantity | Equation | Value |
|---|---|---|
| `R_LINK_MARGIN` (`verify.check = "margin"`: `uhf_down`, `s_down`, `uhf_up` at `TOKYO_GS`) | margin order | all `ok`; decisive `uhf_down`, 3.05 dB |
| `R_STORAGE` (`verify.budget = "data"`, 8 GB), `hot_imaging` data (`MISSION` all day) | 54.066528 GB/day × 2 days | 108.133056 GB stored |
| `R_STORAGE` margin in `hot_imaging` | (1) of the rollup | $8(1-0.20)-108.133056=-101.733056$ GB (−813864448000 bit): violation, the other case is `ok` |
| `R_DEPLOY`, `R_MISSION`, `R_THRUST_POWER` | — | `no_link`, `design_input`, input `maneuvers` missing |

### Limits

- The table reports the evidence of the selected targets and cases and does not edit the design.
- Keys that cover several checks are comparable only if their margins are of the same kind. Use a specific key when that matters.
- A requirement that covers a whole analysis can compare margins of different units in the tie-break.

### Verification and source

`the_worst_case_decides_and_unverified_outranks_a_warning` in the service's `requirements/tests.rs` covers the worst-case selection, and `tests/requirements_compliance.rs` runs the table on the demo. The implementation is in the [compliance service](../../crates/app/service/src/requirements.rs) and the [criteria](../../crates/app/model/src/design/criteria.rs).

## References

- [Design model: requirements and the compliance table](../model.md#79-requirements-one-file-per-requirement-and-the-compliance-table).
- [Design model: allocations and margin policy](../model.md#8-allocations-and-margin-policy-budget).
- [Analyses entry page](index.md).
