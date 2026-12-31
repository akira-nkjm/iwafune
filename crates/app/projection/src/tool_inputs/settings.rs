//! 追加の解析の入力になる設定の値。軌道と姿勢則は、選んだケースのフェーズが上書きしていればその値。

use super::{ToolValue, usable};
use crate::context::Context;
use crate::missing::MissingInputs;
use fune_model::Target;
use fune_model::design::setting_dims::{setting_curve_dimensions, setting_dimension};
use fune_model::design::settings_view::entries_under;
use fune_model::design::{BudgetKind, SettingEntry};
use fune_model::path::{SettingPath, SettingScope};
use fune_model::value::units::{expect_dimension, quantities_with_units, unit_dimension};
use fune_model::value::{Curve, Quantity, SettingValue, ValueError};
use serde::Serialize;
use serde_json::{Value, json};

/// 設定 `path` の値。書かれていない・読めないなら不足入力に記録する。
pub(super) fn value(
    ctx: &Context<'_>,
    path: &SettingPath,
    reason: &str,
    m: &mut MissingInputs,
) -> Option<ToolValue> {
    let (written, target) = effective(ctx, path);
    ctx.note(target.clone());
    match written.map(|v| to_si(path, &v)).transpose() {
        Ok(value) => usable(value.flatten(), target, reason, m),
        Err(e) => {
            m.push(target, format!("{reason} ({e})"));
            None
        }
    }
}

/// 効いている設定の値と、それを書く場所。
fn effective(ctx: &Context<'_>, path: &SettingPath) -> (Option<SettingValue>, Target) {
    let keys: Vec<&str> = path.segments.iter().map(String::as_str).collect();
    match (path.scope, keys.as_slice()) {
        (SettingScope::Conditions, ["orbit", rest @ ..]) => {
            let root = SettingPath::conditions(&["orbit"]);
            (
                under(root, ctx.orbit_settings(), path),
                ctx.orbit_target(rest),
            )
        }
        (SettingScope::Analysis, ["aocs", "law", mode, rest @ ..]) => {
            let root = SettingPath::analysis(&["aocs", "law", mode]);
            let target = match rest {
                [] => ctx.law_target(mode),
                rest => ctx.law_key_target(mode, &rest.join(".")),
            };
            (under(root, ctx.law(mode), path), target)
        }
        _ => (
            find(ctx.design.setting_entries(), path),
            path.clone().into(),
        ),
    }
}

/// 型付きの設定 `value`（場所は `root`）の中の、`path` の値。
fn under(
    root: SettingPath,
    value: Option<&impl Serialize>,
    path: &SettingPath,
) -> Option<SettingValue> {
    let json = serde_json::to_value(value?).ok()?;
    find(entries_under(&root, &json), path)
}

fn find(entries: Vec<SettingEntry>, path: &SettingPath) -> Option<SettingValue> {
    entries.into_iter().find(|e| e.path == *path)?.value
}

/// 書かれた値を SI にする（配分の表のように 1 つの値でないものは None）。
fn to_si(path: &SettingPath, value: &SettingValue) -> Result<Option<ToolValue>, ValueError> {
    let quantity = |v: Value, dimension: String| Some(ToolValue::quantity(v, Some(dimension)));
    Ok(match value {
        SettingValue::Quantity(q) => {
            let dimension = dimension_of(path, q)?;
            quantity(json!(q.si_as(&dimension)?), dimension)
        }
        SettingValue::Vector(v) => {
            let unit = v.unit.clone().unwrap_or_default();
            let dimension = dimension_of(path, &Quantity::new(v.x, unit.clone()))?;
            let unit = expect_dimension(&unit, &dimension)?;
            quantity(json!([v.x, v.y, v.z].map(|x| unit.to_si(x))), dimension)
        }
        SettingValue::Curve(c) => Some(curve(path, c)?),
        SettingValue::Number(v) => Some(ToolValue::quantity(json!(v), None)),
        SettingValue::Quaternion(q) => Some(ToolValue::quantity(json!([q.w, q.x, q.y, q.z]), None)),
        SettingValue::Integer(v) => Some(ToolValue::Plain(json!(v))),
        SettingValue::Bool(v) => Some(ToolValue::Plain(json!(v))),
        SettingValue::Text(v) => Some(ToolValue::Plain(json!(v))),
        SettingValue::List(v) => Some(ToolValue::Plain(json!(v))),
    })
}

fn curve(path: &SettingPath, c: &Curve) -> Result<ToolValue, ValueError> {
    let (at_dimension, dimension) = match setting_curve_dimensions(path) {
        Some((at, value)) => (at.to_owned(), value.to_owned()),
        None => (unit_dimension(&c.at_unit)?, unit_dimension(&c.unit)?),
    };
    let si = |values: &[f64], unit: &str, dimension: &str| {
        let unit = expect_dimension(unit, dimension)?;
        Ok::<Vec<f64>, ValueError>(values.iter().map(|v| unit.to_si(*v)).collect())
    };
    Ok(ToolValue::Curve {
        at: si(&c.at, &c.at_unit, &at_dimension)?,
        values: si(&c.values, &c.unit, &dimension)?,
        at_dimension,
        dimension,
    })
}

/// 設定の量の名前。次元の表に無い欄は、配分なら種類から、ほかは書かれた単位から決める。
fn dimension_of(path: &SettingPath, q: &Quantity) -> Result<String, ValueError> {
    if let Some(dimension) = setting_dimension(path) {
        return Ok(dimension.to_owned());
    }
    let kind = path
        .segments
        .first()
        .and_then(|s| s.parse::<BudgetKind>().ok());
    if let (SettingScope::Budget, Some(kind)) = (path.scope, kind) {
        return Ok(kind.dimension().to_owned());
    }
    match quantities_with_units(std::slice::from_ref(&q.unit)).as_slice() {
        [name] if !q.unit.is_empty() => Ok((*name).to_owned()),
        _ => unit_dimension(&q.unit),
    }
}
