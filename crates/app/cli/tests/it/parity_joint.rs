//! パリティテスト（CI 必須）: 関節 `[joint]` の設定と外し方を CLI（`fune part joint`）と HTTP（`POST /ops` の `set_joint`・
//! `POST /ops/from_command` の `part_joint`）で行い、書かれるファイルがバイト単位で一致すること。
//! 編集のあとも `fune fmt --check` と `fune check` に通り、取り消しで元のバイトに戻り、`part show` が関節を表示する。

use crate::common;

use common::{
    assert_same_files, cli_json, demo_copy_without_joint, fune, get_json, post_json, run_cli,
    snapshot_files,
};
use serde_json::{Value, json};
use std::path::Path;

const PART_FILE: &str = "parts/power/SAP_PY.toml";

fn http_command(rt: &tokio::runtime::Runtime, root: &Path, body: Value) -> Vec<Value> {
    let ops = post_json(rt, root, "/api/v1/ops/from_command", body);
    post_json(rt, root, "/api/v1/ops", json!({ "ops": ops.clone() }));
    ops.as_array().cloned().unwrap_or_default()
}

fn fmt_check_and_check_pass(root: &Path) {
    for args in [["fmt", "--check"], ["check", "--deny-warnings"]] {
        let out = fune().arg("-C").arg(root).args(args).output().unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn setting_and_removing_a_joint_match_between_cli_and_http() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t1, cli) = demo_copy_without_joint();
    let (_t2, http) = demo_copy_without_joint();
    let original = std::fs::read(cli.join(PART_FILE)).unwrap();

    // 追尾する関節: CLI と、GUI が送る打った文字列（`part_joint`）
    run_cli(
        &cli,
        &[
            "part",
            "joint",
            "SAP_PY",
            "--axis",
            "0 1 0",
            "--law",
            "sun_tracking",
            "--track",
            "1 0 0",
            "--range",
            "-170 .. 170 deg",
        ],
    );
    let ops = http_command(
        &rt,
        &http,
        json!({ "command": "part_joint", "part": "SAP_PY", "axis": "0 1 0", "law": "sun_tracking",
            "track": "1 0 0", "range": "-170 .. 170 deg" }),
    );
    assert!(ops.iter().all(|o| o["op"] == "set_joint"), "{ops:?}");
    assert_same_files(&cli, &http, "part joint (sun_tracking)");
    let text = std::fs::read_to_string(http.join(PART_FILE)).unwrap();
    assert!(
        text.contains(
            "[joint]\naxis  = { x = 0.0, y = 1.0, z = 0.0 }\nlaw   = \"sun_tracking\"\ntrack = { x = 1.0, y = 0.0, z = 0.0 }\nrange = { min = -170.0, max = 170.0, unit = \"deg\" }\n"
        ),
        "{text}"
    );
    // `[pose]` の次、`[mount_points.*]` の前
    let at = |s: &str| text.find(s).unwrap();
    assert!(at("[pose]") < at("[joint]") && at("[joint]") < at("[mount_points."));
    fmt_check_and_check_pass(&http);

    // 同じ設定を Op の JSON でそのまま送っても同じ（軸・方向は無次元、範囲は単位つき）
    let (_t3, op_root) = demo_copy_without_joint();
    post_json(
        &rt,
        &op_root,
        "/api/v1/ops",
        json!({ "ops": [{ "op": "set_joint", "part": "SAP_PY", "joint": {
            "axis": { "x": 0.0, "y": 1.0, "z": 0.0 }, "law": "sun_tracking",
            "track": { "x": 1.0, "y": 0.0, "z": 0.0 },
            "range": { "min": -170.0, "max": 170.0, "unit": "deg" } } }] }),
    );
    assert_same_files(&cli, &op_root, "set_joint op");

    // 置き換え（固定角）。`track` と範囲は消え、`angle` が入る
    run_cli(
        &cli,
        &[
            "part", "joint", "SAP_PY", "--axis", "0 0 1", "--law", "fixed", "--angle", "30 deg",
        ],
    );
    http_command(
        &rt,
        &http,
        json!({ "command": "part_joint", "part": "SAP_PY", "axis": "0 0 1", "law": "fixed",
            "angle": "30 deg" }),
    );
    assert_same_files(&cli, &http, "part joint (fixed)");
    let text = std::fs::read_to_string(http.join(PART_FILE)).unwrap();
    assert!(
        text.contains("angle = { value = 30.0, unit = \"deg\" }") && !text.contains("track"),
        "{text}"
    );
    fmt_check_and_check_pass(&http);

    // 外す: 元のファイルとバイト単位で同じ
    run_cli(&cli, &["part", "joint", "SAP_PY", "--rm"]);
    http_command(
        &rt,
        &http,
        json!({ "command": "part_joint", "part": "SAP_PY", "remove": true }),
    );
    assert_same_files(&cli, &http, "part joint --rm");
    assert_eq!(std::fs::read(http.join(PART_FILE)).unwrap(), original);
    // Op の JSON の外し方（`joint` が null）も同じ
    post_json(
        &rt,
        &op_root,
        "/api/v1/ops",
        json!({ "ops": [{ "op": "set_joint", "part": "SAP_PY", "joint": null }] }),
    );
    assert_same_files(&cli, &op_root, "set_joint null");
    fmt_check_and_check_pass(&http);
}

