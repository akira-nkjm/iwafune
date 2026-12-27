//! パリティテスト（CI 必須）: モード別の表示。`fune mode view <系>` の `--json` は、
//! HTTP（`POST /system_modes/{system}`）と同じ JSON。対応しない系は終了コード 2（HTTP は 4xx）、
//! 終了コードは `--json` でも表でも同じ。

use crate::common;

use common::{demo_copy, fune, get_json, post_json, post_json_response, run_cli};
use serde_json::{Value, json};
use std::path::Path;

fn cli(root: &Path, args: &[&str]) -> (Option<i32>, Vec<u8>) {
    let out = fune().arg("-C").arg(root).args(args).output().unwrap();
    (out.status.code(), out.stdout)
}

fn cli_json(root: &Path, args: &[&str]) -> Value {
    let mut full = vec!["--json"];
    full.extend_from_slice(args);
    serde_json::from_slice(&cli(root, &full).1).unwrap()
}

#[test]
fn aocs_missing_a_mode_attitude_law_exits_with_one() {
    let (_t, root) = demo_copy();
    run_cli(&root, &["unset", "analysis.aocs.law.SAFE"]);
    let args = ["mode", "view", "aocs"];
    let (code, json) = cli(&root, &["--json", "mode", "view", "aocs"]);
    let view: Value = serde_json::from_slice(&json).unwrap();
    assert!(view["modes"].as_array().unwrap().iter().any(|mode| {
        let aocs = &mode["aocs"];
        aocs["attitude"]["law"].is_null()
            && aocs["sensor_fov"]["status"] == "missing_inputs"
            && aocs["sensor_fov"]["verdict"].is_null()
    }));
    assert_eq!(code, Some(1));
    assert_eq!(cli(&root, &args).0, Some(1));
}

#[test]
fn analyzed_power_rejects_an_unknown_case_in_cli_and_http() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy();
    let args = ["mode", "view", "power", "--analyzed", "--case", "NO_SUCH"];
    let (status, http) = post_json_response(
        &rt,
        &root,
        "/api/v1/system_modes/power",
        json!({"analyzed": true, "case": "NO_SUCH"}),
    );
    assert_eq!(status, axum::http::StatusCode::NOT_FOUND);
    assert_eq!(http["error"]["code"], "not_found");
    assert_eq!(cli_json(&root, &args), http);
    assert_eq!(cli(&root, &args).0, Some(2));
}

#[test]
fn analyzed_power_displays_balance_checks_at_view_level() {
    let (_t, root) = demo_copy();
    run_cli(
        &root,
        &[
            "part",
            "add",
            "BAT_ALT",
            "--catalog",
            "local/bat_2s2p",
            "--group",
            "power",
        ],
    );
    run_cli(&root, &["set", "BAT_ALT.voltage", "8 V"]);
    let result = cli_json(&root, &["analyze", "power.energy_balance"]);
    let warning = result["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|check| check["key"] == "battery_mismatch" && check["scope"].is_null())
        .unwrap();
    assert_eq!(warning["verdict"], "warning");
    let args = ["mode", "view", "power", "--analyzed"];
    let view = cli_json(&root, &args);
    assert!(
        view["checks"].as_array().is_some_and(|checks| checks
            .iter()
            .filter(|check| *check == warning)
            .count()
            == 1)
    );
    let (code, table) = cli(&root, &args);
    assert_eq!(code, Some(0));
    assert!(
        String::from_utf8(table)
            .unwrap()
            .contains(warning["message"].as_str().unwrap())
    );
    assert!(
        view["modes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|mode| mode["power"]["verdict"] == "ok")
    );
}

/// 電源の解析を含む見方（`--analyzed`・`--case`）と合計だけの足もと（`--totals-only`）は HTTP の依頼と同じ JSON。
#[test]
fn analyzed_and_totals_options_equal_http() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy();
    let uri = "/api/v1/system_modes/power";
    assert_eq!(
        cli_json(&root, &["mode", "view", "power", "--analyzed"]),
        post_json(&rt, &root, uri, json!({ "analyzed": true }))
    );
    let case = get_json(&rt, &root, "/api/v1/design")["cases"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        cli_json(
            &root,
            &["mode", "view", "power", "--analyzed", "--case", &case]
        ),
        post_json(&rt, &root, uri, json!({ "analyzed": true, "case": case }))
    );
    assert_eq!(
        cli_json(&root, &["mode", "view", "power", "--totals-only"]),
        post_json(&rt, &root, uri, json!({ "summary": "totals" }))
    );
    assert_eq!(
        cli(&root, &["mode", "view", "power", "--analyzed"]).0,
        Some(0)
    );
}

#[test]
fn mode_view_json_equals_http_for_every_mode_system() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy();
    let defs = get_json(&rt, &root, "/api/v1/defs");
    let systems: Vec<String> = defs["mode_systems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect();
    assert!(systems.contains(&"power".to_owned()) && !systems.contains(&"comm".to_owned()));
    for system in &systems {
        let http = post_json(
            &rt,
            &root,
            &format!("/api/v1/system_modes/{system}"),
            json!({ "ops": [] }),
        );
        assert_eq!(cli_json(&root, &["mode", "view", system]), http, "{system}");
        assert_eq!(cli(&root, &["mode", "view", system]).0, Some(0), "{system}");
    }
}

/// 保存していない編集（`--ops`）は HTTP の `ops` と同じに当たる。
#[test]
fn mode_view_with_unsaved_ops_equals_http() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy();
    let ops = json!([{ "op": "set_setting", "path": "analysis.power.mode_share", "value": null }]);
    let file = root.join("ops.json");
    std::fs::write(&file, ops.to_string()).unwrap();
    let http = post_json(
        &rt,
        &root,
        "/api/v1/system_modes/power",
        json!({ "ops": ops }),
    );
    let file = file.to_str().unwrap();
    assert_eq!(
        cli_json(&root, &["mode", "view", "power", "--ops", file]),
        http
    );
}

