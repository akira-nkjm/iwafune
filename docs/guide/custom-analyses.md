# Write your own analysis

When the analyses of iwafune do not cover a calculation, such as the performance of your payload, you can add your own in Python, or as a program in any language. It takes its inputs from the design, so the numbers are never typed twice, and its results are shown with units and verdicts like those of the built-in analyses.

This page builds one on the demo satellite (`fune init my-demo --demo`): the ground sample distance of the camera. Every key of the settings file is in the [data model](../model.md#714-tools-your-own-analyses).

## Before you start

Analyses in Python run with [uv](https://docs.astral.sh/uv/), which prepares Python and the packages. [Install uv](https://docs.astral.sh/uv/getting-started/installation/) first. A program that you build yourself does not need it.

## Create it

```console
$ fune tool new gsd
✔ Created tools/gsd
  gsd.py
  gsd.py.lock
  tool.toml
Next:
  fune tool approve gsd
  fune analyze tools.gsd
```

The folder `tools/gsd/` is part of the design: commit it to git with the rest. The files hold a small example that already runs. Replace it with your calculation.

`tools/gsd/tool.toml` says what to run, what goes in and what comes out:

```toml
label  = "Ground sample distance"
script = "gsd.py"

[inputs]
altitude = "conditions.orbit.altitude"

[outputs]
gsd = { dimension = "Length", label = "Ground sample distance" }
```

An input is a path of the design, as in `fune set`, or a value that fune computes: `{ analysis = "structure.mass_properties", value = "total_mass" }`. `fune check` tells you when a path does not exist, and renaming a part changes the inputs too.

`tools/gsd/gsd.py` is the calculation:

```python
# /// script
# requires-python = ">=3.10"
# dependencies = []
# ///
from fune_tool import check, quantity, run

PIXEL_PITCH_UM = 5.5
FOCAL_LENGTH_MM = 580.0
LIMIT_M = 6.0


def gsd(altitude):
    metres = altitude.value("km") * PIXEL_PITCH_UM / FOCAL_LENGTH_MM
    verdict = "ok" if metres <= LIMIT_M else "violation"
    checks = [
        check("gsd", verdict, f"{metres:.2f} m, limit {LIMIT_M} m", margin=1 - metres / LIMIT_M)
    ]
    return {"gsd": quantity(metres, "m")}, checks


run(gsd)
```

`fune_tool` comes with fune, so there is nothing to install. You do not have to use it, but it is convenient: you take each number in the unit your formula needs, and it stops when the unit does not fit. With `altitude.value("kg")`, the analysis fails with `kg is not a unit of Length` instead of giving a wrong number. [Exchange with your own analyses](../tool-protocol.md) describes it, and how to do without.

To use packages, write them in `dependencies`, for example `["numpy>=2"]`, and run `uv lock --script gsd.py` in the folder.

## Approve it and run it

The code runs with your permissions, so fune runs it only after you have approved it:

```console
$ fune analyze tools.gsd --approve
✔ Approved tools.gsd for the first time
…
✔ tools.gsd ran
 Output                         Value
───────────────────────────────────────
 Ground sample distance (gsd)   5.22 m
 Verdict   Item   Detail
──────────────────────────────────────
 ✔ ok      gsd    5.22 m, limit 6.0 m
Use --json for the full result and the log
```

`--approve` is handy while you write the code. For the code of someone else, read it first and then use `fune tool approve gsd`. After any change to the folder fune asks again, and it names the files that changed.

`--case` runs it for an analysis case, as for the built-in analyses. The result is kept and shown again until the inputs or the code change; `--rerun` runs the code anyway.

`fune tool ls` lists your analyses, whether their code is approved, and whether the kept results still fit the design:

```console
$ fune tool ls
 ID          Name                     Runs     Code       Results
──────────────────────────────────────────────────────────────────
 tools.gsd   Ground sample distance   gsd.py   approved   no case: ok
```

`outdated` means that the inputs or the code have changed since; run the analysis again.

## Use code you already have

```bash
fune tool add ~/work/snr.py             # copies it to tools/snr/
fune tool add build/snr --id snr_fast   # a program works too
```

fune copies the one file and its lock file, if there is one next to it. Copy the other files it needs, such as a table or a module, into the folder yourself. Then write the inputs and outputs in `tool.toml`, and at the end of the script pass your function to `run`.

## In Rust or another language

`fune tool new link_check --rust` creates a small Cargo package that runs as it is. fune does not build it: run `cargo build --release` in the folder before you approve it, and again after each change. The folder `target/` stays out of git, so everyone builds the program on their own computer.

In any language, the program reads one JSON file and writes another. [Exchange with your own analyses](../tool-protocol.md) has the format.

## When it does not run

| Message | What to do |
|---|---|
| `missing inputs` | The design has no value there yet. Set it with the command in the message |
| `is not approved on this computer` | Read the code, then run `fune tool approve <ID>` |
| `the lock file … does not exist`, or uv could not prepare the environment | Run `uv lock --script <file>` in the folder of the analysis, also after changing `dependencies` |
| `took longer than 60 s` | Write a longer limit in `tool.toml`: `timeout = { value = 5, unit = "min" }` |
| `is not a unit of …` | The input is another quantity than the code expects. Compare the path in `tool.toml` with the code |

What you `print` in the code is kept as a log. It is shown when the analysis fails, and is in the output of `--json`.
