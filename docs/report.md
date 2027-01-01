# Report export

`fune report export` writes the tables and figures of a design report from the design data and the analyses, as files you include from **your own Typst document**.
You write the prose; iwafune writes the numbers. Nothing in the design changes, and a new export is always the same bytes for the same design (a snapshot test checks it).
There is no PDF build (`fune report build`), no LaTeX/CSV fragments, no `reports/<ID>.toml`, and no GUI buttons; the [roadmap](roadmap.md) says why and what would add them.

## Use

```bash
fune report export                                  # every item, the default case, English, into exports/report/
fune report export --case hot_imaging --case cold_safe --lang ja
fune report export --item mass --item thermal-result --out build/report
typst compile exports/report/example.typ            # a complete example that includes every item
```

| Option | Meaning |
|---|---|
| `--out <dir>` | Output directory. Default: `exports/report` under the project root. Figures that a previous export wrote and the new one no longer produces are removed (the export records what it wrote in `.fune-report-figures`; your own files in `figs/` are kept; only direct `figs/*.svg` entries are ever removed, a figure that could not be removed stays recorded for the next export, a figure with the same path as one in the current export is overwritten unconditionally, even if you edited it, so move an edited figure away first; a path can be recorded with several hashes and is removed if its content matches any of them; every file is written through a short temporary file (`.fune-tmp-<pid>-<n>`) and renamed, keeping the permissions of the file it replaces (an interrupted export can leave files whose names start with `.fune-tmp-`; the next export does not touch them, so delete them by hand); the export creates `.fune-report-lock` and a temporary list in the directory, so it needs permission to create files there). |
| `--case <ID>` | Analysis case (`cases/<ID>.toml`) for the case-dependent items; repeat for several. Default: the analyses' default case (`analysis/common.toml` `default_case`), once. |
| `--item <name>` | One of `mass`, `mode-power`, `power-channels`, `link-budget`, `thermal-result`, `thermal-history`, `power-history`, `orbit`, `ground-track`, `joints`; repeat for several. Default: all (`ground-track` only when a phase (or the design orbit, when there are no phases) goes around the Earth or the Moon, or when no orbit can be built, `power-channels` only when a part feeds a power net or is a PCDU with a free power port, `joints` only when the design has a part with a `[joint]`). |
| `--lang ja\|en` | Language of headings, captions and notes (default `en`). Names that come from your design (parts, modes, cases) are as you wrote them. The section headings in `example.typ` use the same language. |

The same operation is `POST /api/v1/report/export` with `{ items?, cases?, lang? }`. The server returns the files' contents (`files[].path` and `files[].content`, `revision`, `unavailable`) and writes nothing;
the CLI writes what the same service function returns. So the two produce the same bytes, and the export needs no exception to "design files are written only through Ops" (it writes derived files, not design files).
`exports/` is derived: add it to your `.gitignore` (the demo does) and regenerate it, or commit it if you want the exact tables in review.

## Files

```
exports/report/
  data.json        every exported table, figure summary and citable value (SI values and display strings)
  iwafune.typ      the Typst module (the same file for the same items; no language-dependent text; the joint functions are added only when `joints` is exported)
  example.typ      a document that includes everything that was exported
  figs/
    thermal-history-<case>.svg
    power-history-<case>.svg
    orbit-<central body>.svg            (earth, moon, sun and so on)
    ground-track-<central body>.svg     (earth, moon)
    joints-<case>.svg                   (only when `joints` is exported)
```

Excerpt of `data.json` (the demo, mass table):

```json
{
  "schema": 1,
  "revision": "b3:5e54…",
  "project": "IWAFUNE 6U (demo)",
  "lang": "en",
  "items": ["mass", "mode-power", "power-channels", "link-budget", "thermal-result", "thermal-history", "power-history", "orbit", "ground-track", "joints"],
  "cases": ["hot_imaging"],
  "tables": [
    {
      "item": "mass",
      "caption": "Mass budget",
      "columns": [
        { "header": "Item", "align": "left" },
        { "header": "Unit mass", "unit": "g", "align": "right" }
      ],
      "rows": [
        { "style": "group", "cells": [{ "text": "AOCS" }] },
        { "style": "body", "cells": [{ "text": "Reaction wheel, 10 mN·m·s class (RW_X)" }, …, { "text": "152", "si": 0.152 }] }
      ],
      "notes": ["Masses include the growth margin set per maturity. …", "Model revision: b3:5e54…"]
    }
  ],
  "figures": [{ "item": "thermal-history", "case": "hot_imaging", "file": "figs/thermal-history-hot_imaging.svg", "…": "…" }],
  "values": [{ "key": "part.RW_X.mass", "text": "152 g", "number": "152", "unit": "g", "si": 0.152 }]
}
```

