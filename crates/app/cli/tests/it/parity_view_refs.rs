//! パリティテスト（CI 必須）: 図の配置（`view/<図>.toml`）がある設計で、部品・ネットを消す・名前を変える編集を
//! CLI（`fune part rm` など）と HTTP（`POST /ops`）で行い、書かれるファイルがバイト単位で一致し、`fune check`・`fune fmt --check`
//! に通る。消したノードと線は配置から無くなり、名前の変更はノードのキーと線のキーをすべて書き換える。取り消すと元のバイト列に戻る。

use crate::common;

use common::{assert_same_files, demo_copy, post_json, run_cli, snapshot_files};
use serde_json::{Value, json};
use std::path::Path;

fn http_ops(rt: &tokio::runtime::Runtime, root: &Path, ops: Value) {
    post_json(rt, root, "/api/v1/ops", json!({ "ops": ops }));
}

const EDGES: [&str; 4] = [
    "P5V:PCDU.OUT2>XTRA.PWR",
    "P5V:PCDU.OUT2>CAM.PWR",
    "LVDS_STX+SPW_PL:OBC.LVDS1>CAM.SPW",
    "P12V+P5V:(P5V)>CAM.PWR",
];

/// 同じ配置（部品 XTRA・ネット P5V・LVDS_STX のノードと、4 本の線）を CLI と HTTP で作る。
fn with_views(rt: &tokio::runtime::Runtime, cli: &Path, http: &Path) {
    run_cli(
        cli,
        &[
            "part",
            "add",
            "XTRA",
            "--kind",
            "reaction_wheel",
            "--group",
            "aocs",
        ],
    );
    http_ops(
        rt,
        http,
        json!([{ "op": "create_part", "id": "XTRA", "group": "aocs", "kind": "reaction_wheel" }]),
    );
    for (i, id) in ["CAM", "LVDS_STX", "P5V", "PCDU", "XTRA"]
        .into_iter()
        .enumerate()
    {
        let x = 10 * (i as i32 + 1);
        run_cli(
            cli,
            &["view", "set", "electrical", id, "--pos", &format!("{x},20")],
        );
        http_ops(
            rt,
            http,
            json!([{ "op": "set_view_layout", "view": "electrical",
                "nodes": [{ "id": id, "x": x, "y": 20 }], "remove": [] }]),
        );
    }
    for key in EDGES {
        run_cli(
            cli,
            &[
                "view",
                "edge-set",
                "electrical",
                key,
                "--points",
                "0,10 80,10 80,200",
            ],
        );
        http_ops(
            rt,
            http,
            json!([{ "op": "set_view_edge", "view": "electrical", "key": key,
                "edge": { "points": [[0, 10], [80, 10], [80, 200]] } }]),
        );
    }
    assert_same_files(cli, http, "the view setup");
}

/// `[nodes]` にその ID の行があるか（行頭の ID）。
fn has_node(text: &str, id: &str) -> bool {
    text.lines()
        .any(|l| l.strip_prefix(id).is_some_and(|r| r.starts_with(' ')))
}

fn view_text(root: &Path) -> String {
    let files = snapshot_files(root);
    String::from_utf8(files["view/electrical.toml"].clone()).unwrap()
}

#[test]
fn removals_prune_the_view_alike() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    for (args, op, gone) in [
        (
            vec!["part", "rm", "XTRA"],
            json!({ "op": "remove_part", "id": "XTRA" }),
            "XTRA",
        ),
        (
            vec!["net", "rm", "LVDS_STX"],
            json!({ "op": "remove_net", "id": "LVDS_STX" }),
            "LVDS_STX",
        ),
    ] {
        let (_t1, cli) = demo_copy();
        let (_t2, http) = demo_copy();
        with_views(&rt, &cli, &http);
        let before = snapshot_files(&cli);
        run_cli(&cli, &args);
        http_ops(&rt, &http, json!([op]));
        assert_same_files(&cli, &http, &args.join(" "));
        let text = view_text(&cli);
        assert!(!text.contains(gone), "{text}");
        assert!(text.contains("CAM"), "{text}");
        run_cli(&cli, &["fmt", "--check"]);
        let out = common::cli_json(&cli, &["check"]);
        assert!(!out.to_string().contains("view."), "{out}");
        run_cli(&cli, &["undo"]);
        post_json(&rt, &http, "/api/v1/undo", Value::Null);
        assert_eq!(snapshot_files(&cli), before, "{args:?}: undo");
        assert_eq!(snapshot_files(&http), before, "{args:?}: undo over HTTP");
    }
}

