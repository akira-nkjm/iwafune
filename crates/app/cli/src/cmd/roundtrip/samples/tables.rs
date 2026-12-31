//! 往復の検査の見本（状態の表の Op）。コマンドは OEM のファイルを開くので、見本のファイルから作る。

use fune_service::dto::{Op, TableImportText};
use fune_service::edit::table_import_op;

pub(in super::super) fn table_ops() -> Vec<Op> {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/probe.oem");
    let base = TableImportText {
        id: "PROBE".into(),
        file: file.into(),
        text: std::fs::read_to_string(file).unwrap(),
        segment: Some(1),
        ..TableImportText::default()
    };
    let replace = TableImportText {
        label: Some("Probe, second run".into()),
        replace: true,
        ..base.clone()
    };
    [base, replace]
        .iter()
        .map(|t| table_import_op(t).unwrap())
        .collect()
}