Row `style` is `body`, `group` (a heading row), `subtotal`, `total` or `margin`. A cell's `si` is the SI number (absent for text); `detail` is a short note shown under the value (a part's state in the power table).
Any table or figure whose inputs are missing is still present, with an `unavailable` text ("Not available: missing inputs (…)") and no rows; the command lists them under "Not available because" and the rest of the export is unaffected.

## From Typst

```typst
#import "report/iwafune.typ": *

= Mass budget
The dry mass is #value("budget.mass.total"), of which the reaction wheels are #value("part.RW_X.mass") each.
#mass-table()
#power-channels(unit: "PCDU")

#link-budget(link: "uhf_down@TOKYO_GS")
#thermal-result(case: "hot_imaging")
#thermal-history(case: "hot_imaging")
#power-history(case: "hot_imaging")
#orbit-figure()
#ground-track(body: "earth")
#joint-table()
#joint-angle-history()
#joint-mass-table()
```

| Function | Item |
|---|---|
| `#mass-table()` | Items per subsystem with quantity, unit mass, mass, growth and mass with growth; subtotals; total; limit; margin; propellant and wet total when counted |
| `#mode-power-table()` | Components by modes (mean power without growth margin, with the state and time fraction under it); totals per mode without and with growth margin; eclipse totals when they differ; peak |
| `#power-channels(unit: auto)` | A table per power unit (`unit: "PCDU"` picks one): a row per output channel with the voltage (regulated or not), the connected parts, the nominal and maximum power and the remarks. [Details](#power-channels) |
| `#link-budget(link: auto)` | An input table and a result table per link × station (`link: "<name>@<station>"` picks one). The caption names the link, its direction, the station, the band name and the frequency. The ground power flux density and its limit are in dBW/m² (per reference bandwidth); the margin is in dB |
| `#thermal-result(case: auto)` | Nodes by the steady-state cases (hot, cold, …) with min, max over the cases, the allowable range (operating, else the first kind) and the node's verdict |
| `#thermal-history(case: auto)` | Figure: all node temperatures on one axis, eclipse bands (from `power.orbit_generation` of the same case), the allowable ranges as dashed lines (the operating range, else the first kind the node has; the legend names the kind used) |
| `#power-history(case: auto)` | Figure: generation and load, and the battery state of charge with its lower limit, with eclipse bands. It draws the first mode only; when the case has several modes (a design with no analysis case), the caption says which mode is drawn |
| `#orbit-figure(body: auto)` | Figure per central body (`body: "earth"`, `"moon"`, `"sun"` and so on picks one): the orbit of each phase, with the eclipses as grey bands, a scale bar and the dated departure, flyby and arrival marks. About a planet or a moon it is a parallel projection from a fixed direction, and the parts behind the body are dotted. About the Sun it is the J2000 mean ecliptic plane, with the orbits of the planets as dashed rings. Phases on the same orbit share one line, also when only their epochs differ, and the legend names them all; the grey bands are the eclipses of all of them. One revolution is drawn for a periodic orbit |
| `#ground-track(body: auto)` | Figure per central body (the Earth or the Moon): the ground track of each phase on a longitude and latitude map, with the eclipses; the map of the Earth has the coastlines (Natural Earth 1:110m) and the ground stations |
| `#joint-table(case: auto)` | Joints (`joints` item): a row per part with a `[joint]`, with its axis (part frame), law, tracked direction or fixed angle, range (with the drive rate limit if there is one), and the smallest and largest angle used over the orbit in that case (`joint_angles` of `power.orbit_generation`). A law that a configuration or a mode gives the joint is an extra row after the part's. Written only for a design with a joint |
| `#joint-angle-history(case: auto)` | Figure (`joints` item): the joint angles over the first computed orbit, or over the whole computed span when the orbit does not repeat (the `joint:<part>` series of `power.orbit_generation`; the table gives the smallest and largest over the whole computed span), for each joint that moves a solar panel or a part that can shade one, with eclipse bands and the written range as dashed lines. A design whose joints the power analysis does not use gets the "Not available" text instead |
| `#joint-mass-table()` | Centre of mass (three coordinates) and principal moments (three) over the range of each swept joint, and the largest change of the principal moments against the written pose (`joint_sweeps` of `structure.mass_properties`; a `fixed` joint is not swept). With several joints, also the centre of mass and the moments about the body axes with the joints moved together (`joint_combination`) |
| `#value("<key>", unit: true)` | One value with its unit for prose. Keys: `part.<ID>.mass` (per unit), `budget.mass.{total,limit,margin}`, `kpi.<analysis>.<kpi>[@<case>]` |
| `#value-si("<key>")` | The SI number of that value |
| `revision` | The design revision the files were written from (compare with `fune status`) to find stale tables |

`case: auto` returns every exported case. A case that was not exported stops the compilation with a message that says so. Each function returns a `figure` of kind `table` or `image`, so your numbering and `@ref` apply
(captions are above tables and below figures; chapter-style numbering is whatever your document configures). The paths of `data.json` and the figures are resolved from `iwafune.typ`, so the module can be imported from any document
(if the document is not below the module's directory, give `typst compile` a wider `--root`). Tested with Typst 0.15.1; `typst` is not needed to run `fune report export`.

## Power channels

`#power-channels()` shows what each output of a power unit feeds. Everything comes from the nets and the ports of the design:

- **Power unit**: a part that is the `source` of a power net, or a part with the role `pcdu`. Batteries and solar panels are not listed. A unit without any channel gets no table.
- **CH**: the port in the net's `source`, ordered by number (`OUT2` before `OUT10`). A power port of the unit that is on no net is a free channel, "(free)". Ports that exist only as a template of the kind or the catalog item count too, so write the unused outputs there (`[ports]` with `OUT4 = "power"`). An unused power *input* written the same way is also shown as free, because a port has no direction.
- **Voltage**: the net's `rail`, and "regulated" or "unregulated" from the net's `regulated`; without it, from the rail and the source ([model.md](model.md), nets).
- **Connected to**: the parts on the net; parts with the same name share a line. If a connected part feeds another net, the parts behind it are listed as "Downstream". Parts behind a battery are not followed.
- **Nominal** and **Max**: the sum over the connected and downstream parts, without growth margin, from the calculation of `power.mode_load`. Nominal is the largest mode average, and Max the largest load possible at one time within one mode; sunlight and eclipse are compared separately. Converter losses are not included. A part fed by several channels, of the same or of different power units, is counted in full on each, and a note names it. Power units in series (a channel that feeds another unit) show the same power on both, without this note, unless the part is connected to both directly. Parts that could not be counted are named in a note too.
- **Remarks**: the net's `note`.

When the power cannot be computed, the table is still written, with "-" for the power and the reason in a note. A port whose net has no `source` is not a channel; a note names it (the solar array input is left out without a note).

## Conventions the output follows

- **Units in the column headers**, one unit per column (chosen by `sat_units::format`'s display preferences from the smallest value, or from the largest for the power and time columns); numbers to **3 significant figures** (`sat_units::format::format_number`).
  The link tables have a unit column because each row is a different quantity; temperatures are in °C except the system noise temperature (K).
- **Margins**: each table says whether the growth margin is included and how the margin is measured (notes under the table, and the labels of the rows).
- **Case in the caption** for the items that depend on the case, and **the model revision in a note under every table and figure** and in `data.json`.
- The orbit and ground track figures do not depend on the case. They draw the data of the orbit viewer (`fune orbit view`); a phase whose orbit cannot be built is named in the note under the figure, also when no orbit can be built and the figure is not available.
- Values are the analyses' and the budget's results; nothing is recomputed in the export. Verdicts are the analyses' verdicts.
- Figures are plain SVG: white background, thin axes, monochrome-safe line styles (colours first, then dash patterns, in `fune_report::palette`), text as real `<text>`, fixed 2-decimal coordinates. Ticks stay within the axis, and long legend labels wrap within the figure. Dashed limit lines are drawn for finite bounds.
  The width is 640 units (about 160 mm at report width).

## Where it lives

| Responsibility | Place |
|---|---|
| Data model, `data.json` shape | `fune_report::model` |
| Headings, captions, notes (ja/en) | `fune_report::labels` |
| SVG chart | `fune_report::{chart, legend, ticks, svg, palette}` |
| SVG of the orbit and ground track figures | `fune_report::{plot, globe}` |
| Typst module and example | `fune_report::typst`, `crates/app/report/src/template/iwafune.typ` |
| File layout | `fune_report::files` |
| Building the items from analyses | `fune_service::report::{mass, power, channel, link, thermal, history, orbit, values}` |
| CLI, HTTP | `fune report export`, `POST /report/export` (`fune_service::report::export`) |
