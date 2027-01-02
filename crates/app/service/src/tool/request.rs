//! 解析のコードに渡す JSON。

use super::{PROTOCOL, UnitEntry, unit_table};
use fune_model::design::UncertaintySide;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// 渡す JSON 全体。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Request {
    pub protocol: &'static str,
    /// 解析の ID（`tools.<ID>`）
    pub tool: String,
    pub context: RequestContext,
    /// `[inputs]` の名前 → 値
    pub inputs: BTreeMap<String, InputValue>,
    pub units: BTreeMap<String, UnitEntry>,
}

/// どの条件での値か。
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RequestContext {
    pub case: Option<String>,
    pub configuration: Option<String>,
    /// 不確かさの幅のどちらの側の値か（値は選んだ 1 つだけを渡す）
    pub side: Option<UncertaintySide>,
}

/// 入力 1 つの値。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum InputValue {
    Quantity(InputQuantity),
    /// 1 変数の関数（引数は増える順）
    Curve {
        at: InputQuantity,
        values: InputQuantity,
    },
    /// 単位を持たない値（文字列・真偽値・員数などの整数）
    Plain(Value),
}

/// 単位の付いた値。`value` は数か、数の配列か、`{ "min", "max" }` で、どれも SI。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InputQuantity {
    pub value: Value,
    /// SI の単位（無次元は空文字列）
    pub unit: String,
    /// 量の名前（名前の無い次元は単位式）
    pub dimension: String,
    /// この量の単位には使えない記号（次元が同じ別の量の単位）
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reject: Vec<&'static str>,
}

impl InputQuantity {
    /// SI の値 `value` に、量 `dimension`（次元名か単位式）の単位を付ける。`dimension` が読めなければエラー。
    pub fn si(value: Value, dimension: &str) -> Result<Self, sat_units::UnitError> {
        Ok(Self {
            value,
            unit: sat_units::si_unit_of(dimension)?,
            dimension: dimension.to_owned(),
            reject: sat_units::excluded_symbols(dimension).to_vec(),
        })
    }
}

impl Request {
    pub fn new(
        tool: String,
        context: RequestContext,
        inputs: BTreeMap<String, InputValue>,
    ) -> Self {
        Self {
            protocol: PROTOCOL,
            tool,
            context,
            inputs,
            units: unit_table(),
        }
    }
}
