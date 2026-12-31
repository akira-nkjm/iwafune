//! 部品の関節（1 軸の回転。`[joint]`。docs/model.md §4）。部品は、書かれた姿勢（`[pose]`・形態の姿勢）の上に、
//! 軸まわりの時間で変わる回転を重ねて持てる（太陽電池パドルの駆動機構など）。2 軸は、関節を持つ部品を取付の連鎖で重ねて表す。
//!
//! 角度 θ は、部品の座標系の `axis`（部品の姿勢の原点を通る）まわりの右手系の回転で、`θ = 0` が書かれたままの姿勢
//! （形態が姿勢を置き換えていれば、その姿勢）。`max_rate` があれば、追尾の角度はそれより速くは動かない。電源解析では太陽電池の入射と影が関節に従い、熱解析では外部入熱が関節に従い、
//! センサの視野の解析では関節が動かすセンサの視線が関節に従い、質量特性の見出しは `fixed` の角度に従い、質量特性・干渉・円錐の遮り（噴流・視野・ビーム）では関節の可動範囲を走査します（`check` の情報 `joint.scope`）。

use crate::enum_text::enum_text;
use crate::value::{Quantity, RangeValue, Vector3};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

enum_text! {
    /// 関節の角度を決める則。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
    pub enum JointLaw: "joint law" {
        /// 部品座標の方向 `track` を太陽に向ける（太陽方向は機体座標の時刻ごとの値）
        SunTracking = "sun_tracking",
        /// 部品座標の方向 `track` を、見えている地上局のうち仰角が最も高い局に向ける（見えない間は最後の角度を保つ）
        StationTracking = "station_tracking",
        /// 一定の角度 `angle`（省略は 0）
        Fixed = "fixed",
    }
}

/// 部品の 1 軸の関節。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Joint {
    /// 回転軸（部品の座標系。無次元。長さは問わない）
    pub axis: Vector3,
    pub law: JointLaw,
    /// 太陽か地上局に向ける部品座標の方向（`sun_tracking` と `station_tracking` のとき必須。無次元）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<Vector3>,
    /// 一定の角度（`fixed` のとき。省略は 0。角度の単位）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<Quantity>,
    /// 動ける範囲（`min` ≤ 角度 ≤ `max`。属性の範囲の値と同じ形で、単位は角度。省略は制限なし）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<RangeValue>,
    /// 駆動の角速度の上限（正。角速度の単位。省略は制限なしで、いつも則の角度に追い付く）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_rate: Option<Quantity>,
}

impl JointLaw {
    /// 部品の方向 `track` を相手に向ける則か（一定の角度の則でない）。
    pub fn is_tracking(self) -> bool {
        match self {
            Self::SunTracking | Self::StationTracking => true,
            Self::Fixed => false,
        }
    }
}

impl Joint {
    /// 軸だけを持つ関節（則を指定する）。
    pub fn new(axis: Vector3, law: JointLaw) -> Self {
        Self {
            axis,
            law,
            track: None,
            angle: None,
            range: None,
            max_rate: None,
        }
    }
}

/// 関節の則の上書き（形態とモードの `[joint.<部品>]`）。部品の `[joint]` の `law`・`track`・`angle` をまとめて置き換える
/// （キーごとの合成はしない）。回転軸と動ける範囲と角速度の上限は機構の性質なので、部品のものを使う。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct JointOverride {
    pub law: JointLaw,
    /// 太陽か地上局に向ける部品座標の方向（`sun_tracking` と `station_tracking` のとき必須。無次元）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<Vector3>,
    /// 一定の角度（`fixed` のとき。省略は 0。角度の単位）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<Quantity>,
}

/// 上書きを書く場所。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum JointOverrideSite {
    /// `configurations/<ID>.toml`
    Configuration(String),
    /// `modes/<ID>.toml`
    Mode(String),
}

impl Joint {
    /// 則だけを `over` に置き換えた関節（軸・範囲・角速度の上限は変えない）。
    pub fn with_override(&self, over: &JointOverride) -> Self {
        Self {
            axis: self.axis.clone(),
            law: over.law,
            track: over.track.clone(),
            angle: over.angle.clone(),
            range: self.range.clone(),
            max_rate: self.max_rate.clone(),
        }
    }
}