/// GUI の関節のダイアログが送る要求（欄に打った文字列。使わない欄は `null`、空の範囲は `""`）でも、`fune part joint` と
/// 同じファイルになる。足す・範囲を直す・範囲を空にする・則を替える・外す、を順に行う。
#[test]
fn the_joint_dialog_requests_match_the_cli() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t1, cli) = demo_copy_without_joint();
    let (_t2, http) = demo_copy_without_joint();
    let original = std::fs::read(cli.join(PART_FILE)).unwrap();

    // 足す（追尾。角度の欄は `null`）
    run_cli(
        &cli,
        &[
            "part",
            "joint",
            "SAP_PY",
            "--axis",
            "0 1 0",
            "--law",
            "sun_tracking",
            "--track",
            "1 0 0",
            "--range",
            "-170 .. 170 deg",
        ],
    );
    http_command(
        &rt,
        &http,
        json!({ "command": "part_joint", "part": "SAP_PY", "axis": "0 1 0", "law": "sun_tracking",
            "track": "1 0 0", "angle": null, "range": "-170 .. 170 deg", "remove": false }),
    );
    assert_same_files(&cli, &http, "dialog add");
    // 範囲だけを直す
    run_cli(
        &cli,
        &[
            "part",
            "joint",
            "SAP_PY",
            "--axis",
            "0 1 0",
            "--law",
            "sun_tracking",
            "--track",
            "1 0 0",
            "--range",
            "-90 .. 90 deg",
        ],
    );
    http_command(
        &rt,
        &http,
        json!({ "command": "part_joint", "part": "SAP_PY", "axis": "0 1 0", "law": "sun_tracking",
            "track": "1 0 0", "angle": null, "range": "-90 .. 90 deg", "remove": false }),
    );
    assert_same_files(&cli, &http, "dialog edit range");
    // 範囲を空にする（空の欄は旗を書かないのと同じ）
    run_cli(
        &cli,
        &[
            "part",
            "joint",
            "SAP_PY",
            "--axis",
            "0 1 0",
            "--law",
            "sun_tracking",
            "--track",
            "1 0 0",
        ],
    );
    http_command(
        &rt,
        &http,
        json!({ "command": "part_joint", "part": "SAP_PY", "axis": "0 1 0", "law": "sun_tracking",
            "track": "1 0 0", "angle": null, "range": "", "remove": false }),
    );
    assert_same_files(&cli, &http, "dialog clear range");
    assert!(
        !std::fs::read_to_string(http.join(PART_FILE))
            .unwrap()
            .contains("range")
    );
    // 則を固定に替える（向ける方向の欄は `null`）
    run_cli(
        &cli,
        &[
            "part", "joint", "SAP_PY", "--axis", "0 1 0", "--law", "fixed", "--angle", "15 deg",
        ],
    );
    http_command(
        &rt,
        &http,
        json!({ "command": "part_joint", "part": "SAP_PY", "axis": "0 1 0", "law": "fixed",
            "track": null, "angle": "15 deg", "range": "", "remove": false }),
    );
    assert_same_files(&cli, &http, "dialog switch law");
    fmt_check_and_check_pass(&http);
    // 外す
    run_cli(&cli, &["part", "joint", "SAP_PY", "--rm"]);
    http_command(
        &rt,
        &http,
        json!({ "command": "part_joint", "part": "SAP_PY", "remove": true }),
    );
    assert_same_files(&cli, &http, "dialog remove");
    assert_eq!(std::fs::read(http.join(PART_FILE)).unwrap(), original);
}

/// 関節の表示（`part show` の JSON と `GET /parts/{id}`）は同じで、取り消しで元のバイトに戻る。
#[test]
fn the_joint_is_shown_and_undone_like_any_edit() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy_without_joint();
    let before = snapshot_files(&root);
    run_cli(
        &root,
        &[
            "part",
            "joint",
            "SAP_PY",
            "--axis",
            "0 1 0",
            "--law",
            "sun_tracking",
            "--track",
            "1 0 0",
        ],
    );
    let shown = cli_json(&root, &["part", "show", "SAP_PY"]);
    let http = get_json(&rt, &root, "/api/v1/parts/SAP_PY");
    assert_eq!(shown["part"]["joint"], http["part"]["joint"]);
    assert_eq!(
        shown["part"]["joint"],
        json!({ "law": "sun_tracking", "axis": "0 1 0", "track": "1 0 0" })
    );
    // 関節の無い部品の JSON には `joint` が現れない（従来の出力のまま）
    assert!(shown["part"].get("joint").is_some());
    let other = cli_json(&root, &["part", "show", "CELL_MOD_1"]);
    assert!(other["part"].get("joint").is_none());
    // 取り消し・やり直し
    run_cli(&root, &["undo"]);
    assert_eq!(snapshot_files(&root), before);
    run_cli(&root, &["redo"]);
    assert!(
        std::fs::read_to_string(root.join(PART_FILE))
            .unwrap()
            .contains("[joint]")
    );
}

