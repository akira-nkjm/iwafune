"""Convenience library for analyses that fune runs (fune-tool/1).

    from fune_tool import quantity, run

    def snr(mass, aperture):
        d = aperture.value("mm")          # a number, in the unit you ask for
        return {"snr": quantity(41.2, "dB")}

    run(snr)

`run` calls the function with the inputs of tool.toml as keyword arguments and hands
the result back to fune. fune puts this file on the import path; there is nothing to
install. Using it is optional: the same JSON files can be read and written directly
(docs/tool-protocol.md).
"""

import inspect
import json
import math
import os
import re
import sys
import traceback
from fractions import Fraction

__all__ = ["Curve", "Quantity", "UnitError", "check", "context", "quantity", "run"]

PROTOCOL = "fune-tool/1"
_BASE_DIMENSIONS = 9
_MAX_NESTING = 32


class UnitError(ValueError):
    """A unit that cannot be read, or a unit of another kind of quantity."""


# --- Units: the symbols come from fune with every run; only the expressions are read here. ---


class _Unit:
    __slots__ = ("dim", "log", "offset", "scale")

    def __init__(self, scale, dim, offset=0.0, log=None):
        self.scale, self.dim, self.offset, self.log = scale, dim, offset, log

    def to_si(self, x):
        if self.log is not None:
            return self.scale * 10.0 ** (x / self.log)
        return x * self.scale + self.offset

    def from_si(self, si):
        if self.log is not None:
            if not si > 0.0:
                raise UnitError("a value must be positive to be expressed in a logarithmic unit")
            return self.log * math.log10(si / self.scale)
        return (si - self.offset) / self.scale


def _checked(scale, dim):
    if not math.isfinite(scale) or scale == 0.0:
        raise UnitError("the unit is out of range")
    for e in dim:
        if not (-128 <= e.numerator <= 127 and e.denominator <= 127):
            raise UnitError("an exponent of the unit is out of range")
    return _Unit(scale, dim)


def _mul(a, b):
    return _checked(a.scale * b.scale, tuple(x + y for x, y in zip(a.dim, b.dim)))


def _div(a, b):
    return _checked(a.scale / b.scale, tuple(x - y for x, y in zip(a.dim, b.dim)))


def _one():
    return _Unit(1.0, (Fraction(0),) * _BASE_DIMENSIONS)


def _exponent(text):
    text = text.strip()
    if "." in text and re.fullmatch(r"[0-9+.\-]+", text):
        raise UnitError("write a fraction such as ^(1/2) instead of a decimal exponent")
    if not re.fullmatch(r"[+-]?[0-9]{1,3}", text) or not -128 <= int(text) <= 127:
        raise UnitError(f"cannot read the exponent `{text}`")
    return int(text)


def _power(unit, exponent):
    if exponent.denominator == 1:
        step = _div if exponent < 0 else _mul
        out = _one()
        for _ in range(abs(exponent.numerator)):
            out = step(out, unit)
        return out
    return _checked(unit.scale ** float(exponent), tuple(e * exponent for e in unit.dim))


class _Parser:
    """`*`, `/`, `^` and parentheses, read from left to right like fune does."""

    def __init__(self, text, table):
        self.tokens = re.findall(r"[*/^()]|[^*/^()]+", text)
        self.tokens = [t.strip() for t in self.tokens if t.strip()]
        self.at = 0
        self.depth = 0
        self.table = table
        self.symbols = set()

    def peek(self):
        return self.tokens[self.at] if self.at < len(self.tokens) else None

    def take(self):
        token = self.peek()
        self.at += 1
        return token

    def expression(self):
        out = self.factor()
        while self.peek() in ("*", "/"):
            step = _mul if self.take() == "*" else _div
            out = step(out, self.factor())
        return out

    def factor(self):
        token = self.take()
        if token == "(":
            self.depth += 1
            if self.depth > _MAX_NESTING:
                raise UnitError("too many nested parentheses")
            unit = self.expression()
            self.close()
            self.depth -= 1
        elif token is None or token in "*/^)":
            raise UnitError("a symbol is missing")
        else:
            unit = self.symbol(token)
            if unit.offset != 0.0 or unit.log is not None:
                raise UnitError(f"`{token}` cannot be combined with other units")
        if self.peek() != "^":
            return unit
        self.take()
        return _power(unit, self.exponent())

    def exponent(self):
        if self.peek() != "(":
            return Fraction(_exponent(self.take() or ""))
        self.take()
        numerator, denominator = _exponent(self.take() or ""), 1
        if self.peek() == "/":
            self.take()
            denominator = _exponent(self.take() or "")
        self.close()
        if denominator == 0:
            raise UnitError("the exponent divides by zero")
        return Fraction(numerator, denominator)

    def close(self):
        if self.take() != ")":
            raise UnitError("a parenthesis is not closed")

    def symbol(self, token):
        entry = self.table.get(token)
        if entry is None:
            raise UnitError(f"unknown unit `{token}`")
        self.symbols.add(entry.get("base", token))
        dim = tuple(Fraction(e) for e in entry["dim"])
        return _Unit(entry["scale"], dim, entry.get("offset", 0.0), entry.get("log"))


