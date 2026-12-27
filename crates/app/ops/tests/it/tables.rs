//! 状態の表の Op（fixtures/demo-6u に対して計画だけを立てる）。

use crate::serde_roundtrip::samples::table;
use fune_ops::{Op, OpError, plan};
use fune_store::load;
use std::path::PathBuf;

/// 読めない行を持つ本文は、適用後の検査で拒む（使えない表を書かない）。
#[test]
fn unreadable_rows_are_rejected() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let snap = load(&root).unwrap();
    let mut op = table();
    let p = plan(&snap, std::slice::from_ref(&op)).unwrap();
    let paths: Vec<&str> = p.changes.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, ["tables/PROBE.csv", "tables/PROBE.toml"]);
    if let Op::ImportTable { data, .. } = &mut op {
        *data = data.replace("6985", "far");
    }
    let Err(OpError::Rejected { diagnostics }) = plan(&snap, &[op]) else {
        panic!("a table with an unreadable row was accepted");
    };
    assert_eq!(diagnostics[0].code, "table.syntax");
    assert_eq!(diagnostics[0].line, Some(3));
}
