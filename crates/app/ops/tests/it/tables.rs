//! 状態の表の Op（fixtures/demo-6u に対して計画だけを立てる）。

use crate::serde_roundtrip::samples::table;
use fune_ops::{Op, OpError, plan};
use fune_store::{Snapshot, load, read::design_of};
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

/// 別の表に元からある同じ誤りは、足す表の誤りを隠さない（名前の変更と一緒に適用しても同じ）。
#[test]
fn the_same_error_in_another_table_does_not_hide_a_new_one() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let snap = load(&root).unwrap();
    let mut op = table();
    if let Op::ImportTable { data, .. } = &mut op {
        *data = data.replace("6985", "NOMINAL");
    }
    let Op::ImportTable { data, .. } = &op else {
        unreachable!("samples::table is an ImportTable");
    };
    let good = plan(&snap, &[table()]).unwrap();
    let mut files = snap.files.clone();
    let toml = good.changes.iter().find(|c| c.path.ends_with(".toml"));
    let toml = toml.and_then(|c| c.after.clone()).unwrap();
    files.insert("tables/OLD.toml".to_owned(), toml);
    files.insert("tables/OLD.csv".to_owned(), data.clone());
    let snap = Snapshot {
        root: snap.root.clone(),
        design: design_of(&files),
        files,
    };
    let rename = Op::RenameMode {
        id: "NOMINAL".into(),
        to: "CRUISE".into(),
    };
    // 元からある誤りは、ほかの編集を妨げない
    plan(&snap, std::slice::from_ref(&rename)).unwrap();
    // 文に出る綴り（`NOMINAL`）と同じ ID を、同じ列で改名して作り直しても、表の誤りは元のまま
    let recreate = serde_json::json!({"op": "create_mode", "id": "NOMINAL", "copy_from": "CRUISE"});
    let recreate: Op = serde_json::from_value(recreate).unwrap();
    plan(&snap, &[rename.clone(), recreate]).unwrap();
    for ops in [vec![op.clone()], vec![rename, op]] {
        let Err(OpError::Rejected { diagnostics }) = plan(&snap, &ops) else {
            panic!("the error of the other table hid the new one");
        };
        let files: Vec<_> = diagnostics.iter().map(|d| d.file.as_deref()).collect();
        assert_eq!(files, [Some("tables/PROBE.csv")]);
    }
}