def _parse(text, table):
    """The unit and the symbols in it, without their prefixes."""
    if not isinstance(text, str):
        raise UnitError(f"a unit is written as text such as \"kg\", not {text!r}")
    text = text.strip()
    if not text:
        return _one(), set()
    parser = _Parser(text, table)
    if text in table:  # also `dB/K`, which is one symbol
        return parser.symbol(text), parser.symbols
    try:
        unit = parser.expression()
        if parser.peek() is not None:
            raise UnitError("text is left over")
    except UnitError as e:
        raise UnitError(f"cannot read the unit `{text}`: {e}") from None
    return unit, parser.symbols


# --- Values. ---


def _numbers(value, convert, what="the value"):
    """Applies `convert` to a number, a (nested) list of numbers, or a {min, max}."""
    if hasattr(value, "tolist"):  # numpy
        value = value.tolist()
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        return convert(float(value))
    if isinstance(value, (list, tuple)):
        return [_numbers(v, convert, what) for v in value]
    if isinstance(value, dict) and set(value) == {"min", "max"}:
        return {k: _numbers(v, convert, what) for k, v in value.items()}
    raise TypeError(f"{what} must be a number or an array of numbers, not {value!r}")


class Quantity:
    """A value with a unit. `value("mm")` gives the number in that unit."""

    __array_ufunc__ = None  # numpy asks this class, which refuses

    def __init__(self, value, unit, dimension=None, reject=()):
        self._value = _numbers(value, lambda x: x)
        self.unit = unit
        self.dimension = dimension
        self._reject = frozenset(reject)

    def value(self, unit):
        """The number (or the list of numbers) in `unit`; an error if `unit` is of another kind."""
        if unit == self.unit:
            return self._value
        table = _request()["units"]
        target, symbols = _parse(unit, table)
        source, _ = _parse(self.unit, table)
        kind = self.dimension or f"a value in `{self.unit}`"
        if target.dim != source.dim:
            raise UnitError(f"`{unit}` is not a unit of {kind}")
        wrong = sorted(symbols & self._reject)
        if wrong:
            raise UnitError(f"`{unit}` is not a unit of {kind} (`{wrong[0]}` is of another quantity)")
        return _numbers(self._value, lambda x: target.from_si(source.to_si(x)))

    def __repr__(self):
        return f"Quantity({self._value!r}, {self.unit!r})"

    def _refuse(self, *_):
        raise TypeError(
            f"{self!r} has a unit, so take the number out first, with the unit you want: "
            f'.value("{self.unit}")'
        )

    __add__ = __radd__ = __sub__ = __rsub__ = __mul__ = __rmul__ = _refuse
    __truediv__ = __rtruediv__ = __floordiv__ = __rfloordiv__ = __mod__ = __rmod__ = _refuse
    __pow__ = __rpow__ = __neg__ = __pos__ = __abs__ = __matmul__ = __rmatmul__ = _refuse
    __lt__ = __le__ = __gt__ = __ge__ = __eq__ = __ne__ = _refuse
    __float__ = __int__ = __bool__ = __len__ = __iter__ = __getitem__ = _refuse
    __hash__ = object.__hash__


def quantity(value, unit):
    """A value to return, with the unit it is in."""
    return Quantity(value, unit)


class Curve:
    """A function of one variable, given by points: `at` and `values` are Quantity lists."""

    def __init__(self, at, values):
        self.at = at
        self.values = values

    def __repr__(self):
        return f"Curve(at={self.at!r}, values={self.values!r})"


