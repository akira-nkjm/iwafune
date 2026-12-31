//! 追加の解析の設定ファイル（`tools/<ID>/tool.toml`。docs/model.md §7.14）: 動かすコード・入力・出力の宣言。
//!
//! ここは書かれたままの値と、入力が指す名前（部品・属性・地上局・回線）の読み書きだけを持つ。検査は `check::tools`、
//! 入力の値を集めるのは fune-projection の `tool_inputs`、コードを動かすのは fune-service の `tool`。

use super::Referent;
use crate::id::Id;
use crate::path::{ParamPath, SettingPath, SettingScope, parse};
use crate::value::Quantity;
use serde::de::value::MapAccessDeserializer;
use serde::de::{self, Deserializer, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use ts_rs::TS;

/// 解析の ID の、追加の解析であることを示す頭（組み込みの解析の ID には無い）。
pub const TOOL_PREFIX: &str = "tools.";

/// 追加の解析 1 つ。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    /// フォルダの名前（解析の ID は `tools.<ID>`）
    #[serde(default)]
    pub id: Id<Tool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Python のコード（このフォルダからの相対パス。uv で動かす）。`bin` とどちらか 1 つ
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    /// 実行ファイル（このフォルダからの相対パス）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bin: Option<String>,
    /// 時間制限
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<Quantity>,
    /// 入力の名前 → 何を渡すか
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, ToolInput>,
    /// 出力の名前 → 宣言（宣言した値だけが、単位の検査と要求の判定の対象になる）
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub outputs: BTreeMap<String, ToolOutput>,
}

/// 入力 1 つ。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(untagged)]
pub enum ToolInput {
    /// 設計の値のパス（`"CAM.mass"`・`"conditions.orbit.altitude"`）
    Path(String),
    /// iwafune が計算した値（`{ analysis = "structure.mass_properties", value = "total_mass" }`）
    Computed(ComputedValue),
}

/// 解析の公開した値への参照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ComputedValue {
    pub analysis: String,
    pub value: String,
}

/// 出力 1 つの宣言。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ToolOutput {
    /// 次元名（`Mass`・`Dimensionless` など）
    pub dimension: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// 追加の解析が入力にできる、組み込みの解析の値。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublishedValue {
    pub analysis: &'static str,
    pub value: &'static str,
    pub dimension: &'static str,
}

const fn mass_property(value: &'static str, dimension: &'static str) -> PublishedValue {
    PublishedValue {
        analysis: "structure.mass_properties",
        value,
        dimension,
    }
}

/// 公開する値の表。**追加の解析が引ける計算値はここだけに書く。** 重心と慣性は機体座標系で、慣性は重心まわり。
/// 解析の出力に同じ名前の値があることは、fune-projection のテストが確かめる。
pub const PUBLISHED_VALUES: &[PublishedValue] = &[
    mass_property("total_mass", "Mass"),
    mass_property("center_of_mass", "Length"),
    mass_property("inertia", "MomentOfInertia"),
    mass_property("principal_moments", "MomentOfInertia"),
];

impl ToolInput {
    /// 入力のパスが `to` を名指しているか（部品・属性・地上局・回線だけ。ほかの種類は false）。
    pub fn names(&self, to: Referent<'_>) -> bool {
        let id = match to {
            Referent::Part(id)
            | Referent::Attribute(id)
            | Referent::Station(id)
            | Referent::Link(id) => id,
            _ => return false,
        };
        self.renamed(to, id).is_some()
    }

    /// `from` を名指す入力を、`to` を名指すものに替えたもの（名指していなければ None）。
    pub fn renamed(&self, from: Referent<'_>, to: &str) -> Option<ToolInput> {
        let ToolInput::Path(text) = self else {
            return None;
        };
        let mut path = parse(text).ok()?;
        let slot = match (&mut path, from) {
            (ParamPath::Attr { part, .. } | ParamPath::Field { part, .. }, Referent::Part(id)) => {
                (part.as_str() == id).then_some(part)
            }
            (ParamPath::Attr { attr, .. }, Referent::Attribute(id)) => {
                (attr.as_str() == id).then_some(attr)
            }
            (ParamPath::Setting(path), Referent::Station(id)) => {
                segment_after(path, SettingScope::Conditions, &["ground"], id)
            }
            (ParamPath::Setting(path), Referent::Link(id)) => {
                segment_after(path, SettingScope::Analysis, &["comm", "link"], id)
            }
            _ => None,
        }?;
        *slot = to.to_owned();
        Some(ToolInput::Path(path.to_string()))
    }
}

/// 設定のパスが `<scope>.<head>.<id>` で始まるとき、`<id>` の区切り。
fn segment_after<'a>(
    path: &'a mut SettingPath,
    scope: SettingScope,
    head: &[&str],
    id: &str,
) -> Option<&'a mut String> {
    let starts = path.scope == scope
        && path.segments.len() > head.len()
        && path.segments.iter().zip(head).all(|(s, h)| s == h);
    path.segments
        .get_mut(head.len())
        .filter(|s| starts && s.as_str() == id)
}

impl<'de> Deserialize<'de> for ToolInput {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct InputVisitor;
        impl<'de> Visitor<'de> for InputVisitor {
            type Value = ToolInput;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(
                    "a path such as \"CAM.mass\", or { analysis = \"…\", value = \"…\" } for a computed value",
                )
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<ToolInput, E> {
                Ok(ToolInput::Path(text.to_owned()))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<ToolInput, A::Error> {
                ComputedValue::deserialize(MapAccessDeserializer::new(map)).map(ToolInput::Computed)
            }
        }
        deserializer.deserialize_any(InputVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn renamed(path: &str, from: Referent<'_>, to: &str) -> Option<String> {
        match ToolInput::Path(path.into()).renamed(from, to)? {
            ToolInput::Path(p) => Some(p),
            ToolInput::Computed(_) => None,
        }
    }

    /// 名前は、その種類の位置にあるときだけ書き換える（部品と同じ綴りの状態や設定のキーは変えない）。
    #[test]
    fn renames_only_the_segment_that_names_the_entity() {
        let cases = [
            ("CAM.mass", Referent::Part("CAM"), Some("NEW.mass")),
            ("CAM.power.on", Referent::Part("CAM"), Some("NEW.power.on")),
            ("CAM.label", Referent::Part("CAM"), Some("NEW.label")),
            (
                "CAM.power.CAM",
                Referent::Part("CAM"),
                Some("NEW.power.CAM"),
            ),
            (
                "CAM.power.on",
                Referent::Attribute("power"),
                Some("CAM.NEW.on"),
            ),
            ("CAM.power.on", Referent::Attribute("on"), None),
            (
                "conditions.ground.GS.latitude",
                Referent::Station("GS"),
                Some("conditions.ground.NEW.latitude"),
            ),
            (
                "analysis.comm.link.down.pointing_loss",
                Referent::Link("down"),
                Some("analysis.comm.link.NEW.pointing_loss"),
            ),
            ("conditions.orbit.altitude", Referent::Part("orbit"), None),
            ("CAM.mass", Referent::Station("CAM"), None),
        ];
        for (path, from, want) in cases {
            assert_eq!(renamed(path, from, "NEW").as_deref(), want, "{path}");
            assert_eq!(ToolInput::Path(path.into()).names(from), want.is_some());
        }
    }
}
