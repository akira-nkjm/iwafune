//! パリティテスト: グループへの部品の出し入れを CLI（`fune part mv|add` の `aocs/NAV`）と
//! HTTP（`POST /api/v1/ops` の構造の Op）で行い、結果のファイルがバイト単位で一致することを確かめる。

use crate::common;

use common::{
    assert_same_files, demo_copy, fune, post_json, post_json_response, run_cli, snapshot_files,
};
use serde_json::{Value, json};

struct Step {
    name: &'static str,
    cli: &'static [&'static str],
    ops: Value,
}

fn steps() -> Vec<Step> {
    let into = |id: &str| json!({ "op": "move_part", "id": id, "to": "NAV", "under": ["aocs"] });
    vec![
        Step {
            name: "group first",
            cli: &["part", "mv", "GPS", "aocs/NAV"],
            ops: json!([into("GPS")]),
        },
        Step {
            name: "group second (existing group by path)",
            cli: &["part", "mv", "STT", "aocs/NAV"],
            ops: json!([into("STT")]),
        },
        Step {
            name: "add into the group",
            cli: &[
                "part",
                "add",
                "RW_W",
                "--kind",
                "reaction_wheel",
                "--group",
                "aocs/NAV",
            ],
            ops: json!([{ "op": "create_part", "id": "RW_W", "group": "NAV",
                "group_under": ["aocs"], "kind": "reaction_wheel" }]),
        },
        Step {
            name: "ungroup one",
            cli: &["part", "mv", "GPS", "aocs"],
            ops: json!([{ "op": "move_part", "id": "GPS", "to": "aocs" }]),
        },
        Step {
            name: "ungroup the rest (empty folder is removed)",
            cli: &["part", "mv", "STT", "aocs"],
            ops: json!([{ "op": "move_part", "id": "STT", "to": "aocs" }]),
        },
        Step {
            name: "ungroup the last",
            cli: &["part", "mv", "RW_W", "aocs"],
            ops: json!([{ "op": "move_part", "id": "RW_W", "to": "aocs" }]),
        },
    ]
}

#[test]
fn grouping_through_cli_and_http_writes_identical_files() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t1, cli_root) = demo_copy();
    let (_t2, http_root) = demo_copy();
    for step in steps() {
        run_cli(&cli_root, step.cli);
        post_json(&rt, &http_root, "/api/v1/ops", json!({ "ops": step.ops }));
        assert_same_files(&cli_root, &http_root, step.name);
        if step.name.starts_with("group second") {
            assert!(cli_root.join("parts/aocs/NAV/GPS.toml").exists());
            assert!(!cli_root.join("parts/aocs/GPS.toml").exists());
        }
    }
    assert!(
        !cli_root.join("parts/aocs/NAV").exists(),
        "the emptied group folder must be removed"
    );
    assert!(cli_root.join("parts/aocs/RW_W.toml").exists());
}

/// `--group a/b` は系や既存のグループが無くても、無い段を作る（`--group a` だけのときと同じ）。1 段ずつ作ってから動かしたのと
/// CLI でも HTTP でも同じファイルになる。
#[test]
fn nested_group_path_creates_the_missing_levels() {
    let (_t1, nested) = demo_copy();
    let (_t2, stepwise) = demo_copy();
    let (_t3, http) = demo_copy();
    let add = ["part", "add", "SPARE", "--kind", "structure"];
    let with = |group: &'static str| {
        let mut v = add.to_vec();
        v.extend(["--group", group]);
        v
    };
    run_cli(&nested, &with("fresh/inner"));
    run_cli(&stepwise, &with("fresh"));
    run_cli(&stepwise, &["part", "mv", "SPARE", "fresh/inner"]);
    assert_same_files(&nested, &stepwise, "part add --group fresh/inner");
    let rt = tokio::runtime::Runtime::new().unwrap();
    post_json(
        &rt,
        &http,
        "/api/v1/ops",
        json!({ "ops": [{ "op": "create_part", "id": "SPARE", "group": "inner",
            "group_under": ["fresh"], "kind": "structure" }] }),
    );
    assert_same_files(&nested, &http, "create_part with a new first level");
    assert!(http.join("parts/fresh/inner/SPARE.toml").is_file());
}

/// 新しいグループの ID が既存の部品の ID と同じなら、CLI も HTTP も同じ診断で断り、ファイルは変わらない
/// （部品が組立品に変わるのを防ぐ。#729）。
#[test]
fn a_group_id_equal_to_an_existing_part_is_refused_the_same_way() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy();
    let before = snapshot_files(&root);
    let out = fune()
        .arg("-C")
        .arg(&root)
        .args(["part", "mv", "GPS", "aocs/STT"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let cli_err = String::from_utf8_lossy(&out.stderr).into_owned();
    let (status, body) = post_json_response(
        &rt,
        &root,
        "/api/v1/ops",
        json!({ "ops": [{ "op": "move_part", "id": "GPS", "to": "STT", "under": ["aocs"] }] }),
    );
    assert_ne!(status, axum::http::StatusCode::OK, "{body}");
    let message = "`STT` is an existing part, not a group";
    assert!(cli_err.contains(message), "{cli_err}");
    assert!(body.to_string().contains(message), "{body}");
    assert_eq!(snapshot_files(&root), before);
}

/// `LV` は打ち上げ機の名前に予約してあり、部品・グループの ID にも名前の変更の先にも使えない。CLI も HTTP も同じ診断で断り、
/// ファイルは変わらない（大文字小文字は区別しない）。
#[test]
fn the_launch_vehicle_name_is_not_a_part_or_group_id_the_same_way_on_both_sides() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy();
    let before = snapshot_files(&root);
    let cases: [(&[&str], Value); 4] = [
        (
            &["part", "add", "LV", "--kind", "structure"],
            json!([{ "op": "create_part", "id": "LV", "kind": "structure" }]),
        ),
        (
            &["part", "add", "lv", "--kind", "structure"],
            json!([{ "op": "create_part", "id": "lv", "kind": "structure" }]),
        ),
        (
            &["part", "mv", "GPS", "aocs/LV"],
            json!([{ "op": "move_part", "id": "GPS", "to": "LV", "under": ["aocs"] }]),
        ),
        (
            &["part", "rename", "GPS", "LV"],
            json!([{ "op": "rename_part", "id": "GPS", "to": "LV" }]),
        ),
    ];
    for (cli, ops) in cases {
        let out = fune().arg("-C").arg(&root).args(cli).output().unwrap();
        assert!(!out.status.success(), "{cli:?}");
        let cli_err = String::from_utf8_lossy(&out.stderr).into_owned();
        let (status, body) = post_json_response(&rt, &root, "/api/v1/ops", json!({ "ops": ops }));
        assert_ne!(status, axum::http::StatusCode::OK, "{body}");
        let message = "names the launch vehicle";
        assert!(cli_err.contains(message), "{cli:?}: {cli_err}");
        assert!(body.to_string().contains(message), "{cli:?}: {body}");
    }
    assert_eq!(snapshot_files(&root), before);
}
