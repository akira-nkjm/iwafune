//! ノズルの値（1 部品に名前つきで何本でも。属性 `nozzles`）: 書かれた形・SI への換算・名前の検査（文字列との往復は [`super::text`]）。
//!
//! 1 本は、噴射の向き（`exhaust`。**排気が出る向き**で、機体が受ける力の向き `direction` の逆）と、任意の位置・広がりの半角。
//! 位置は長さ、半角は角度と決まっているので、次元は属性定義ではなくここで確かめる（違えば [`si_nozzles`] が誤りを返す）。

use super::units::expect_dimension;
use super::{Quantity, ValueError, Vector3};
use crate::id::validate_local_name;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// ノズルの欄の名前（ファイルのキーと、打つ文字列の語。綴りはここだけ）。
pub const EXHAUST: &str = "exhaust";
pub const POSITION: &str = "position";
pub const HALF_ANGLE: &str = "half_angle";

/// ノズルの名前に使えない語（ファイルでは、属性全体の出典 `from` と同じ表に並ぶ）。
pub const RESERVED_NAME: &str = "from";

/// 書かれたままのノズル 1 本（部品座標）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(rename = "NozzleValue")]
pub struct Nozzle {
    /// 排気が出る向き（単位ベクトル。推力の向き `direction` の逆）
    pub exhaust: Vector3,
    /// 噴射口の位置（無ければ、部品の `cone_apex`、それも無ければ噴射の向きが部品の箱から出る点）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub position: Option<Vector3>,
    /// 噴流の広がりの半角（無ければ部品の `plume_half_angle`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub half_angle: Option<Quantity>,
}

/// SI に直したノズル 1 本（位置は m、半角は rad）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
pub struct SiNozzle {
    pub exhaust: [f64; 3],
    pub position: Option<[f64; 3]>,
    pub half_angle: Option<f64>,
}

/// ベクトルを、次元を確かめて SI に直す。
fn si_vector(v: &Vector3, dimension: &str) -> Result<[f64; 3], ValueError> {
    let unit = expect_dimension(v.unit.as_deref().unwrap_or(""), dimension)?;
    Ok([v.x, v.y, v.z].map(|c| unit.to_si(c)))
}

/// 有限の数だけか（TOML には `nan`・`inf` を書ける）。
fn check_finite(name: &str, field: &str, values: &[f64]) -> Result<(), ValueError> {
    if values.iter().all(|v| v.is_finite()) {
        return Ok(());
    }
    Err(ValueError::Syntax(format!(
        "{name}: {field} (every number must be finite)"
    )))
}

/// 書かれたノズル → SI。単位が読めない・次元が違う・有限でない数があれば誤り。
pub fn si_nozzles(
    nozzles: &BTreeMap<String, Nozzle>,
) -> Result<BTreeMap<String, SiNozzle>, ValueError> {
    nozzles
        .iter()
        .map(|(name, n)| {
            let si = SiNozzle {
                exhaust: si_vector(&n.exhaust, "Dimensionless")?,
                position: n
                    .position
                    .as_ref()
                    .map(|p| si_vector(p, "Length"))
                    .transpose()?,
                half_angle: n
                    .half_angle
                    .as_ref()
                    .map(|q| q.si_as("Angle"))
                    .transpose()?,
            };
            check_finite(name, EXHAUST, &si.exhaust)?;
            check_finite(name, POSITION, si.position.as_ref().map_or(&[], |p| p))?;
            check_finite(name, HALF_ANGLE, si.half_angle.as_slice())?;
            Ok((name.clone(), si))
        })
        .collect()
}

/// ノズルの名前の問題（局所的な名前の規則と、予約語）。
pub fn name_problem(name: &str) -> Option<String> {
    if name == RESERVED_NAME {
        return Some(format!(
            "`{RESERVED_NAME}` cannot be the name of a nozzle (it holds the source of the value)"
        ));
    }
    validate_local_name(name).err().map(|e| e.to_string())
}
