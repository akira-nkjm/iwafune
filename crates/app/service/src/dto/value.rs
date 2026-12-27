//! 値の表示用の型（部品の値・カタログ品の値・設定の値で共有する）。

use super::QuantityView;
use fune_model::resolve::{Evidence, Origin};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// 解決済みの値 1 つ。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct ValueView {
    pub attr: String,
    pub value: ValueData,
    /// 表示文字列（例: `"620 g"`、`"on 1.2 W / idle 0.3 W"`）。未設定（`value` が `unset`）なら null で、文言は CLI と Web が作る
    pub display: Option<String>,
    /// 欄に入れて直すための、`fune set` と同じ書き方の文字列（ベクトルとノズルだけ。
    /// 座標系を書いた値のように、文字列にすると中身が落ちるものは省く = 欄では直せない）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub input_text: Option<String>,
    pub origin: Origin,
    /// 根拠の強さ
    pub evidence: Evidence,
    /// 出典 ID（`sources/<ID>.toml`）
    pub source: Option<String>,
    pub note: Option<String>,
    /// 値が書かれているファイルと行
    pub file: Option<String>,
    pub line: Option<u32>,
}

/// 状態ごとの値に書かれた下限と上限（`ValueData::ByState`）。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct StateBounds {
    pub min: Option<QuantityView>,
    pub max: Option<QuantityView>,
}

/// ノズル 1 本（どの欄も `fune set` と同じ書き方の文字列。書かれていない欄は null）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct NozzleView {
    pub name: String,
    /// 噴射の向き（`"0 0 -1"`。推力の逆）
    pub exhaust: String,
    /// 位置（`"20 0 -50 mm"`）
    pub position: Option<String>,
    /// 広がりの半角（`"20 deg"`）
    pub half_angle: Option<String>,
}

/// 値の中身（型ごと）。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ValueData {
    Unset,
    Scalar {
        nominal: QuantityView,
        min: Option<QuantityView>,
        max: Option<QuantityView>,
    },
    ByState {
        /// 状態 → 値
        states: BTreeMap<String, QuantityView>,
        /// 状態 → 書かれた下限と上限（どちらかが書かれた状態だけ。どの状態にも無ければ省く）
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        bounds: Option<BTreeMap<String, StateBounds>>,
        /// 一覧の表に出す代表の状態（`on` があれば `on`、無ければ値が最大の状態。状態が無ければ省く）
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        representative: Option<String>,
    },
    Vector {
        x: f64,
        y: f64,
        z: f64,
        unit: String,
        /// SI 値 `[x, y, z]`
        si: [f64; 3],
        frame: Option<String>,
    },
    Quat {
        w: f64,
        x: f64,
        y: f64,
        z: f64,
    },
    Tensor {
        m: [[f64; 3]; 3],
        unit: String,
    },
    Range {
        min: QuantityView,
        max: QuantityView,
    },
    /// 1 変数の関数（引数と値は書かれた単位のまま。SI 値は `si_at`・`si_values`）
    Curve {
        at: Vec<f64>,
        at_unit: String,
        values: Vec<f64>,
        unit: String,
        /// SI の引数と値（同じ並び）
        si_at: Vec<f64>,
        si_values: Vec<f64>,
    },
    /// 名前つきのノズル（名前の順）
    Nozzles {
        nozzles: Vec<NozzleView>,
    },
    Enum {
        value: String,
    },
    Bool {
        value: bool,
    },
    Text {
        value: String,
    },
    Table {
        id: String,
    },
}