/// 誤った引数（軸の無い関節・`--rm` と欄・知らない則）は書き込まずに拒む。
#[test]
fn bad_joint_arguments_are_refused_without_writing() {
    let (_t, root) = demo_copy_without_joint();
    let before = snapshot_files(&root);
    for args in [
        vec!["part", "joint", "SAP_PY", "--law", "sun_tracking"],
        vec![
            "part", "joint", "SAP_PY", "--axis", "0 1 0", "--law", "spin",
        ],
        vec!["part", "joint", "SAP_PY", "--rm", "--axis", "0 1 0"],
        // 検査で拒まれる（`track` が無い・軸が零）
        vec![
            "part",
            "joint",
            "SAP_PY",
            "--axis",
            "0 1 0",
            "--law",
            "sun_tracking",
        ],
        vec![
            "part", "joint", "SAP_PY", "--axis", "0 0 0", "--law", "fixed",
        ],
        vec![
            "part", "joint", "NO_SUCH", "--axis", "0 1 0", "--law", "fixed",
        ],
    ] {
        let out = fune().arg("-C").arg(&root).args(&args).output().unwrap();
        assert!(!out.status.success(), "{args:?} should fail");
    }
    assert_eq!(snapshot_files(&root), before);
}

/// 形態とモードの則の上書き（`--mode`・`--configuration`）も CLI と HTTP で同じファイルになり、`part show` に出て、外すと元に戻る。
#[test]
fn joint_overrides_match_between_cli_and_http() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t1, cli) = common::demo_copy();
    let (_t2, http) = common::demo_copy();
    let before = snapshot_files(&cli);
    for (flag, key, id, angle) in [
        ("--mode", "mode", "SAFE", "30 deg"),
        ("--configuration", "configuration", "STOWED", "0 deg"),
    ] {
        run_cli(
            &cli,
            &[
                "part", "joint", "SAP_PY", flag, id, "--law", "fixed", "--angle", angle,
            ],
        );
        let ops = http_command(
            &rt,
            &http,
            json!({ "command": "part_joint", "part": "SAP_PY", key: id, "law": "fixed", "angle": angle }),
        );
        assert!(
            ops.iter().all(|o| o["op"] == "set_joint_override"),
            "{ops:?}"
        );
        assert_same_files(&cli, &http, flag);
    }
    fmt_check_and_check_pass(&http);
    let shown = get_json(&rt, &http, "/api/v1/parts/SAP_PY");
    assert_eq!(
        shown["part"]["joint"]["overrides"],
        json!([
            { "site": { "configuration": "STOWED" }, "law": "fixed", "angle": "0 deg" },
            { "site": { "mode": "SAFE" }, "law": "fixed", "angle": "30 deg" },
        ])
    );
    let text = fune()
        .arg("-C")
        .arg(&cli)
        .args(["part", "show", "SAP_PY"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&text.stdout).into_owned();
    assert!(
        text.contains("in configuration STOWED") && text.contains("fixed, angle 30 deg"),
        "{text}"
    );
    for (flag, key, id) in [
        ("--mode", "mode", "SAFE"),
        ("--configuration", "configuration", "STOWED"),
    ] {
        run_cli(&cli, &["part", "joint", "SAP_PY", flag, id, "--rm"]);
        http_command(
            &rt,
            &http,
            json!({ "command": "part_joint", "part": "SAP_PY", key: id, "remove": true }),
        );
        assert_same_files(&cli, &http, "override --rm");
    }
    assert_eq!(snapshot_files(&cli), before);
}

/// 空の `--mode`・`--configuration` は、省いたことにせずに拒む（`--rm` で部品の関節を外さない）。
#[test]
fn an_empty_override_site_is_refused_without_writing() {
    let (_t, root) = common::demo_copy();
    let before = snapshot_files(&root);
    for flag in ["--mode", "--configuration"] {
        for id in ["", " "] {
            let args = ["part", "joint", "SAP_PY", flag, id, "--rm"];
            let out = fune().arg("-C").arg(&root).args(args).output().unwrap();
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success(), "{args:?} should fail");
            assert!(err.contains(&format!("{flag} needs an ID")), "{err}");
        }
    }
    assert_eq!(snapshot_files(&root), before);
}

/// 手で書かれたインライン表の上書きも、部品の名前の変更に付いてくる。
#[test]
fn an_inline_override_follows_a_renamed_part() {
    let (_t, root) = common::demo_copy();
    for file in ["modes/SAFE.toml", "configurations/STOWED.toml"] {
        let path = root.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        let inline =
            "joint = { SAP_PY = { law = \"fixed\", angle = { value = 0.0, unit = \"deg\" } } }\n";
        std::fs::write(&path, format!("{inline}{text}")).unwrap();
    }
    run_cli(&root, &["part", "rename", "SAP_PY", "PADDLE"]);
    for file in ["modes/SAFE.toml", "configurations/STOWED.toml"] {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        assert!(
            text.starts_with("joint = { PADDLE = { law"),
            "{file}: {text}"
        );
    }
}