#[test]
fn renames_rewrite_every_view_key_alike() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    for (args, op, present, absent) in [
        (
            vec!["part", "rename", "PCDU", "MAIN_PCDU"],
            json!({ "op": "rename_part", "id": "PCDU", "to": "MAIN_PCDU" }),
            vec!["\"P5V:MAIN_PCDU.OUT2>CAM.PWR\""],
            vec!["PCDU.OUT2>"],
        ),
        (
            vec!["net", "rename", "P5V", "Z5V"],
            json!({ "op": "rename_net", "id": "P5V", "to": "Z5V" }),
            vec!["\"P12V+Z5V:(Z5V)>CAM.PWR\"", "\"Z5V:PCDU.OUT2>CAM.PWR\""],
            vec!["P5V"],
        ),
    ] {
        let (_t1, cli) = demo_copy();
        let (_t2, http) = demo_copy();
        with_views(&rt, &cli, &http);
        let before = snapshot_files(&cli);
        run_cli(&cli, &args);
        http_ops(&rt, &http, json!([op]));
        assert_same_files(&cli, &http, &args.join(" "));
        let text = view_text(&cli);
        let node = if args[0] == "part" {
            "MAIN_PCDU"
        } else {
            "Z5V"
        };
        assert!(has_node(&text, node), "{text}");
        assert!(!has_node(&text, args[2]), "{text}");
        for s in &present {
            assert!(text.contains(s), "{s} not in\n{text}");
        }
        for s in &absent {
            assert!(
                !text.replace("MAIN_PCDU", "").contains(s),
                "{s} still in\n{text}"
            );
        }
        run_cli(&cli, &["fmt", "--check"]);
        let out = common::cli_json(&cli, &["check"]);
        assert!(!out.to_string().contains("view."), "{out}");
        run_cli(&cli, &["undo"]);
        post_json(&rt, &http, "/api/v1/undo", Value::Null);
        assert_eq!(snapshot_files(&cli), before, "{args:?}: undo");
        assert_eq!(snapshot_files(&http), before, "{args:?}: undo over HTTP");
    }
}

/// 幅だけ・高さだけの配置も、CLI（`view set --width|--height`）と HTTP で同じファイルになる。
#[test]
fn a_width_only_or_height_only_node_matches_http() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t1, cli) = demo_copy();
    let (_t2, http) = demo_copy();
    run_cli(
        &cli,
        &[
            "view",
            "set",
            "electrical",
            "PCDU",
            "--pos",
            "10,20",
            "--width",
            "300",
        ],
    );
    run_cli(
        &cli,
        &[
            "view",
            "set",
            "electrical",
            "OBC",
            "--pos",
            "40,50",
            "--height",
            "90",
        ],
    );
    http_ops(
        &rt,
        &http,
        json!([
            { "op": "set_view_layout", "view": "electrical",
              "nodes": [{ "id": "PCDU", "x": 10, "y": 20, "w": 300 }], "remove": [] },
            { "op": "set_view_layout", "view": "electrical",
              "nodes": [{ "id": "OBC", "x": 40, "y": 50, "h": 90 }], "remove": [] }
        ]),
    );
    assert_same_files(&cli, &http, "width-only and height-only nodes");
    let text = view_text(&cli);
    assert!(
        text.contains("w = 300") && text.contains("h = 90"),
        "{text}"
    );
}
