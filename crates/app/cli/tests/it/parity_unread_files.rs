//! パリティテスト（CI 必須）: 読み込みがファイルごと飛ばした設定（知らないキーなど。#839）と、部品・カタログ品・モードなど（#847）と、要求（#870）。解析・バジェット・モード表示は、
//! 書かれていない設定と同じ既定値で計算を続けず、ファイルを名指しする不足入力と終了コード 1 を返す。HTTP も同じ JSON。

use crate::common;

use common::{cli_json_any_verdict, demo_copy, fune, get_json, post_json};
use fune_service::dto::BudgetKind;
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

/// 読めない部品・カタログ品・`fune.toml` があるバジェットは、残りの部品だけの合計を良と言わず、ファイルと行を示す。HTTP も同じ。
#[test]
fn budgets_name_the_unread_part_or_catalog_item_and_give_no_total() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    for file in [
        "parts/comm/STX.toml",
        "catalog/sband_tx_2m.toml",
        "fune.toml",
    ] {
        let (_t, root) = demo_copy();
        break_file(&root, file);
        let at = format!("{file}, line 1: ");
        for kind in BudgetKind::NAMES {
            let (code, text) = run(&root, &["budget", kind]);
            assert_eq!(code, Some(1), "{file} {kind}");
            assert!(text.contains(&at), "{file} {kind}: {text}");
            let json = cli_json_any_verdict(&root, &["budget", kind]);
            assert!(json["total"].is_null(), "{file} {kind}");
            let missing = json["missing"].as_array().unwrap();
            assert_eq!(missing.len(), 1, "{file} {kind}: {missing:?}");
            assert_eq!(missing[0]["fixes"], json!([]), "{file} {kind}");
            let http = get_json(&rt, &root, &format!("/api/v1/budgets/{kind}"));
            assert_eq!(json["missing"], http["missing"], "{file} {kind}");
        }
        let (code, text) = run(&root, &["mode", "view", "power"]);
        assert_eq!(code, Some(1), "{file}");
        assert!(text.contains(&at), "{file}: {text}");
        let modes = cli_json_any_verdict(&root, &["mode", "view", "power"]);
        let sunlit = &modes["modes"][0]["sunlit"];
        assert!(
            sunlit["total"].is_null() && sunlit["margin"].is_null(),
            "{file}"
        );
    }
}

/// 読めないモードは、モードを使うバジェットと解析、モード表示で名指しする。モードを使わない質量は計算できる。
#[test]
fn an_unread_mode_is_named_where_modes_are_used() {
    let (_t, root) = demo_copy();
    break_file(&root, "modes/DOWNLINK.toml");
    for args in [
        &["budget", "power"][..],
        &["analyze", "power.energy_balance"],
        &["mode", "view", "power"],
        &["mode", "view", "aocs"],
        &["mode", "view", "cdh"],
        &["mode", "view", "thermal"],
    ] {
        let (code, text) = run(&root, args);
        assert_eq!(code, Some(1), "{args:?}");
        assert!(text.contains("modes/DOWNLINK.toml, line 1: "), "{args:?}");
    }
    assert_eq!(run(&root, &["budget", "mass"]).0, Some(0));
}

/// 選んだケースのファイルが読めなければ、「無いケース」とは言わない。全ケースで確かめる要求も、そのケースを飛ばさない。
#[test]
fn an_unread_case_is_named_and_not_skipped() {
    let (_t, root) = demo_copy();
    break_file(&root, "cases/eclipse_worst.toml");
    let args = ["analyze", "power.energy_balance", "--case", "eclipse_worst"];
    let (code, text) = run(&root, &args);
    assert_ne!(code, Some(0));
    assert!(
        text.contains("cases/eclipse_worst.toml, line 1: "),
        "{text}"
    );
    let report = cli_json_any_verdict(&root, &["requirement", "compliance"]);
    let rows = report["rows"].as_array().unwrap();
    let dod = rows.iter().find(|r| r["id"] == "R_DOD").unwrap();
    assert!(dod["verdict"].is_null(), "{dod}");
    assert!(
        dod["detail"]
            .as_str()
            .unwrap()
            .contains("cases/eclipse_worst.toml, line 1: "),
        "{dod}"
    );
}

