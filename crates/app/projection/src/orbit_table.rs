//! 時刻ごとの状態の表（`tables/<ID>`）を、sat-astro の表（[`StateTable`]）にする。**時刻の解釈・単位の換算・座標系の回転はここだけ**。
//! 同じ組み立てを `fune check` も使い（[`check`]）、使えない表をファイルと行で知らせる。

use crate::context::central_body;
use crate::quantity::si;
use fune_model::design::{DataTable, DataTableRow, EntityKey, Loc, TableFrame, TableTime};
use fune_model::value::Quantity;
use fune_model::{Design, Diagnostic};
use sat_astro::ephem::{CentralBody, ecliptic_j2000_to_eci};
use sat_astro::math::Vec3;
use sat_astro::orbit::{OrbitState, StateTable};
use sat_astro::time::Epoch;
use sat_units::typed::{Dimension, Length, Time, Velocity};

/// 隣り合う行の位置の差と、速度から求めた移動の差の割合がこれを超えたら知らせる。円軌道では 1 周 6 行ほどに当たり、
/// それより細かい表で超えるのは、速度の単位か列の誤り。
const MAX_VELOCITY_MISMATCH: f64 = 0.1;

/// 使える表（時刻は `time_zero` からの秒、向きは ECI、SI 単位）。
#[derive(Debug, Clone)]
pub struct BuiltTable {
    pub time_zero: Epoch,
    pub central: CentralBody,
    pub table: StateTable,
}

/// 表を使えない理由と場所。
#[derive(Debug, Clone, PartialEq)]
pub struct TableProblem {
    pub at: TablePlace,
    pub message: String,
}

/// 誤りの場所: TOML のキーか、CSV の行。
#[derive(Debug, Clone, PartialEq)]
pub enum TablePlace {
    Key(Vec<&'static str>),
    Line(Option<u32>),
}

fn key(keys: &[&'static str], message: impl Into<String>) -> TableProblem {
    TableProblem {
        at: TablePlace::Key(keys.to_vec()),
        message: message.into(),
    }
}

/// 表を組み立てる。CSV を読めていない表（`rows` が無い）は `Ok(None)`（理由は読み込みの診断にある）。
pub fn build(table: &DataTable) -> Result<Option<BuiltTable>, TableProblem> {
    let time_zero = time_zero(table)?;
    let position = scale::<Length>(&table.units.position, "position")?;
    let velocity = scale::<Velocity>(&table.units.velocity, "velocity")?;
    let time = match &table.units.time {
        Some(unit) => scale::<Time>(unit, "time")?,
        None => 1.0,
    };
    let Some(rows) = &table.rows else {
        return Ok(None);
    };
    let line = |row: Option<&DataTableRow>, message: String| TableProblem {
        at: TablePlace::Line(row.map(|r| r.line)),
        message,
    };
    // 日時の表は、最初の行の日時を時刻 0 にする
    let mut zero = time_zero;
    let mut times = Vec::with_capacity(rows.len());
    for row in rows.iter() {
        times.push(match &row.time {
            TableTime::Elapsed(t) => t * time,
            TableTime::Date(text) => {
                let at = Epoch::parse(text).map_err(|e| line(Some(row), e.to_string()))?;
                at.seconds_since(*zero.get_or_insert(at))
            }
        });
    }
    let to_eci = |v: [f64; 3], scale: f64| {
        let v = Vec3::new(v[0], v[1], v[2]) * scale;
        match table.frame {
            TableFrame::Equatorial => v,
            TableFrame::Ecliptic => ecliptic_j2000_to_eci(v),
        }
    };
    let states = rows
        .iter()
        .map(|r| OrbitState {
            r_eci: to_eci(r.position, position),
            v_eci: to_eci(r.velocity, velocity),
        })
        .collect();
    let built = StateTable::new(times, states)
        .map_err(|e| line(e.row.and_then(|i| rows.get(i)), e.to_string()))?;
    Ok(zero.map(|time_zero| BuiltTable {
        time_zero,
        central: central_body(table.central),
        table: built,
    }))
}

/// 時刻 0 の日時。経過で書く表だけが `epoch` を持つ（日時で書く表は `None`）。
fn time_zero(table: &DataTable) -> Result<Option<Epoch>, TableProblem> {
    match (&table.epoch, &table.units.time) {
        (Some(text), Some(_)) => Epoch::parse(text)
            .map(Some)
            .map_err(|e| key(&["epoch"], e.to_string())),
        (None, Some(_)) => Err(key(
            &["units", "time"],
            "A table whose times have a unit needs `epoch` (the date of time 0)",
        )),
        (Some(_), None) => Err(key(
            &["epoch"],
            "`epoch` is only for times with a unit (`units.time`); without it the time column holds dates",
        )),
        (None, None) => Ok(None),
    }
}

/// 単位 → SI への倍率（次元を検査する）。
fn scale<D: Dimension>(unit: &str, name: &'static str) -> Result<f64, TableProblem> {
    si::<D>(&Quantity::new(1.0, unit))
        .map(|q| q.value())
        .map_err(|e| key(&["units", name], e))
}

/// 設計の表の検査（`fune check`）: 使えない表は error（`table.unusable`）、行の間隔が粗すぎるか速度が位置の変化と
/// 合わない表は warning（`table.velocity_mismatch`）。
pub fn check(design: &Design) -> Vec<Diagnostic> {
    design
        .tables
        .iter()
        .filter_map(|(id, table)| {
            let in_data = |line| {
                Some(Loc {
                    file: DataTable::data_file(id.as_str()),
                    line,
                    column: None,
                })
            };
            match build(table) {
                Err(problem) => {
                    let at = match &problem.at {
                        TablePlace::Line(line) => in_data(*line),
                        TablePlace::Key(keys) => design
                            .source_map
                            .locate(&EntityKey::Table(id.to_string()), keys),
                    };
                    Some(Diagnostic::error("table.unusable", problem.message).at(at))
                }
                Ok(Some(built)) => {
                    let (row, mismatch) = built.table.velocity_mismatch();
                    (mismatch > MAX_VELOCITY_MISMATCH).then(|| {
                        let line = table.rows.as_ref().and_then(|r| r.get(row)).map(|r| r.line);
                        Diagnostic::warning(
                            "table.velocity_mismatch",
                            format!(
                                "Between this row and the one before, the change of position differs from what the velocities give by {mismatch:.2} of the distance moved (limit {MAX_VELOCITY_MISMATCH}); check the units and columns of the velocity, or give rows at shorter intervals"
                            ),
                        )
                        .at(in_data(line))
                    })
                }
                Ok(None) => None,
            }
        })
        .collect()
}
