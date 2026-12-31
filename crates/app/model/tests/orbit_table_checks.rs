//! 軌道の出どころ `table`（時刻ごとの状態の表）の検査: `table` は、書かれていれば出どころによらず設計にある表を指すこと、
//! 表の軌道に添えたほかの欄と、別の出どころに添えた `table` は `setting.not_applied` の警告になること。
//! 書かれていない `table` は検査の誤りにしない（射影が足りない入力として知らせる）。
use fune_model::design::{
    CentralBodyKind, DataTable, DataTableType, DataTableUnits, OrbitSettings, OrbitSource, Phase,
    TableFrame,
};
use fune_model::{Design, Severity, check};

fn table() -> DataTable {
    DataTable {
        id: "CRUISE".into(),
        label: None,
        table_type: DataTableType::States,
        central: CentralBodyKind::Sun,
        frame: TableFrame::Ecliptic,
        epoch: None,
        units: DataTableUnits {
            time: None,
            position: "au".to_owned(),
            velocity: "km/s".to_owned(),
        },
        rows: None,
    }
}

fn orbit(table: Option<&str>) -> OrbitSettings {
    OrbitSettings {
        source: Some(OrbitSource::Table),
        table: table.map(str::to_owned),
        ..OrbitSettings::default()
    }
}

/// 軌道 `o` を、設計の軌道とフェーズの軌道の両方に書いた設計の診断（コード・重大度・対象）。
fn found(o: OrbitSettings) -> Vec<(String, Severity, String)> {
    let mut d = Design::default();
    d.tables.insert("CRUISE".into(), table());
    let phase = Phase {
        id: "P".into(),
        orbit: Some(o.clone()),
        ..Phase::default()
    };
    d.phases.insert("P".into(), phase);
    d.conditions.orbit = Some(o);
    check(&d)
        .into_iter()
        .filter_map(|x| Some((x.code, x.severity, x.target?.to_string())))
        .filter(|(_, _, target)| target.contains("orbit"))
        .collect()
}

fn both(code: &str, severity: Severity, key: &str) -> Vec<(String, Severity, String)> {
    ["conditions.orbit", "phases.P.orbit"]
        .map(|at| (code.to_owned(), severity, format!("{at}.{key}")))
        .to_vec()
}

fn sorted(mut v: Vec<(String, Severity, String)>) -> Vec<(String, Severity, String)> {
    v.sort_by(|a, b| a.2.cmp(&b.2));
    v
}

#[test]
fn an_existing_or_unwritten_table_is_clean() {
    assert_eq!(found(orbit(Some("CRUISE"))), vec![]);
    assert_eq!(found(orbit(None)), vec![]);
}

#[test]
fn an_unknown_table_is_an_error_beside_any_source() {
    let expected = both("ref.table", Severity::Error, "table");
    assert_eq!(sorted(found(orbit(Some("NONE")))), expected);
    let mut elements = orbit(Some("NONE"));
    elements.source = None;
    assert!(
        sorted(found(elements))
            .iter()
            .filter(|d| d.0 == "ref.table")
            .eq(expected.iter())
    );
}

#[test]
fn keys_that_the_source_does_not_use_are_warned() {
    let mut o = orbit(Some("CRUISE"));
    o.epoch = Some("2030-01-01T00:00:00Z".to_owned());
    assert_eq!(
        sorted(found(o)),
        both("setting.not_applied", Severity::Warning, "epoch")
    );
    for source in OrbitSource::ALL {
        let warned = source.unused_keys().contains(&"table");
        assert_eq!(warned, *source != OrbitSource::Table, "{source:?}");
    }
}
