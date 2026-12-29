//! パリティテスト（CI 必須）: 読み込みがファイルごと飛ばした設定（知らないキーなど。#839）。解析・バジェット・モード表示は、
//! 書かれていない設定と同じ既定値で計算を続けず、ファイルを名指しする不足入力と終了コード 1 を返す。HTTP も同じ JSON。

use crate::common;

use common::{cli_json_any_verdict, demo_copy, fune, post_json};
use serde_json::json;
use std::path::Path;

/// `file` の先頭に知らないキーを足す。
fn break_file(root: &Path, file: &str) {
    let path = root.join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("some_future_key = 0.1\n{text}")).unwrap();
}

/// 終了コードと、標準出力・標準エラーを合わせた文。
fn run(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = fune().arg("-C").arg(root).args(args).output().unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.code(), String::from_utf8(text).unwrap())
}

#[test]
fn an_analysis_names_the_unread_settings_file_in_the_table_the_json_and_http() {
    let (_t, root) = demo_copy();
    break_file(&root, "analysis/power.toml");
    let args = ["analyze", "power.energy_balance"];
    let (code, text) = run(&root, &args);
    assert_eq!(code, Some(1));
    assert!(text.contains("analysis/power.toml, line 1"), "{text}");
    assert!(text.contains("toml.schema"), "{text}");
    // 値を入れても直らないので、`fune set` は勧めない
    assert!(!text.contains("fune set"), "{text}");

    let json = cli_json_any_verdict(&root, &args);
    assert_eq!(json["status"], "missing_inputs");
    assert_eq!(json["missing"].as_array().unwrap().len(), 1);
    assert_eq!(json["missing"][0]["path"], "analysis.power");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let uri = "/api/v1/analyses/power.energy_balance";
    let http = post_json(&rt, &root, uri, json!({ "source": { "kind": "design" } }));
    assert_eq!(json["missing"], http["missing"]);

    // その設定を使わない解析は止めない
    assert_eq!(
        run(&root, &["analyze", "structure.mass_properties"]).0,
        Some(0)
    );
}

/// ファイルが無いだけなら、これまでどおり既定値で計算する。
#[test]
fn a_settings_file_that_does_not_exist_still_means_the_defaults() {
    let (_t, root) = demo_copy();
    std::fs::remove_file(root.join("analysis/power.toml")).unwrap();
    let json = cli_json_any_verdict(&root, &["analyze", "power.energy_balance"]);
    assert_eq!(json["status"], "ok");
}

/// 射影を直接呼ぶ表示も同じ: バジェットは合計を出さず、モード表示は配分と方針を使う合計と余裕を出さない。
#[test]
fn budgets_and_mode_views_name_the_unread_settings_file() {
    for (file, path, commands) in [
        (
            "budget/policy.toml",
            "budget.policy",
            &[&["budget", "mass"][..], &["budget", "power"]][..],
        ),
        (
            "budget/allocation.toml",
            "budget",
            &[
                &["budget", "mass"],
                &["budget", "power"],
                &["budget", "data"],
            ],
        ),
    ] {
        let (_t, root) = demo_copy();
        break_file(&root, file);
        for args in commands {
            assert_eq!(run(&root, args).0, Some(1), "{file} {args:?}");
            let json = cli_json_any_verdict(&root, args);
            assert_eq!(json["missing"][0]["path"], path, "{file} {args:?}");
            assert!(json["total"].is_null(), "{file} {args:?}");
        }
        let modes = cli_json_any_verdict(&root, &["mode", "view", "power"]);
        assert_eq!(modes["missing"][0]["path"], path);
        let sunlit = &modes["modes"][0]["sunlit"];
        assert!(sunlit["total"].is_null() && sunlit["margin"].is_null());
        assert_eq!(run(&root, &["mode", "view", "power"]).0, Some(1));
    }
    for (file, path) in [
        ("analysis/thermal.toml", "analysis.thermal"),
        ("analysis/aocs.toml", "analysis.aocs"),
        ("analysis/common.toml", "analysis.common"),
    ] {
        let (_t, root) = demo_copy();
        break_file(&root, file);
        let system = if path.ends_with("thermal") {
            "thermal"
        } else {
            "aocs"
        };
        let args = ["mode", "view", system];
        let (code, _) = run(&root, &args);
        assert_eq!(code, Some(1), "{file}");
        let json = cli_json_any_verdict(&root, &args).to_string();
        assert!(json.contains(&format!("\"path\":\"{path}\"")), "{file}");
    }
}

/// 軌道ビューアは、読めない軌道のファイルを、書かれていない軌道と区別して示す。
#[test]
fn the_orbit_view_names_the_unread_orbit_file() {
    let (_t, root) = demo_copy();
    break_file(&root, "conditions/orbit.toml");
    let json = cli_json_any_verdict(&root, &["orbit", "view"]).to_string();
    assert!(json.contains("conditions/orbit.toml, line 1"), "{json}");
}
