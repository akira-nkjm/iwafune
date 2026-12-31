# Exchange with your own analyses (`fune-tool/1`)

This page describes how fune hands the inputs to the code of an analysis in `tools/<ID>/` ([model.md §7.14](model.md#714-tools-your-own-analyses)) and takes the result back.
**fune does not run the code yet** (#787): the format, the unit table and the Python library are in place, the command that uses them comes next.

You need this page when you write the code without the Python library, in Rust or any other language. With the library, reading its first section is enough.

## In Python: `fune_tool`

`fune_tool` is one file that fune puts on the import path of your code, so there is nothing to install and its version always fits. It is optional. What it saves you:

- You write only the function. Its arguments are the names in `[inputs]`, and it returns the outputs as a dict.
- You take a number in the unit your formula uses, without converting: `mass.value("g")` and `mass.value("kg")` both work.
- A unit of another kind of quantity stops the calculation, so a wrong path in `tool.toml` or a wrong unit in the code does not give a wrong number: `mass.value("mm")` is an error, and so is `mass * 2`, because the unit is not said.
- You return a value in the unit you have: `quantity(41.2, "dB")`.

```python
from fune_tool import check, quantity, run


def drag(altitude, total):
    h = altitude.value("km")
    m = total.value("kg")
    force = 1e-6 * m / h                          # your formula
    return {"force": quantity(force, "mN")}, [
        check("force_limit", "ok", "far below the limit"),
    ]


run(drag)
```

- `run(function)` calls the function and hands the result to fune. If the function raises an error, or its arguments are not the names in `[inputs]`, the analysis fails with that reason.
- The function returns a dict, or a dict and a list of `check(key, verdict, message, label=…, margin=…)`. The verdict is `"ok"`, `"warning"` or `"violation"`.
- A vector is a list: `position.value("mm")` gives `[x, y, z]`. A range is `{"min": …, "max": …}`. A curve has two quantities, `curve.at` and `curve.values`.
- Text, truth values and whole numbers without a unit arrive as they are. NumPy arrays and numbers can be returned.
- `context()` gives the case, the configuration and the uncertainty side of the run.
- `print` is safe. It goes to the log, not into the result.

What it cannot find: a number used as if it were in another unit after you took it out, and two quantities of the same kind mixed up (the mass of the wrong part).

## The files

fune starts the code with two environment variables. Standard output and standard error are only a log.

| Variable | Contents |
|---|---|
| `FUNE_TOOL_REQUEST` | the path of the JSON file with the inputs |
| `FUNE_TOOL_RESPONSE` | the path where the code writes the result as JSON |

Both files are UTF-8. Ignore fields you do not know: fields can be added, and only a change of meaning makes `fune-tool/2`.

## The request

```json
{
  "protocol": "fune-tool/1",
  "tool": "tools.drag",
  "context": { "case": "hot", "configuration": null, "side": "max" },
  "inputs": {
    "altitude": { "value": 500000.0, "unit": "m", "dimension": "Length" },
    "torque": { "value": 0.002, "unit": "N*m", "dimension": "Torque", "reject": ["J", "Wh", "eV", "W"] }
  },
  "units": {
    "g": { "scale": 0.001, "dim": [0, 1, 0, 0, 0, 0, 0, 0, 0] },
    "mm": { "scale": 0.001, "dim": [1, 0, 0, 0, 0, 0, 0, 0, 0], "base": "m" }
  }
}
```

- **A value with a unit** has `value` in SI, `unit` (its SI unit; an empty text for a dimensionless value) and `dimension` (the name of the quantity, or a unit expression when it has no name). `value` is a number, an array of numbers (a vector, or the rows of a tensor) or `{ "min", "max" }`. A dB value arrives as the linear ratio.
- **A curve** is `{ "at": …, "values": … }`, each of them a value with a unit.
- **Other values** (text, truth values, whole numbers) are plain JSON.
- `reject` lists the symbols that are not a unit of this quantity although the dimension is the same: a torque is not in `J`, and a temperature difference is not in `degC`.
- `side` says which side of the uncertainty was chosen (`nominal`, `min`, `max`). Only the chosen value is given.
- `units` is the table of every symbol fune reads, with the SI prefixes. The value in SI is `value × scale + offset`, or `scale × 10^(value / log)` when there is `log`; `offset` is left out when it is 0. `dim` holds the exponents of length, mass, time, current, temperature, amount, luminous intensity, angle and information. `base` is the symbol without its prefix, for comparing with `reject`.
- Expressions such as `g/cm^3` are not in the table. If you accept them, read `*`, `/`, `^` and parentheses from left to right.

## The result

```json
{
  "protocol": "fune-tool/1",
  "status": "ok",
  "output": { "force": { "value": 1.2, "unit": "mN" }, "note": "anything" },
  "checks": [
    { "key": "force_limit", "label": "Drag force", "verdict": "ok", "message": "1.2 mN, limit 5 mN", "margin": 0.76 }
  ]
}
```

- `status` is `ok` or `failed`. With `failed`, write the reason in `error`.
- **Every output in `[outputs]` of `tool.toml` must be there**, as a `value` with a `unit`. Any unit of the declared quantity will do; fune converts it to SI. A missing unit, or a unit of another quantity, is a failure.
- Other values in `output` can have any form. They have no unit for fune.
- In `checks`, `key` and `verdict` are required, and each `key` appears once. `margin` is the distance to the limit: smaller is worse, and negative does not meet it.
- NaN and infinity are not JSON. Write `failed` instead.
