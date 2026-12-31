//! 追加の解析（`tools/<ID>/tool.toml`。docs/model.md §7.14）の `[inputs]` に書かれた値を、設計から集める。
//! 部品の属性・設定・質量特性の読み方（ケースの `side`・形態・フェーズの軌道と姿勢則）は組み込みの解析と同じ。
//! 足りないものは不足入力で返す（コードを動かす前に分かる）。

mod settings;

use crate::configuration_policy::ConfigurationSource;
use crate::context::Context;
use crate::mass_geometry;
use crate::missing::MissingInputs;
use fune_model::Target;
use fune_model::design::{ComputedValue, PUBLISHED_VALUES, PartField, Tool, ToolInput};
use fune_model::path::{ParamPath, parse};
use fune_model::resolve::{ResolvedPart, SiValue};
use sat_analysis::structure::mass_properties::MassPropertiesSummary;
use serde_json::{Value, json};
use std::cell::OnceCell;
use std::collections::BTreeMap;

/// 量を持たない数の次元名。
const DIMENSIONLESS: &str = "Dimensionless";

/// 入力 1 つの値（SI）。
#[derive(Debug, Clone, PartialEq)]
pub enum ToolValue {
    /// `value` は数・数の配列・`{ min, max }`。`dimension` は次元名か単位式
    Quantity { value: Value, dimension: String },
    /// 1 変数の関数（引数と値は同じ長さ）
    Curve {
        at: Vec<f64>,
        at_dimension: String,
        values: Vec<f64>,
        dimension: String,
    },
    /// 単位を持たない値
    Plain(Value),
}

/// 集めた入力。
#[derive(Debug, Clone, PartialEq)]
pub struct ToolInputs {
    /// `[inputs]` の名前 → 値
    pub values: BTreeMap<String, ToolValue>,
    /// 使った形態と、その選択元（基準なら None）
    pub configuration: Option<(String, ConfigurationSource)>,
    /// 質量特性を使ったとき、質量が書かれていないので数えなかった部品の ID
    pub uncounted: Vec<String>,
}

/// `tool` の入力を、ケースの文脈 `ctx` と明示された形態 `explicit` で集める。
pub fn tool_inputs<'a>(
    ctx: &Context<'a>,
    tool: &Tool,
    explicit: Option<&'a str>,
) -> Result<ToolInputs, MissingInputs> {
    let ctx = ctx.for_analysis(&format!("tools.{}", tool.id), explicit);
    ctx.require_configuration()?;
    ctx.require_case_mode()?;
    let configuration = ctx
        .configuration()
        .map(|(id, source)| (id.to_owned(), source));
    crate::malformed::checked(&ctx, |ctx| {
        let mut m = MissingInputs::new();
        let mass = Mass {
            ctx,
            summary: OnceCell::new(),
        };
        let mut values = BTreeMap::new();
        for (name, input) in &tool.inputs {
            let reason = format!("Input `{name}` of tools.{}", tool.id);
            let value = match input {
                ToolInput::Computed(c) => mass.value(c, &reason, &mut m),
                ToolInput::Path(text) => written(ctx, text, &reason, &mut m),
            };
            if let Some(value) = value {
                values.insert(name.clone(), value);
            }
        }
        let uncounted = mass.uncounted();
        m.finish(|| {
            Some(ToolInputs {
                values,
                configuration,
                uncounted,
            })
        })
    })
}

/// 質量特性。使う入力があるときに 1 回だけ計算する。
struct Mass<'c, 'a> {
    ctx: &'c Context<'a>,
    summary: OnceCell<Option<MassPropertiesSummary>>,
}

impl Mass<'_, '_> {
    /// 公開した値（[`PUBLISHED_VALUES`]）。
    fn value(&self, c: &ComputedValue, reason: &str, m: &mut MissingInputs) -> Option<ToolValue> {
        let published = PUBLISHED_VALUES
            .iter()
            .find(|v| v.analysis == c.analysis && v.value == c.value);
        let summary = self
            .summary
            .get_or_init(|| mass_geometry::summary(self.ctx, m));
        let s = summary.as_ref()?;
        let vector = |v: sat_astro::math::Vec3| json!([v.x, v.y, v.z]);
        let value = match c.value.as_str() {
            "total_mass" => json!(s.total_mass.value()),
            "center_of_mass" => vector(s.center_of_mass),
            "inertia" => json!(s.inertia.m),
            "principal_moments" => vector(s.principal_moments),
            _ => Value::Null,
        };
        let known = published.filter(|_| !value.is_null());
        if known.is_none() {
            let what = format!("{reason}: `{}` offers no value `{}`", c.analysis, c.value);
            m.push(Target::any_part("mass"), what);
        }
        Some(ToolValue::Quantity {
            value,
            dimension: known?.dimension.to_owned(),
        })
    }

    /// 質量特性を計算したなら、質量が書かれていなくて数えなかった部品。
    fn uncounted(&self) -> Vec<String> {
        if !matches!(self.summary.get(), Some(Some(_))) {
            return Vec::new();
        }
        let parts = self.ctx.parts();
        parts
            .filter(|p| p.value("mass").is_none() && !p.is_written("mass"))
            .map(|p| p.id.clone())
            .collect()
    }
}

