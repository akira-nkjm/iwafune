//! Python の補助ライブラリ（`fune_tool.py`）が、Rust の側と同じ読み方をすること。実際に Python で動かす
//! （手元に Python が無ければ飛ばし、CI では飛ばさずに失敗させる）。

use fune_model::design::{ToolOutput, UncertaintySide};
use fune_service::tool::request::{InputQuantity, InputValue, Request, RequestContext};
use fune_service::tool::{
    PYTHON_LIBRARY, PYTHON_LIBRARY_FILE, REQUEST_VARIABLE, RESPONSE_VARIABLE, response,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::process::{Command, Output};

/// `script` を、入力 `inputs` と補助ライブラリを置いた一時フォルダで動かす。プロセスの結果と、書かれた結果の JSON。
fn run(script: &str, inputs: BTreeMap<String, InputValue>) -> Option<(Output, String)> {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let context = RequestContext {
        case: Some("hot".into()),
        configuration: None,
        side: Some(UncertaintySide::Max),
    };
    let request = Request::new("tools.test".into(), context, inputs);
    std::fs::write(path("in.json"), serde_json::to_string(&request).unwrap()).unwrap();
    std::fs::write(path(PYTHON_LIBRARY_FILE), PYTHON_LIBRARY).unwrap();
    std::fs::write(path("script.py"), script).unwrap();
    let ran = Command::new("python3")
        .arg(path("script.py"))
        .env(REQUEST_VARIABLE, path("in.json"))
        .env(RESPONSE_VARIABLE, path("out.json"))
        .output();
    match ran {
        Ok(output) => Some((
            output,
            std::fs::read_to_string(path("out.json")).unwrap_or_default(),
        )),
        Err(e) if std::env::var_os("CI").is_none() => {
            eprintln!("skipped: python3 does not start ({e})");
            None
        }
        Err(e) => panic!("python3 does not start: {e}"),
    }
}

fn quantity(value: Value, dimension: &str) -> InputValue {
    InputValue::Quantity(InputQuantity::si(value, dimension).unwrap())
}

fn declared(outputs: &[(&str, &str)]) -> BTreeMap<String, ToolOutput> {
    let output = |(name, dimension): &(&str, &str)| {
        let declared = ToolOutput {
            dimension: (*dimension).into(),
            label: None,
        };
        ((*name).to_owned(), declared)
    };
    outputs.iter().map(output).collect()
}

/// `body`（関数 `f(x)` の中身）を、入力 `x` で動かした結果を読む。
fn f(
    body: &str,
    x: InputValue,
    outputs: &[(&str, &str)],
) -> Option<Result<response::ToolResult, String>> {
    let script = format!(
        "from fune_tool import check, context, quantity, run\ndef f(x):\n    {body}\nrun(f)\n"
    );
    let (output, text) = run(&script, BTreeMap::from([("x".to_owned(), x)]))?;
    assert!(output.status.success(), "{output:?}");
    Some(response::read(&text, &declared(outputs)))
}

/// 記号と、それを組み合わせた式。読めないはずのものも混ぜる。
fn expressions() -> Vec<String> {
    let symbols: Vec<String> = sat_units::unit_symbols()
        .map(|s| format!("{}{}", s.prefix, s.base))
        .collect();
    let mut out = symbols.clone();
    for (i, a) in symbols.iter().enumerate() {
        // 記号ごとに、相手を変えながら 1 つずつの形を試す
        let b = &symbols[(i * 7 + 3) % symbols.len()];
        out.extend([
            format!("{a}*{b}"),
            format!("{a} / {b}"),
            format!("{a}^2/{b}"),
            format!("{b}/({a}*s)"),
            format!("{a}^-3"),
            format!("{a}^(1/2)"),
            format!("({a}/{b})^2*{a}"),
        ]);
    }
    out.extend(
        [
            "",
            " kg ",
            "V/Hz^(1/2)",
            "deg/h^(1/2)",
            "s^(-1/2)",
            "m^(4/2)",
            "m^+2",
            "dB/K",
            "dB / K",
            "dBm/Hz",
            "s^-1/2",
            "W/K*s",
            "m^-128",
            "m^128",
            "m^0",
            "Hz^0.5",
            "m^",
            "m^(1/0)",
            "m^1/2/3",
            "*m",
            "m*",
            "m//s",
            "(m",
            "m)",
            "()",
            "((m))",
            "m^2^2",
            "(m^64)^-2",
            "(m^64)^2",
            "Tm^26",
            "Tm^27",
            "krad",
            "kkg",
            "kh",
            "hm",
            "Nm",
            "N m",
            "KG",
            "degC",
            "degC*m",
            "(degC)",
            "1/s",
            "2*m",
            "m^(1/2)^2",
            "m^1000",
            "m^(a)",
            "µm",
            "ü",
        ]
        .map(str::to_owned),
    );
    out
}

/// Python が読んだ単位: 倍率・ずれ・対数の係数・次元の指数（分子と分母）。
type ReadUnit = (f64, f64, Option<f64>, Vec<(i8, i8)>);

/// 単位式の読み方は、読めないものの判断も含めて `sat_units::parse_unit` と同じ。
#[test]
fn unit_expressions_are_read_like_sat_units_reads_them() {
    let expressions = expressions();
    let script = r#"
import json, os
import fune_tool
data = fune_tool._request()
out = []
for text in data["inputs"]["texts"]:
    try:
        u, _ = fune_tool._parse(text, data["units"])
        dim = [[e.numerator, e.denominator] for e in u.dim]
        out.append([u.scale, u.offset, u.log, dim])
    except fune_tool.UnitError:
        out.append(None)
json.dump(out, open(os.environ["FUNE_TOOL_RESPONSE"], "w"))
"#;
    let inputs = BTreeMap::from([("texts".to_owned(), InputValue::Plain(json!(expressions)))]);
    let Some((output, text)) = run(script, inputs) else {
        return;
    };
    assert!(output.status.success(), "{output:?}");
    let read: Vec<Option<ReadUnit>> = serde_json::from_str(&text).unwrap();
    assert_eq!(read.len(), expressions.len());
    let mut accepted = 0;
    for (text, python) in expressions.iter().zip(read) {
        let rust = sat_units::parse_unit(text).ok();
        assert_eq!(
            python.is_some(),
            rust.is_some(),
            "`{text}`: {python:?} {rust:?}"
        );
        let (Some((scale, offset, log, dim)), Some(unit)) = (python, rust) else {
            continue;
        };
        accepted += 1;
        assert!(
            (scale / unit.scale() - 1.0).abs() < 1e-14,
            "`{text}`: {scale}"
        );
        assert_eq!(
            (offset, log),
            (unit.offset(), unit.log_factor()),
            "`{text}`"
        );
        let exponents = unit.dimension().exponents();
        let exponents: Vec<_> = exponents
            .iter()
            .map(|e| (e.numerator(), e.denominator()))
            .collect();
        assert_eq!(dim, exponents, "`{text}`");
    }
    assert!(accepted > 1000, "{accepted}");
}

/// 値は、書いた単位の数になる。戻した値は宣言した量の SI になり、判定も届く。
#[test]
fn values_are_converted_both_ways() {
    let result = f(
        "print('to the log'); return {'m': quantity(x.value('g') * 2, 'g'), 'side': context()['side']}, [check('k', 'ok', margin=0.5)]",
        quantity(json!(0.62), "Mass"),
        &[("m", "Mass")],
    );
    let Some(result) = result else { return };
    let result = result.unwrap();
    assert_eq!(result.output["side"], json!("max"));
    assert_eq!(result.output["m"]["unit"], json!("kg"));
    let m = result.output["m"]["value"].as_f64().unwrap();
    assert!((m - 1.24).abs() < 1e-12, "{m}");
    assert_eq!(result.checks[0].margin, Some(0.5));

    for (value, dimension, unit, want) in [
        (json!(293.15), "Temperature", "degC", json!([20.0])),
        (json!(100.0), "Dimensionless", "dB", json!([20.0])),
        (json!([0.0, 0.001]), "Length", "mm", json!([[0.0, 1.0]])),
        (
            json!({"min": 1.0, "max": 2.0}),
            "Power",
            "mW",
            json!([{"min": 1000.0, "max": 2000.0}]),
        ),
        (json!(0.002), "Torque", "mN*m", json!([2.0])),
    ] {
        let body = format!("return {{'v': [x.value('{unit}')]}}");
        let result = f(&body, quantity(value, dimension), &[]).unwrap().unwrap();
        assert_eq!(result.output["v"], want, "{unit}");
    }
    // 受け取った値と曲線は、そのまま返せる
    let curve = InputValue::Curve {
        at: InputQuantity::si(json!([1.0, 2.0]), "Time").unwrap(),
        values: InputQuantity::si(json!([3.0, 4.0]), "AbsorbedDose").unwrap(),
    };
    let result = f(
        "return {'v': x.values, 'c': x}",
        curve,
        &[("v", "AbsorbedDose")],
    );
    let output = result.unwrap().unwrap().output;
    assert_eq!(output["v"]["value"], json!([3.0, 4.0]));
    assert_eq!(output["c"]["at"], json!({"value": [1.0, 2.0], "unit": "s"}));
}

/// 種類の違う単位・単位を書かない計算・使えない結果は、理由の付いた失敗になる。
#[test]
fn mistakes_become_failures_with_a_reason() {
    for (body, dimension, reason) in [
        (
            "return {'v': x.value('mm')}",
            "Mass",
            "`mm` is not a unit of Mass",
        ),
        (
            "return {'v': x.value('mJ')}",
            "Torque",
            "`J` is of another quantity",
        ),
        (
            "return {'v': x.value('degC')}",
            "TemperatureDifference",
            "another quantity",
        ),
        ("return {'v': x.value('kgg')}", "Mass", "unknown unit `kgg`"),
        ("return {'v': x * 2}", "Mass", ".value(\"kg\")"),
        ("return {'v': 2 / x}", "Mass", "take the number out first"),
        (
            "return {'v': float(x)}",
            "Mass",
            "take the number out first",
        ),
        ("return {'v': [1.0, float('nan')]}", "Mass", "v[1] is nan"),
        ("return {'v': {1, 2}}", "Mass", "v is a set"),
        ("return 1.0", "Mass", "must return a dict"),
        (
            "return {'v': 1}, [check('k', 'good')]",
            "Mass",
            "verdict of `k`",
        ),
        (
            "raise ValueError('no solution')",
            "Mass",
            "ValueError: no solution",
        ),
        ("return {'m': 1.0}", "Mass", "Output `m`"),
        (
            "return {'m': quantity(1.0, 's')}",
            "Mass",
            "`s` is not a unit of Mass",
        ),
    ] {
        let outputs: &[(&str, &str)] = if body.contains("'m'") {
            &[("m", "Mass")]
        } else {
            &[]
        };
        let Some(result) = f(body, quantity(json!(1.0), dimension), outputs) else {
            return;
        };
        let error = result.unwrap_err();
        assert!(error.contains(reason), "{body}: {error}");
    }
}

/// 関数の引数と `[inputs]` の名前が合わなければ、計算しない。
#[test]
fn the_arguments_must_match_the_inputs() {
    let script = |signature: &str| {
        format!("from fune_tool import run\ndef f({signature}):\n    return {{'n': 1}}\nrun(f)\n")
    };
    let inputs = || BTreeMap::from([("x".to_owned(), InputValue::Plain(json!(3)))]);
    for (signature, reason) in [
        ("x, y", Some("lacks y")),
        ("", Some("does not take x")),
        ("x, y=1", None),
        ("**all", None),
    ] {
        let Some((_, text)) = run(&script(signature), inputs()) else {
            return;
        };
        let result = response::read(&text, &BTreeMap::new());
        match (reason, result) {
            (None, Ok(_)) => {}
            (Some(reason), Err(e)) => assert!(e.contains(reason), "{signature}: {e}"),
            (_, other) => panic!("{signature}: {other:?}"),
        }
    }
}