/// 読めない要求は、適合表から消えず、確かめられない行としてファイルと行を示し、終了コード 1 になる。ほかの要求の判定は変わらない。
#[test]
fn an_unread_requirement_stays_in_the_compliance_table() {
    let args = ["requirement", "compliance"];
    let (_t, root) = demo_copy();
    let base = cli_json_any_verdict(&root, &args);
    let others = |report: &serde_json::Value, id: &str| -> Vec<serde_json::Value> {
        let rows = report["rows"].as_array().unwrap().iter();
        rows.filter(|r| r["id"] != id).cloned().collect()
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    // 違反していた唯一の要求・ほかの要求と同じ判定を確かめる要求・構文の誤りで確かめる先が分からない要求
    for (id, line) in [
        ("R_STORAGE", "some_future_key = 0.1"),
        ("R_LINK_MARGIN", "some_future_key = 0.1"),
        ("R_DOD", "label = = 1"),
    ] {
        let (_t, root) = demo_copy();
        let file = format!("requirements/{id}.toml");
        let text = std::fs::read_to_string(root.join(&file)).unwrap();
        std::fs::write(root.join(&file), format!("{line}\n{text}")).unwrap();
        let at = format!("{file}, line 1: ");
        let (code, table) = run(&root, &args);
        assert_eq!(code, Some(1), "{id}");
        assert!(table.contains(&at), "{id}: {table}");
        let report = cli_json_any_verdict(&root, &args);
        let rows = report["rows"].as_array().unwrap();
        let row = rows.iter().find(|r| r["id"] == id).unwrap();
        assert_eq!(row["reason"], "unreadable_file", "{id}");
        assert!(row["verdict"].is_null() && row["constraint"].is_null());
        assert_eq!(report["summary"]["total"], base["summary"]["total"]);
        if id != "R_DOD" {
            assert_eq!(others(&report, id), others(&base, id), "{id}");
        }
        let http = get_json(&rt, &root, "/api/v1/requirements/compliance");
        assert_eq!(report, http, "{id}");
    }
}

/// 別の解析が計算の入力として読む基準の要求が読めなければ、その解析を直接実行したときと同じく、適合表の行も既定の基準では判定しない。
/// 同じ解析の別の判定を確かめる行は、これまでどおり判定する。
#[test]
fn a_row_that_needs_the_unread_criterion_of_another_analysis_is_not_verified() {
    let (_t, root) = demo_copy();
    let throughput = "statement = \"s\"\nquantity = \"Dimensionless\"\n\
                      [constraint]\nkind = \"at_least\"\nvalue = { value = 1.0 }\n\
                      [verify]\nanalysis = \"comm.data_throughput\"\ncheck = \"capacity\"\n";
    std::fs::write(root.join("requirements/R_CAPACITY.toml"), throughput).unwrap();
    let table = |id: &str| {
        let report = cli_json_any_verdict(&root, &["requirement", "compliance"]);
        let rows = report["rows"].as_array().unwrap();
        rows.iter().find(|r| r["id"] == id).unwrap().clone()
    };
    let pfd = table("R_PFD");
    assert!(!table("R_CAPACITY")["verdict"].is_null());
    assert!(!pfd["verdict"].is_null());

    let file = "requirements/R_LINK_MARGIN.toml";
    break_file(&root, file);
    let (code, text) = run(&root, &["analyze", "comm.data_throughput"]);
    assert_eq!(code, Some(1));
    assert!(text.contains(&format!("{file}, line 1: ")), "{text}");
    let row = table("R_CAPACITY");
    assert_eq!(row["reason"], "missing_inputs", "{row}");
    let detail = row["detail"].as_str().unwrap();
    assert!(detail.contains("R_LINK_MARGIN"), "{row}");
    assert_eq!(table("R_PFD"), pfd);
}

/// 上限の要求が読めないバジェットは、「上限の要求が無い」とは言わず、ファイルと行を示して止まる。
#[test]
fn a_budget_names_the_unread_requirement_that_sets_its_limit() {
    let (_t, root) = demo_copy();
    break_file(&root, "requirements/R_MASS.toml");
    let (code, text) = run(&root, &["budget", "mass"]);
    assert_eq!(code, Some(1));
    assert!(
        text.contains("requirements/R_MASS.toml, line 1: "),
        "{text}"
    );
    assert!(!text.contains("No requirement sets"), "{text}");
    let (_, check) = run(&root, &["check"]);
    assert!(!check.contains("budget.limit_unset"), "{check}");
    assert_eq!(run(&root, &["budget", "power"]).0, Some(0));

    let (_t, root) = demo_copy();
    break_file(&root, "requirements/R_POWER.toml");
    let modes = cli_json_any_verdict(&root, &["mode", "view", "power"]);
    let sunlit = &modes["modes"][0]["sunlit"];
    assert!(
        !sunlit["total"].is_null(),
        "the total does not use the limit"
    );
    assert!(sunlit["available"].is_null() && sunlit["margin"].is_null());
    assert_eq!(run(&root, &["mode", "view", "power"]).0, Some(1));
}

/// 要求のファイルが無いだけなら、これまでどおり、要求が無いものとして扱う。
#[test]
fn a_requirement_that_does_not_exist_is_treated_as_before() {
    let (_t, root) = demo_copy();
    std::fs::remove_file(root.join("requirements/R_MASS.toml")).unwrap();
    let (code, text) = run(&root, &["budget", "mass"]);
    assert_eq!(code, Some(0));
    assert!(
        text.contains("No requirement sets the mass limit"),
        "{text}"
    );
}