/// 設計のパス `text` の値。
fn written(
    ctx: &Context<'_>,
    text: &str,
    reason: &str,
    m: &mut MissingInputs,
) -> Option<ToolValue> {
    let path = match parse(text) {
        Ok(path) => path,
        Err(e) => {
            m.push(Target::Project, format!("{reason}: {e}"));
            return None;
        }
    };
    let part_id = match &path {
        ParamPath::Setting(setting) => return settings::value(ctx, setting, reason, m),
        ParamPath::Attr { part, .. } | ParamPath::Field { part, .. } => part,
    };
    let Some(part) = ctx.part(part_id) else {
        let why = format!("{reason} (there is no part `{part_id}`)");
        m.push(path, why);
        return None;
    };
    let value = match &path {
        ParamPath::Attr { attr, state, .. } => attribute(ctx, part, attr, state.as_deref()),
        ParamPath::Field { field, .. } => part_field(ctx, part, field),
        ParamPath::Setting(_) => None,
    };
    usable(value, path, reason, m)
}

/// 値があり、有限の数だけなら返す。無ければ、対象を名指しして不足入力に記録する（無限大は JSON に書けない）。
fn usable(
    value: Option<ToolValue>,
    target: impl Into<Target>,
    reason: &str,
    m: &mut MissingInputs,
) -> Option<ToolValue> {
    match value {
        Some(v) if v.is_finite() => return Some(v),
        Some(_) => m.push(
            target,
            format!("{reason} (the value is not a finite number)"),
        ),
        None => m.push(target, reason),
    }
    None
}

impl ToolValue {
    /// SI の数・配列に次元を付ける。次元が無ければ無次元。
    fn quantity(value: Value, dimension: Option<String>) -> Self {
        Self::Quantity {
            value,
            dimension: dimension.unwrap_or_else(|| DIMENSIONLESS.to_owned()),
        }
    }

    /// JSON に書けない数（NaN・無限大。`json!` では null になる）を含まないか。
    fn is_finite(&self) -> bool {
        fn no_null(v: &Value) -> bool {
            match v {
                Value::Null => false,
                Value::Array(items) => items.iter().all(no_null),
                Value::Object(map) => map.values().all(no_null),
                _ => true,
            }
        }
        match self {
            Self::Quantity { value, .. } | Self::Plain(value) => no_null(value),
            Self::Curve { at, values, .. } => at.iter().chain(values).all(|v| v.is_finite()),
        }
    }
}

/// 部品の属性の値（スカラーと状態ごとの値は、ケースの `side` が指す側）。
fn attribute(
    ctx: &Context<'_>,
    part: &ResolvedPart,
    attr: &str,
    state: Option<&str>,
) -> Option<ToolValue> {
    let value = ctx.attr(part, attr)?;
    let def = ctx.design.attribute(attr)?;
    // 量が 1 つに決まらない属性は検査（`tool.dimension`）が止めている
    let dimension = def.quantity_name().ok()?;
    let quantity = |v: Value| Some(ToolValue::quantity(v, dimension.clone()));
    if let Some(state) = state {
        return quantity(json!(ctx.read(&value.at_state(state)?)));
    }
    match value {
        SiValue::Scalar(s) => quantity(json!(ctx.read(s))),
        SiValue::Vec3(v) => quantity(json!(v)),
        SiValue::Quat(q) => quantity(json!(q)),
        SiValue::Tensor3(t) => quantity(json!(t)),
        SiValue::Range { min, max } => quantity(json!({ "min": min, "max": max })),
        SiValue::Curve { at, values } => Some(ToolValue::Curve {
            at: at.clone(),
            at_dimension: def.at_dimension.clone().unwrap_or(DIMENSIONLESS.to_owned()),
            values: values.clone(),
            dimension: dimension.unwrap_or(DIMENSIONLESS.to_owned()),
        }),
        SiValue::Enum(text) | SiValue::Text(text) | SiValue::Table(text) => {
            Some(ToolValue::Plain(json!(text)))
        }
        SiValue::Bool(b) => Some(ToolValue::Plain(json!(b))),
        // 1 つの値でないもの（検査が `tool.input` で止めている）
        SiValue::ByState(_) | SiValue::Nozzles(_) => None,
    }
}

/// 部品のフィールドの値（カタログ品から継ぐ名前・種別・成熟度は、解決した後の値）。
fn part_field(ctx: &Context<'_>, part: &ResolvedPart, field: &str) -> Option<ToolValue> {
    let resolved = match field {
        "label" => json!(part.label),
        "kind" => json!(part.kind),
        "maturity" => json!(part.maturity),
        "count" => json!(part.count),
        _ => {
            let authored = ctx.design.parts.get(part.id.as_str())?;
            let field = PartField::of(authored, field.parse().ok()?);
            serde_json::to_value(field).ok()?.get("value")?.clone()
        }
    };
    (!resolved.is_null()).then_some(ToolValue::Plain(resolved))
}
