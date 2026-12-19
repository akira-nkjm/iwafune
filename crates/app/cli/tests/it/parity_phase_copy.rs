//! 「CLI としてコピー」の原子性（CI 必須）: フェーズの `CreatePhase`・`SetPhase` は、軌道や姿勢則の上書きを持っていても
//! コピーした CLI が 1 行で、途中で止まっても古い上書きか新しい上書きのどちらかが残る。1 行を流した結果は、元の Op を 1 回適用した
//! 結果とバイト単位で一致する。

use crate::common;

use common::{assert_same_files, cli_json, demo_copy, post_json, run_cli};
use fune_service::dto::Op;
use serde_json::{Value, json};
use std::path::Path;

/// シェルに貼る 1 行を語に分ける（`"…"`・`'…'`・`\` の引用だけ。`to_cli` が出す形）。
fn words(line: &str) -> Vec<String> {
    let (mut out, mut cur, mut open) = (Vec::new(), String::new(), false);
    let mut chars = line.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (None, ' ') => {
                if open {
                    out.push(std::mem::take(&mut cur));
                    open = false;
                }
            }
            (None, '"' | '\'') => {
                quote = Some(c);
                open = true;
            }
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => cur.extend(chars.next()),
            (_, c) => {
                cur.push(c);
                open = true;
            }
        }
    }
    if open {
        out.push(cur);
    }
    out
}

fn run_line(root: &Path, line: &str) {
    let w = words(line);
    assert_eq!(w[0], "fune", "{line}");
    let args: Vec<&str> = w[1..].iter().map(String::as_str).collect();
    run_cli(root, &args);
}

fn apply_op(rt: &tokio::runtime::Runtime, root: &Path, op: &Op) {
    post_json(rt, root, "/api/v1/ops", json!({ "ops": [op] }));
}

/// フェーズの軌道と姿勢則の上書き（`fune --json phase show`）。
fn overrides(root: &Path, id: &str) -> (Value, Value) {
    let shown = cli_json(root, &["phase", "show", id]);
    (shown["orbit"].clone(), shown["laws"].clone())
}

fn phase_op(kind: &str, phase: Value) -> Op {
    serde_json::from_value(json!({ "op": kind, "phase": phase })).unwrap()
}

/// 古い上書き（軌道 + SAFE の姿勢則）を持つフェーズを作る。
fn with_old_overrides(root: &Path) {
    run_cli(root, &["phase", "add", "PH_T", "--modes", "SAFE,NOMINAL"]);
    run_cli(
        root,
        &["phase", "set-field", "PH_T", "orbit.altitude", "420 km"],
    );
    run_cli(
        root,
        &[
            "phase",
            "set-field",
            "PH_T",
            "orbit.epoch",
            "2030-01-01T00:00:00Z",
        ],
    );
    run_cli(
        root,
        &["phase", "set-field", "PH_T", "law.SAFE.law", "sun_pointing"],
    );
}

fn new_set() -> Op {
    phase_op(
        "set_phase",
        json!({ "id": "PH_T", "label": "New", "modes": ["SAFE", "NOMINAL"],
            "orbit": { "altitude": { "value": 600.0, "unit": "km" } },
            "law": { "NOMINAL": { "law": "nadir_pointing" },
                "SAFE": { "law": "sun_pointing", "axis": { "x": 1.0, "y": 0.0, "z": 0.0 } } } }),
    )
}

/// コピーした CLI のどの時点で止まっても、軌道と姿勢則は古いものか新しいもののどちらか（途中の空にはならない）。
#[test]
fn an_interrupted_set_phase_copy_keeps_the_old_or_new_overrides() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t1, old_root) = demo_copy();
    let (_t2, new_root) = demo_copy();
    let (_t3, cli_root) = demo_copy();
    for r in [&old_root, &new_root, &cli_root] {
        with_old_overrides(r);
    }
    let old = overrides(&old_root, "PH_T");
    let op = new_set();
    apply_op(&rt, &new_root, &op);
    let new = overrides(&new_root, "PH_T");
    assert_ne!(old, new);
    for line in fune_service::edit::to_cli(&op) {
        run_line(&cli_root, &line);
        let now = overrides(&cli_root, "PH_T");
        assert!(now == old || now == new, "after `{line}`:\n{now:?}");
    }
    assert_eq!(overrides(&cli_root, "PH_T"), new);
}

