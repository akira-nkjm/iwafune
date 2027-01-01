//! 「足す」Op は、読めなかった（設計に載らない）既存のファイルを黙って上書きしない（fixtures/demo-6u に対して計画を立てる）。

use fune_ops::{Op, OpError, plan};
use fune_store::{Snapshot, load, read::design_of};
use serde_json::json;
use std::path::PathBuf;

fn snapshot() -> Snapshot {
    load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u")).unwrap()
}

/// `path` に、型が合わず読み込めない内容を置いた設計。
fn with_broken_file(path: &str) -> Snapshot {
    let snap = snapshot();
    let mut files = snap.files.clone();
    files.insert(path.to_string(), "label = 12\norder = \"oops\"\n");
    Snapshot {
        root: snap.root.clone(),
        design: design_of(&files),
        files,
    }
}

#[test]
fn create_ops_refuse_a_file_that_exists_but_could_not_be_read() {
    let ops = [
        (
            "phases/BROKEN.toml",
            json!({"op": "create_phase", "phase": {"id": "BROKEN", "label": "New", "order": 0}}),
        ),
        (
            "maneuvers/BROKEN.toml",
            json!({"op": "create_maneuver", "maneuver": {
                "id": "BROKEN", "category": "insertion", "method": "impulsive",
                "target": {}, "constraints": {}}}),
        ),
        (
            "configurations/BROKEN.toml",
            json!({"op": "create_configuration", "id": "BROKEN"}),
        ),
        (
            "tables/BROKEN.toml",
            json!({"op": "import_table", "table": {
                "id": "BROKEN", "type": "states", "central": "earth", "frame": "equatorial",
                "units": {"position": "km", "velocity": "km/s"}}, "data": "", "file": "x.oem"}),
        ),
        (
            "tables/BROKEN.csv",
            json!({"op": "import_table", "table": {
                "id": "BROKEN", "type": "states", "central": "earth", "frame": "equatorial",
                "units": {"position": "km", "velocity": "km/s"}}, "data": "", "file": "x.oem"}),
        ),
        (
            "requirements/BROKEN.toml",
            json!({"op": "create_requirement", "requirement": {
                "id": "BROKEN", "statement": "x", "quantity": "Mass",
                "constraint": {"kind": "at_most"}}}),
        ),
    ];
    for (path, op) in ops {
        let snap = with_broken_file(path);
        let op: Op = serde_json::from_value(op).unwrap();
        let result = plan(&snap, &[op]);
        assert!(
            matches!(result, Err(OpError::AlreadyExists { .. })),
            "{path}: {:?}",
            result.map(|p| p.changes)
        );
    }
}

/// 自分を `after` に持つマヌーバ（手編集で循環ができた設計）を消しても、消したマヌーバが書き直されて残らない。
#[test]
fn removing_a_maneuver_that_is_its_own_after_deletes_it() {
    let snap = snapshot();
    let mut files = snap.files.clone();
    let text = files.get("maneuvers/DEORBIT.toml").unwrap().to_string();
    files.insert(
        "maneuvers/DEORBIT.toml",
        text.replace("after    = \"RAISE\"", "after    = \"DEORBIT\""),
    );
    let snap = Snapshot {
        root: snap.root.clone(),
        design: design_of(&files),
        files,
    };
    let p = plan(
        &snap,
        &[Op::RemoveManeuver {
            id: "DEORBIT".into(),
        }],
    )
    .unwrap();
    assert!(!p.design.maneuvers.contains_key("DEORBIT"));
}