def check(key, verdict, message="", label=None, margin=None):
    """A verdict to return: `return output, [check("snr", "ok", "41 dB, limit 30 dB")]`."""
    if verdict not in ("ok", "warning", "violation"):
        raise ValueError(f"the verdict of `{key}` must be ok, warning or violation, not {verdict!r}")
    out = {"key": key, "label": label or key, "verdict": verdict, "message": message}
    if margin is not None:
        out["margin"] = margin
    return out


# --- The exchange with fune. ---

_loaded = None


def _request():
    global _loaded
    if _loaded is None:
        path = os.environ.get("FUNE_TOOL_REQUEST")
        if not path:
            raise RuntimeError("no input: run this analysis with `fune analyze tools.<name>`")
        with open(path, encoding="utf-8") as f:
            _loaded = json.load(f)
        if _loaded.get("protocol") != PROTOCOL:
            raise RuntimeError(f"fune speaks {_loaded.get('protocol')}, this library {PROTOCOL}")
    return _loaded


def context():
    """The case, the configuration and the uncertainty side of this run."""
    return dict(_request()["context"])


def _input(raw):
    if isinstance(raw, dict) and "unit" in raw:
        return Quantity(raw["value"], raw["unit"], raw["dimension"], raw.get("reject", ()))
    if isinstance(raw, dict) and "at" in raw:
        return Curve(_input(raw["at"]), _input(raw["values"]))
    return raw


def _plain(value, path):
    """The value as JSON. `path` names it in errors."""
    if isinstance(value, Quantity):
        return {"value": _plain(value._value, path), "unit": value.unit}
    if isinstance(value, Curve):
        return {"at": _plain(value.at, path), "values": _plain(value.values, path)}
    if hasattr(value, "tolist"):  # numpy
        value = value.tolist()
    if isinstance(value, float) and not math.isfinite(value):
        raise ValueError(f"{path} is {value}, which is not a usable result")
    if value is None or isinstance(value, (bool, int, float, str)):
        return value
    if isinstance(value, dict):
        return {str(k): _plain(v, f"{path}.{k}") for k, v in value.items()}
    if isinstance(value, (list, tuple)):
        return [_plain(v, f"{path}[{i}]") for i, v in enumerate(value)]
    raise TypeError(f"{path} is a {type(value).__name__}, which cannot be returned")


def _arguments(function, inputs):
    """The inputs, if they are what the function takes."""
    parameters = inspect.signature(function).parameters.values()
    if any(p.kind is p.VAR_KEYWORD for p in parameters):
        extra = set()
    else:
        extra = set(inputs) - {p.name for p in parameters}
    named = (p for p in parameters if p.kind in (p.POSITIONAL_OR_KEYWORD, p.KEYWORD_ONLY))
    missing = {p.name for p in named if p.default is p.empty} - set(inputs)
    problems = []
    if missing:
        problems.append(f"[inputs] of tool.toml lacks {', '.join(sorted(missing))}")
    if extra:
        problems.append(f"the function does not take {', '.join(sorted(extra))}")
    if problems:
        raise TypeError(f"{function.__name__}: {'; '.join(problems)}")
    return {name: _input(raw) for name, raw in inputs.items()}


def _call(function):
    returned = function(**_arguments(function, _request()["inputs"]))
    output, checks = returned if isinstance(returned, tuple) else (returned, [])
    if not isinstance(output, dict):
        raise TypeError(
            f"{function.__name__} must return a dict (or a dict and a list of checks), "
            f"not {type(output).__name__}"
        )
    return {
        "protocol": PROTOCOL,
        "status": "ok",
        "output": {str(k): _plain(v, str(k)) for k, v in output.items()},
        "checks": _plain(list(checks), "checks"),
    }


def run(function):
    """Calls `function` with the inputs and gives the result, or the reason it failed, to fune."""
    path = os.environ.get("FUNE_TOOL_RESPONSE")
    if not path:
        raise SystemExit("This analysis is run by fune: fune analyze tools.<name>")
    try:
        response = _call(function)
    except Exception as e:  # noqa: BLE001 - whatever the function raises is the reason it failed
        traceback.print_exc(file=sys.stderr)
        reason = f"{type(e).__name__}: {e}"
        response = {"protocol": PROTOCOL, "status": "failed", "error": reason}
    partial = f"{path}.part"
    with open(partial, "w", encoding="utf-8") as f:
        json.dump(response, f, ensure_ascii=False, allow_nan=False)
    os.replace(partial, path)