/// コピーした CLI は 1 行で、流した結果は元の Op を 1 回適用した結果とバイト単位で一致する（足す・書く、軌道・姿勢則・空の軌道）。
#[test]
fn a_copied_phase_command_equals_one_application_of_the_op() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ops = [
        phase_op(
            "create_phase",
            json!({ "id": "PH_N", "modes": ["SAFE"],
                "orbit": { "altitude": { "value": 500.0, "unit": "km" }, "label": "Low, \"circular\"" },
                "law": { "SAFE": { "law": "sun_pointing",
                    "axis": { "x": 0.0, "y": 0.0, "z": 1.0 } } } }),
        ),
        phase_op("create_phase", json!({ "id": "PH_N", "orbit": {} })),
        new_set(),
        phase_op("set_phase", json!({ "id": "PH_T", "orbit": {} })),
        phase_op(
            "set_phase",
            json!({ "id": "PH_T", "label": "Only the heading" }),
        ),
    ];
    for op in ops {
        let (_t1, cli_root) = demo_copy();
        let (_t2, http_root) = demo_copy();
        for r in [&cli_root, &http_root] {
            with_old_overrides(r);
        }
        let lines = fune_service::edit::to_cli(&op);
        assert_eq!(lines.len(), 1, "{lines:?}");
        run_line(&cli_root, &lines[0]);
        apply_op(&rt, &http_root, &op);
        assert_same_files(&cli_root, &http_root, &lines[0]);
    }
}
/// `--field`・`--orbit` は HTTP の `phase_add`・`phase_set`（`fields`・`orbit`）と同じファイルになり、悪い欄は 400 で拒む。
#[test]
fn field_flags_match_http_commands() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t1, cli_root) = demo_copy();
    let (_t2, http_root) = demo_copy();
    let edits: Vec<(Vec<&str>, Value, &str)> = vec![
        (
            vec![
                "phase",
                "add",
                "PH_F",
                "--modes",
                "SAFE,NOMINAL",
                "--field",
                "orbit.altitude=420 km",
                "--field",
                "law.SAFE.law=sun_pointing",
                "--field",
                "law.SAFE.axis=0 0 1",
            ],
            json!({ "command": "phase_add", "id": "PH_F", "modes": "SAFE,NOMINAL",
                "fields": ["orbit.altitude=420 km", "law.SAFE.law=sun_pointing",
                    "law.SAFE.axis=0 0 1"] }),
            "create_phase",
        ),
        (
            vec!["phase", "set", "PH_F", "--label", "Kept overrides"],
            json!({ "command": "phase_set", "id": "PH_F", "label": "Kept overrides" }),
            "set_phase",
        ),
        (
            vec!["phase", "set", "PH_F", "--orbit"],
            json!({ "command": "phase_set", "id": "PH_F", "orbit": true }),
            "set_phase",
        ),
        (
            vec![
                "phase",
                "set",
                "PH_F",
                "--field",
                "law.NOMINAL.law=nadir_pointing",
            ],
            json!({ "command": "phase_set", "id": "PH_F",
                "fields": ["law.NOMINAL.law=nadir_pointing"] }),
            "set_phase",
        ),
    ];
    for (cli, body, op) in edits {
        run_cli(&cli_root, &cli);
        let ops = post_json(&rt, &http_root, "/api/v1/ops/from_command", body);
        post_json(
            &rt,
            &http_root,
            "/api/v1/ops",
            json!({ "ops": ops.clone() }),
        );
        assert_eq!(ops[0]["op"], op, "{ops:?}");
        assert_same_files(&cli_root, &http_root, &cli.join(" "));
    }
    let text = std::fs::read_to_string(http_root.join("phases/PH_F.toml")).unwrap();
    assert!(
        text.contains("[law.NOMINAL]") && !text.contains("[law.SAFE]"),
        "{text}"
    );
    for bad in [
        "altitude=420 km",
        "label=x",
        "orbit.=1",
        "law.SAFE=sun_pointing",
        "law.SAFE.axis=0 0 1",
    ] {
        let (status, _) = common::post_json_response(
            &rt,
            &http_root,
            "/api/v1/ops/from_command",
            json!({ "command": "phase_set", "id": "PH_F", "fields": [bad] }),
        );
        assert_eq!(status, 400, "{bad}");
    }
}
