//! パリティテスト（CI 必須）: CCSDS OEM の取り込み。`fune table import` と `POST /ops/from_command` の `table_import` が書く
//! `tables/<ID>` はバイト単位で一致し、`fune fmt --check` と検査を通り、そのまま軌道に選べる。取り消すと元に戻る。

use crate::common;

use common::{assert_same_files, cli_json, demo_copy, fune, post_json, run_cli, snapshot_files};
use serde_json::{Value, json};
use std::path::Path;

const OEM: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/probe.oem");

fn http_import(rt: &tokio::runtime::Runtime, root: &Path, args: Value) {
    let mut body = json!({ "command": "table_import", "file": OEM,
        "text": std::fs::read_to_string(OEM).unwrap() });
    for (k, v) in args.as_object().unwrap() {
        body[k] = v.clone();
    }
    let ops = post_json(rt, root, "/api/v1/ops/from_command", body);
    post_json(rt, root, "/api/v1/ops", json!({ "ops": ops }));
}

/// 断られるコマンドの stderr（終了コードは 0 でない）。
fn refused(root: &Path, args: &[&str]) -> String {
    let out = fune().arg("-C").arg(root).args(args).output().unwrap();
    assert!(!out.status.success(), "{args:?}");
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn an_oem_file_becomes_the_same_table_in_cli_and_http() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t1, cli_root) = demo_copy();
    let (_t2, http_root) = demo_copy();
    let before = snapshot_files(&cli_root);
    let import = ["table", "import", "PROBE", OEM, "--segment", "1"];
    run_cli(&cli_root, &import);
    http_import(&rt, &http_root, json!({ "id": "PROBE", "segment": 1 }));
    assert_same_files(&cli_root, &http_root, "table import");

    let toml = std::fs::read_to_string(cli_root.join("tables/PROBE.toml")).unwrap();
    assert_eq!(
        toml,
        "label   = \"EXAMPLE PROBE\"\ntype    = \"states\"\ncentral = \"earth\"\nframe   = \"equatorial\"\nepoch   = \"2030-01-01T00:00:00Z\"\n\n[units]\ntime     = \"s\"\nposition = \"km\"\nvelocity = \"km/s\"\n"
    );
    let csv = std::fs::read_to_string(cli_root.join("tables/PROBE.csv")).unwrap();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "# Imported from probe.oem (CCSDS OEM)");
    assert_eq!(lines[2], "time,x,y,z,vx,vy,vz");
    assert!(lines[3].starts_with("0.25,6928.137,0,0,"), "{}", lines[3]);
    assert_eq!(lines.len(), 3 + 96);

    // 取り消すと、足す前のファイルに戻る。もう一度取り込んで、軌道に選ぶ
    run_cli(&cli_root, &["undo"]);
    assert_eq!(snapshot_files(&cli_root), before);
    run_cli(&cli_root, &import);
    run_cli(&cli_root, &["fmt", "--check"]);
    run_cli(&cli_root, &["set", "conditions.orbit.table", "PROBE"]);
    run_cli(&cli_root, &["set", "conditions.orbit.source", "table"]);
    run_cli(&cli_root, &["check"]);
    let view = cli_json(&cli_root, &["orbit", "view"]);
    assert_eq!(view["phases"][0]["kind"], "table");

    // 同じ ID は `--replace` のときだけ置き換える
    let again = refused(&cli_root, &import);
    assert!(again.contains("already exists"), "{again}");
    let mut replace = import.to_vec();
    replace.extend(["--label", "Second run", "--replace"]);
    run_cli(&cli_root, &replace);
    http_import(
        &rt,
        &http_root,
        json!({ "id": "PROBE", "segment": 1, "label": "Second run", "replace": true }),
    );
    let read = |root: &Path| std::fs::read(root.join("tables/PROBE.toml")).unwrap();
    assert_eq!(read(&cli_root), read(&http_root));
}

#[test]
fn what_a_table_cannot_hold_is_refused_and_nothing_is_written() {
    let (_t, root) = demo_copy();
    let before = snapshot_files(&root);
    let choose = refused(&root, &["table", "import", "PROBE", OEM]);
    assert!(
        choose.contains("Choose one segment with --segment"),
        "{choose}"
    );
    assert!(choose.contains("2: 2030-01-01T01:36:00.250 to"), "{choose}");
    let none = refused(&root, &["table", "import", "PROBE", OEM, "--segment", "3"]);
    assert!(none.contains("There is no segment 3"), "{none}");
    let origin = refused(&root, &["table", "import", "PROBE", OEM, "--segment", "2"]);
    assert!(origin.contains("The origin EARTH BARYCENTER"), "{origin}");
    assert_eq!(snapshot_files(&root), before);
}