#[test]
fn mode_view_rejects_a_system_without_a_mode_view() {
    let (_t, root) = demo_copy();
    for flags in [
        &["mode", "view", "comm"][..],
        &["--json", "mode", "view", "comm"],
    ] {
        assert_eq!(cli(&root, flags).0, Some(2), "{flags:?}");
    }
    let (code, out) = cli(&root, &["--json", "mode", "view", "comm"]);
    assert_eq!(code, Some(2));
    let v: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["error"]["code"], "invalid_input");
    assert_eq!(cli(&root, &["mode", "view", "nope"]).0, Some(2));
}

/// 電力の上限を下げると違反になり、終了コードは表でも `--json` でも 1。
#[test]
fn violations_exit_with_one_for_table_and_json() {
    let (_t, root) = demo_copy();
    // 上限は要求が持つ（`R_POWER`）
    let file = root.join("requirements/R_POWER.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let tight = text.replace(
        "value = { value = 24.0, unit = \"W\" }",
        "value = { value = 5.0, unit = \"W\" }",
    );
    assert_ne!(text, tight);
    std::fs::write(&file, tight).unwrap();
    for flags in [
        &["mode", "view", "power"][..],
        &["--json", "mode", "view", "power"],
    ] {
        assert_eq!(cli(&root, flags).0, Some(1), "{flags:?}");
    }
}

/// モードの無い設計でも、書かれているのに読めない値があれば不足入力として出し、終了コードは表でも `--json` でも 1（HTTP と同じ JSON）。
/// 読めない値が無ければ 0。
#[test]
fn unreadable_values_without_modes_exit_with_one() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy();
    std::fs::remove_dir_all(root.join("modes")).unwrap();
    for system in ["cdh", "aocs"] {
        assert_eq!(cli(&root, &["mode", "view", system]).0, Some(0), "{system}");
    }
    for (file, attr) in [
        ("parts/cdh/OBC.toml", "hk_rate"),
        ("parts/aocs/RW/RW_X.toml", "max_momentum"),
    ] {
        let path = root.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        let bad = format!("{text}\n[attr.{attr}]\nvalue = 5.0\nunit = \"not_a_unit\"\n");
        std::fs::write(&path, bad).unwrap();
    }
    for (system, missing) in [("cdh", "OBC.hk_rate"), ("aocs", "RW_X.max_momentum")] {
        let args = ["mode", "view", system];
        let (code, table) = cli(&root, &args);
        assert_eq!(code, Some(1), "{system}");
        assert!(String::from_utf8(table).unwrap().contains(missing));
        assert_eq!(cli(&root, &["--json", "mode", "view", system]).0, Some(1));
        let json = cli_json(&root, &args);
        assert_eq!(json["missing"].as_array().unwrap().len(), 1, "{system}");
        assert_eq!(json["missing"][0]["path"], missing);
        let uri = format!("/api/v1/system_modes/{system}");
        assert_eq!(json, post_json(&rt, &root, &uri, json!({ "ops": [] })));
    }
}

/// 書かれているのに読めない消費電力は、電力と熱のモード表示で部品を消さずに不足入力になり、終了コードは表でも `--json` でも 1
/// （HTTP と同じ JSON）。電力のバジェットも、その部品を除いた合計を出さない。
#[test]
fn an_unreadable_power_exits_with_one_in_the_power_and_thermal_modes() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy();
    let path = root.join("parts/cdh/OBC.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let bad = format!("{text}\n[attr.power]\nvalue = 5.0\nunit = \"furlong\"\n");
    std::fs::write(&path, bad).unwrap();
    for system in ["power", "thermal"] {
        let args = ["mode", "view", system];
        let (code, table) = cli(&root, &args);
        assert_eq!(code, Some(1), "{system}");
        assert!(String::from_utf8(table).unwrap().contains("OBC.power"));
        assert_eq!(cli(&root, &["--json", "mode", "view", system]).0, Some(1));
        let json = cli_json(&root, &args);
        assert_eq!(json["missing"][0]["path"], "OBC.power");
        assert!(json["modes"][0]["sunlit"]["parts"]["OBC"].is_null());
        assert!(json["modes"][0]["sunlit"]["total"].is_null());
        let uri = format!("/api/v1/system_modes/{system}");
        assert_eq!(json, post_json(&rt, &root, &uri, json!({ "ops": [] })));
    }
    let budget = cli_json(&root, &["budget", "power"]);
    assert!(budget["total"].is_null());
    assert_eq!(budget["missing"][0]["path"], "OBC.power");
}

