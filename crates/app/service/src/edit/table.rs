//! `fune table import` に打った引数 → `ImportTable`（`POST /ops/from_command` の `table_import`）。
//! OEM の読み取りは `sat_astro::oem`、CSV の書き方は `fune_store::write::table`。ここは区間を選び、表の見出しに写すだけ。

use super::text::given;
use crate::dto::TableImportText;
use crate::error::{Result, ServiceError};
use fune_model::design::{CentralBodyKind, DataTable, DataTableType, DataTableUnits, TableFrame};
use fune_ops::Op;
use fune_store::write::table::{TABLE_MAX_ROWS, states_csv};
use sat_astro::oem::{Oem, OemSegment, OemState};
use sat_astro::time::Epoch;

/// 打った引数と OEM の本文 → `ImportTable`。
pub fn table_import_op(t: &TableImportText) -> Result<Op> {
    let refuse = |message: String| ServiceError::InvalidInput(format!("{}: {message}", t.file));
    let oem = Oem::parse(&t.text).map_err(|e| refuse(e.to_string()))?;
    let segment = choose(&oem, t.segment).map_err(refuse)?;
    let central = central(segment).map_err(refuse)?;
    let states = segment.states().map_err(|e| refuse(e.to_string()))?;
    if states.len() > TABLE_MAX_ROWS {
        return Err(refuse(format!(
            "{} states, but a table holds at most {TABLE_MAX_ROWS}; export the file with a longer step",
            states.len()
        )));
    }
    let start = whole_second(states[0].time);
    let label = given(&t.label).or_else(|| segment.object_name());
    let table = DataTable {
        id: t.id.trim().into(),
        label: label.map(str::to_owned),
        table_type: DataTableType::States,
        central,
        frame: TableFrame::Equatorial,
        epoch: Some(start.to_iso()),
        units: DataTableUnits {
            time: Some("s".to_owned()),
            position: "km".to_owned(),
            velocity: "km/s".to_owned(),
        },
        rows: None,
    };
    Ok(Op::ImportTable {
        table,
        data: states_csv(
            &comments(&t.file, &oem, segment),
            states.iter().map(|s| row(s, start)),
        ),
        file: t.file.clone(),
        segment: t.segment,
        replace: t.replace,
    })
}

/// 読む区間。2 つ以上あるのに番号が無ければ、どれかに決めずに一覧を示して断る（区間の間では補間できない）。
fn choose(oem: &Oem, number: Option<u32>) -> std::result::Result<&OemSegment, String> {
    let segments = &oem.segments;
    let index = match number {
        None if segments.len() == 1 => Some(0),
        None => None,
        Some(n) => (n as usize).checked_sub(1),
    };
    if let Some(segment) = index.and_then(|i| segments.get(i)) {
        return Ok(segment);
    }
    let list: Vec<String> = (1..)
        .zip(segments)
        .map(|(n, s)| match s.written_span() {
            Some((from, to)) => format!("{n}: {from} to {to}"),
            None => format!("{n}: no states"),
        })
        .collect();
    let ask = match number {
        None => "Choose one segment with --segment".to_owned(),
        Some(n) => format!("There is no segment {n}"),
    };
    Err(format!(
        "{ask} (the file has {}; {})",
        segments.len(),
        list.join("; ")
    ))
}

/// 原点の天体。重心など、設計で中心天体にできないものは断る。
fn central(segment: &OemSegment) -> std::result::Result<CentralBodyKind, String> {
    let name = segment.center_name().map_err(|e| e.to_string())?;
    name.to_ascii_lowercase().parse().map_err(|_| {
        format!(
            "The origin {name} cannot be imported (only {})",
            CentralBodyKind::NAMES.join(", ")
        )
    })
}

/// 秒未満を切り捨てた時刻（表の `epoch` はミリ秒までしか書けないので、端数は行の時刻に残す）。
fn whole_second(t: Epoch) -> Epoch {
    Epoch {
        j2000_s: t.j2000_s.floor(),
    }
}

/// CSV の行。時刻はマイクロ秒に丸める（`Epoch` の f64 の刻みはおよそ 0.1 µs で、その端数を書かない）。
fn row(s: &OemState, start: Epoch) -> (f64, [f64; 6]) {
    let ([x, y, z], [vx, vy, vz]) = (s.position_km, s.velocity_km_s);
    let elapsed = (s.time.seconds_since(start) * 1e6).round() / 1e6;
    (elapsed, [x, y, z, vx, vy, vz])
}

/// CSV の先頭に残す、元のファイルの説明。
fn comments(file: &str, oem: &Oem, segment: &OemSegment) -> Vec<String> {
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let written = [
        ("object", segment.object_name()),
        ("originator", oem.originator()),
        ("created", oem.creation_date()),
        ("frame", segment.frame().ok()),
        ("time system", segment.time_system().ok()),
    ];
    let details: Vec<String> = written
        .iter()
        .filter_map(|(what, v)| v.map(|v| format!("{what} {v}")))
        .collect();
    vec![
        format!("Imported from {name} (CCSDS OEM)"),
        details.join(", "),
    ]
}
