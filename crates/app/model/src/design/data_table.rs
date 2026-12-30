//! 表のデータ（`tables/<ID>.toml` と `tables/<ID>.csv`。docs/model.md §7.13）。
//!
//! TOML が列の単位・座標系・中心天体を持ち、CSV が数値を持つ。いま読む表は時刻ごとの状態（`type = "states"`）だけ。
//! ここは書かれたままの値で、時刻の解釈・単位の換算・行の検査は射影（`fune_projection::orbit_table`）が行う。

use super::conditions::CentralBodyKind;
use crate::enum_text::enum_text;
use crate::id::Id;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

enum_text! {
    /// 表の種類。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
    pub enum DataTableType: "table type" {
        /// 時刻ごとの位置と速度
        States = "states",
    }
}

enum_text! {
    /// 位置と速度の向きの座標系（どちらも J2000 の慣性系。原点は `central`）。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
    pub enum TableFrame: "table frame" {
        /// J2000 平均赤道（EME2000。`source = "state"` の軌道と同じ）
        Equatorial = "equatorial",
        /// J2000 平均黄道
        Ecliptic = "ecliptic",
    }
}

/// 列の単位。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct DataTableUnits {
    /// 時刻の列の単位（`epoch` からの経過）。書かなければ、時刻の列は ISO 8601 の日時（UTC）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    /// `x`・`y`・`z` の単位
    pub position: String,
    /// `vx`・`vy`・`vz` の単位
    pub velocity: String,
}

/// 時刻ごとの状態の表。座標系・中心天体・単位は、書き忘れると黙って違う軌道になるので既定を持たない。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct DataTable {
    #[serde(default)]
    pub id: Id<DataTable>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(rename = "type")]
    pub table_type: DataTableType,
    /// 位置・速度の原点の天体
    pub central: CentralBodyKind,
    pub frame: TableFrame,
    /// 時刻 0 の日時（ISO 8601、UTC）。時刻の列に単位があるときだけ書く
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch: Option<String>,
    pub units: DataTableUnits,
    /// CSV の行（読めなければ `None`。理由は `load_diagnostics`）。大きいので API には出さない
    #[serde(skip)]
    #[ts(skip)]
    pub rows: Option<Arc<Vec<DataTableRow>>>,
}

/// CSV の 1 行（書かれたままの単位）。
#[derive(Debug, Clone, PartialEq)]
pub struct DataTableRow {
    /// ファイルの行番号（1 から）
    pub line: u32,
    pub time: TableTime,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
}

/// 時刻の列の値。
#[derive(Debug, Clone, PartialEq)]
pub enum TableTime {
    /// `epoch` からの経過（単位は [`DataTableUnits::time`]）
    Elapsed(f64),
    /// 日時の文字列
    Date(String),
}

impl DataTable {
    /// 数値のファイルの相対パス（`tables/<ID>.csv`）。
    pub fn data_file(id: &str) -> String {
        format!("tables/{id}.csv")
    }
}