/// 形が誤っていて読み込みが除いた値（`value.syntax`）は、書かれていない値として数えない（#827）。質量のバジェットは、その部品を
/// 除いた合計を出さずに部品を名指しする不足入力を返して終了コード 1、カタログへ写す編集は断る。単位が読めない質量も同じ。
#[test]
fn a_malformed_mass_is_a_missing_input_of_the_mass_budget() {
    let (_t, root) = demo_copy();
    let path = root.join("parts/propulsion/EPT.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let written = "[attr.mass]\nvalue       = 0.4\n";
    assert!(text.contains(written));
    std::fs::write(&path, text.replace(written, "[attr.mass]\n")).unwrap();
    assert_eq!(cli(&root, &["budget", "mass"]).0, Some(1));
    let budget = cli_json(&root, &["budget", "mass"]);
    assert_eq!(budget["missing"][0]["path"], "EPT.mass");
    let reason = budget["missing"][0]["reason"].as_str().unwrap();
    assert!(reason.contains("value.syntax"), "{reason}");
    assert!(budget["total"].is_null());
    let promote = ["catalog", "add", "local/ept_copy"];
    let from = ["--kind", "propulsion_thruster", "--from-part", "EPT"];
    let mut command = fune();
    command.arg("-C").arg(&root).args(promote).args(from);
    let out = command.output().unwrap();
    assert!(!out.status.success());
    let message = String::from_utf8(out.stderr).unwrap();
    assert!(message.contains("`mass`"), "{message}");

    let unreadable = written.to_owned() + "unit        = \"furlong\"\n";
    let bad = text.replace(
        &(written.to_owned() + "unit        = \"kg\"\n"),
        &unreadable,
    );
    assert_ne!(text, bad);
    std::fs::write(&path, bad).unwrap();
    let budget = cli_json(&root, &["budget", "mass"]);
    assert_eq!(budget["missing"][0]["path"], "EPT.mass");
    assert!(budget["total"].is_null());
}

/// 解析を通さずに射影を呼ぶ表示（電力のバジェットとモード表示）も、読んだ値の形が誤っていれば既定値で計算を続けない。
#[test]
fn a_malformed_power_is_a_missing_input_of_the_budget_and_the_mode_view() {
    let (_t, root) = demo_copy();
    let path = root.join("parts/cdh/OBC.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let bad = format!("{text}\n[attr.power]\non = {{ unit = \"W\" }}\n");
    std::fs::write(&path, bad).unwrap();
    for args in [&["budget", "power"][..], &["mode", "view", "power"]] {
        assert_eq!(cli(&root, args).0, Some(1), "{args:?}");
        let json = cli_json(&root, args);
        assert_eq!(json["missing"][0]["path"], "OBC.power", "{args:?}");
        let reason = json["missing"][0]["reason"].as_str().unwrap();
        assert!(reason.contains("value.syntax"), "{reason}");
    }
}

/// 読めない値は、それを使わないバジェットを止めない: 搭載容量はデータ量のバジェット（保持量）に、スラスタの定格は推薬込みの
/// 質量に使わないので、どちらの結果も変わらない。使う解析は、部品を名指しする不足入力で止まる。
#[test]
fn an_unreadable_value_does_not_change_the_budgets_that_do_not_use_it() {
    let (_t, root) = demo_copy();
    let budgets = || ["data", "mass"].map(|kind| cli_json(&root, &["budget", kind]));
    let before = budgets();
    assert_eq!(before[1]["propellant"]["status"], "counted");
    let obc = root.join("parts/cdh/OBC.toml");
    let text = std::fs::read_to_string(&obc).unwrap();
    let capacity = "[attr.storage_capacity]\nvalue = 8.0\nunit = \"furlong\"\n";
    std::fs::write(&obc, format!("{text}\n{capacity}")).unwrap();
    let ept = root.join("parts/propulsion/EPT.toml");
    let text = std::fs::read_to_string(&ept).unwrap();
    let rated = "[attr.rated_firings]\nvalue       = ";
    let bad = text.replace(&format!("{rated}5000.0"), &format!("{rated}-1.0"));
    assert_ne!(text, bad);
    std::fs::write(&ept, bad).unwrap();
    assert_eq!(budgets(), before);
    for id in ["cdh.data_budget", "propulsion.thruster_usage"] {
        assert_eq!(cli(&root, &["analyze", id]).0, Some(1), "{id}");
    }
}
