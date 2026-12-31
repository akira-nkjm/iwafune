//! パリティテスト（CI 必須）: 軌道の出どころ `table`（`tables/<ID>` の状態の表）。既存の Op だけで選ぶ（設計の軌道は `fune set` と
//! `POST /ops/from_text`、フェーズの軌道は `fune phase set-field` と `CommandText::PhaseField`）。CLI と HTTP が書くファイルは
//! バイト単位で一致し、表のファイルは書き換えない。軌道ビューアは、表の行の範囲を太陽中心の区間として出す。

use crate::common;

use common::{assert_same_files, cli_json, demo_copy, get_json, post_json, run_cli};
use serde_json::{Value, json};
use std::path::Path;

const TOML: &str = "label = \"Cruise\"\ntype = \"states\"\ncentral = \"sun\"\nframe = \"ecliptic\"\n\n[units]\nposition = \"au\"\nvelocity = \"km/s\"\n";

/// 1 au の円軌道の 1 日おきの 31 行（日時の列）。
fn write_table(root: &Path) {
    let mut csv = String::from("time,x,y,z,vx,vy,vz\n");
    for day in 1..=31 {
        let a = std::f64::consts::TAU * f64::from(day) / 365.256;
        let (sin, cos) = a.sin_cos();
        let (vx, vy) = (-29.785 * sin, 29.785 * cos);
        csv += &format!("2030-01-{day:02}T00:00:00Z,{cos},{sin},0,{vx},{vy},0\n");
    }
    std::fs::create_dir_all(root.join("tables")).unwrap();
    std::fs::write(root.join("tables/CRUISE.toml"), TOML).unwrap();
    std::fs::write(root.join("tables/CRUISE.csv"), csv).unwrap();
}

fn http_ops(rt: &tokio::runtime::Runtime, root: &Path, ops: Value) {
    post_json(rt, root, "/api/v1/ops", json!({ "ops": ops }));
}

#[test]
fn an_orbit_takes_a_table_the_same_way_in_cli_and_http() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t1, cli_root) = demo_copy();
    let (_t2, http_root) = demo_copy();
    write_table(&cli_root);
    write_table(&http_root);
    run_cli(&cli_root, &["fmt"]);
    run_cli(&http_root, &["fmt"]);

    for (key, value) in [("table", "CRUISE"), ("source", "table")] {
        let path = format!("conditions.orbit.{key}");
        run_cli(&cli_root, &["set", &path, value]);
        let body = json!({ "path": path, "value": value });
        let op = post_json(&rt, &http_root, "/api/v1/ops/from_text", body);
        http_ops(&rt, &http_root, json!([op]));
        assert_same_files(&cli_root, &http_root, &path);
    }
    let text = std::fs::read_to_string(http_root.join("conditions/orbit.toml")).unwrap();
    assert!(text.contains("\"table\"") && text.contains("\"CRUISE\""));
    for key in ["source", "table"] {
        run_cli(&cli_root, &["unset", &format!("conditions.orbit.{key}")]);
    }

    run_cli(&http_root, &["phase", "add", "CRUISE", "--order", "5"]);
    run_cli(&cli_root, &["phase", "add", "CRUISE", "--order", "5"]);
    for key in ["source", "table"] {
        run_cli(&http_root, &["unset", &format!("conditions.orbit.{key}")]);
    }
    for (path, value) in [("orbit.table", "CRUISE"), ("orbit.source", "table")] {
        run_cli(&cli_root, &["phase", "set-field", "CRUISE", path, value]);
        let body =
            json!({ "command": "phase_field", "phase": "CRUISE", "path": path, "value": value });
        let ops = post_json(&rt, &http_root, "/api/v1/ops/from_command", body);
        http_ops(&rt, &http_root, ops);
        assert_same_files(&cli_root, &http_root, path);
    }
    run_cli(&http_root, &["fmt", "--check"]);
    run_cli(&http_root, &["check"]);

    let view = cli_json(&http_root, &["orbit", "view"]);
    assert_eq!(view, get_json(&rt, &http_root, "/api/v1/orbit/view"));
    let phases = view["phases"].as_array().unwrap();
    let cruise = phases.iter().find(|p| p["id"] == "CRUISE").unwrap();
    assert_eq!(
        (&cruise["kind"], &cruise["central"]),
        (&json!("table"), &json!("sun"))
    );
    let times = cruise["path"]["t_s"].as_array().unwrap();
    let span = times.last().unwrap().as_f64().unwrap() - times[0].as_f64().unwrap();
    assert!((span - 30.0 * 86_400.0).abs() < 1.0, "{span} s");
}
