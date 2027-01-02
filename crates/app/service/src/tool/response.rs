//! 解析のコードが返した JSON の検査。宣言した出力（`tool.toml` の `[outputs]`）は、単位を読んで量を確かめ、SI に直す。
//! 宣言していない値は、中身を見ずにそのまま残す。

use super::PROTOCOL;
use fune_model::design::ToolOutput;
use sat_analysis::spec::{Check, Verdict};
use sat_units::{Unit, UnitError, excluded_symbols, parse_unit_of, si_unit_of};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// 検査の済んだ結果。
#[derive(Debug, Clone)]
pub struct ToolResult {
    /// 宣言した値は `{ value（SI）, unit, dimension }`、宣言していない値は返されたまま
    pub output: Map<String, Value>,
    pub checks: Vec<Check>,
}

/// 返ってきた JSON（知らない欄は無視する）。
#[derive(Deserialize)]
struct Raw {
    protocol: String,
    status: Status,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    output: Map<String, Value>,
    #[serde(default)]
    checks: Vec<RawCheck>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Ok,
    Failed,
}

#[derive(Deserialize)]
struct RawCheck {
    key: String,
    #[serde(default)]
    label: Option<String>,
    verdict: Verdict,
    #[serde(default)]
    message: String,
    #[serde(default)]
    margin: Option<f64>,
}

/// 結果の JSON を読む。`Err` は解析の失敗の理由（コードが返した理由か、JSON や単位の誤り）。
pub fn read(text: &str, outputs: &BTreeMap<String, ToolOutput>) -> Result<ToolResult, String> {
    let raw: Raw = serde_json::from_str(text)
        .map_err(|e| format!("The result does not have the form of {PROTOCOL}: {e}"))?;
    if raw.protocol != PROTOCOL {
        return Err(format!(
            "The result is written in `{}`; this version of fune reads {PROTOCOL}",
            raw.protocol
        ));
    }
    if matches!(raw.status, Status::Failed) {
        return Err(raw
            .error
            .filter(|e| !e.trim().is_empty())
            .unwrap_or_else(|| "The analysis failed without giving a reason".to_owned()));
    }
    let mut output = raw.output;
    for (name, declared) in outputs {
        let value = output.get_mut(name).ok_or_else(|| {
            format!("The result has no `{name}`, which [outputs] of tool.toml declares")
        })?;
        *value =
            quantity(value, &declared.dimension).map_err(|e| format!("Output `{name}`: {e}"))?;
    }
    Ok(ToolResult {
        output,
        checks: checks(raw.checks)?,
    })
}

/// コードが失敗として返した理由（結果が失敗でない・読めないなら None）。プロセスが異常終了したときの説明に使う。
pub(super) fn reported_failure(text: &str) -> Option<String> {
    let raw: Raw = serde_json::from_str(text).ok()?;
    raw.error
        .filter(|e| matches!(raw.status, Status::Failed) && !e.trim().is_empty())
}

/// 宣言した出力 1 つ → SI の値。
fn quantity(written: &Value, dimension: &str) -> Result<Value, String> {
    let (Some(value), Some(unit)) = (
        written.get("value"),
        written.get("unit").and_then(Value::as_str),
    ) else {
        return Err(format!(
            "it is declared as {dimension}, so it needs a value and a unit"
        ));
    };
    let parsed = parse_unit_of(unit, dimension).map_err(|e| unit_problem(unit, dimension, e))?;
    let si_unit = si_unit_of(dimension).map_err(|e| e.to_string())?;
    Ok(json!({
        "value": to_si(value, &parsed)?,
        "unit": si_unit,
        "dimension": dimension,
    }))
}

fn unit_problem(unit: &str, dimension: &str, error: UnitError) -> String {
    match error {
        UnitError::DimensionMismatch => format!("`{unit}` is not a unit of {dimension}"),
        UnitError::OtherQuantity => format!(
            "`{unit}` is not a unit of {dimension} (it contains one of {}, which belong to another quantity)",
            excluded_symbols(dimension).join(", ")
        ),
        other => format!("cannot read the unit `{unit}`: {other}"),
    }
}

/// 数・数の配列・`{ "min", "max" }` を、形を保って SI に直す。
fn to_si(value: &Value, unit: &Unit) -> Result<Value, String> {
    match value {
        Value::Number(n) => {
            let si = n.as_f64().map(|v| unit.to_si(v)).filter(|v| v.is_finite());
            si.map(Value::from)
                .ok_or_else(|| format!("{n} is not a finite number in SI units"))
        }
        Value::Array(items) => items.iter().map(|v| to_si(v, unit)).collect(),
        Value::Object(ends)
            if ends.len() == 2 && ends.contains_key("min") && ends.contains_key("max") =>
        {
            let mut out = Map::new();
            for (key, end) in ends {
                out.insert(key.clone(), to_si(end, unit)?);
            }
            Ok(Value::Object(out))
        }
        other => Err(format!(
            "its value must be a number, an array of numbers or {{ min, max }}, not {other}"
        )),
    }
}

/// 判定。キーは要求が名指すので、空と重複を認めない。
fn checks(raw: Vec<RawCheck>) -> Result<Vec<Check>, String> {
    let mut seen = BTreeSet::new();
    raw.into_iter()
        .map(|c| {
            if c.key.trim().is_empty() {
                return Err("A check has an empty `key`".to_owned());
            }
            if !seen.insert(c.key.clone()) {
                return Err(format!("Two checks have the key `{}`", c.key));
            }
            let label = c.label.unwrap_or_else(|| c.key.clone());
            Ok(Check::new(&c.key, &label, c.verdict, c.message).with_margin(c.margin))
        })
        .collect()
}

#[cfg(test)]
mod tests;
