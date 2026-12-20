//! 節点の部品（`ThermalNodePart`）の読み込み。温度範囲は部品の直下に平らに書く（`flatten`）ので、
//! 部品の `deny_unknown_fields` は効かない（`operatin` のような誤記が範囲なしとして通ってしまう）。
//! ここで、平らに書いた欄の残りに未知のキーがあれば拒否する。

use super::ThermalNodePart;
use crate::thermal::range::ThermalRanges;
use sat_units::typed::{Mass, Qty, SpecificHeatCapacity};
use serde::Deserialize;
use serde::de::{self, Deserializer, MapAccess, Visitor};
use std::fmt;

/// 平らに書いた欄の残り。キーが 1 つでもあれば未知の欄として拒否する。
struct NoOtherFields;

impl<'de> Deserialize<'de> for NoOtherFields {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = NoOtherFields;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("no other fields")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                match map.next_key::<String>()? {
                    Some(key) => Err(de::Error::custom(format!("unknown field `{key}`"))),
                    None => Ok(NoOtherFields),
                }
            }
        }
        d.deserialize_map(V)
    }
}

/// `ThermalNodePart` の読み込み用の形（欄は `ThermalNodePart` と同じ。往復のテストで揃いを確かめる）。
#[derive(Deserialize)]
struct ThermalNodePartInput {
    id: String,
    mass: Qty<Mass>,
    #[serde(default = "crate::spec::default_count")]
    count: u32,
    specific_heat: Qty<SpecificHeatCapacity>,
    #[serde(default, flatten)]
    ranges: ThermalRanges,
    #[serde(default)]
    redundancy: crate::modes::Redundancy,
    #[serde(default)]
    states: Vec<String>,
    #[serde(flatten)]
    _no_other_fields: NoOtherFields,
}

impl<'de> Deserialize<'de> for ThermalNodePart {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let i = ThermalNodePartInput::deserialize(d)?;
        Ok(ThermalNodePart {
            id: i.id,
            mass: i.mass,
            count: i.count,
            specific_heat: i.specific_heat,
            ranges: i.ranges,
            redundancy: i.redundancy,
            states: i.states,
        })
    }
}
