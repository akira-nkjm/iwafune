//! 終了コード: `fune catalog show` の「無い」は service の NotFound（2）、`fune budget` は `--json` でも表でも同じ終了コード。

use crate::common;

use common::{demo_copy, fune};
use std::path::Path;

fn code(root: &Path, args: &[&str]) -> Option<i32> {
    fune()
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap()
        .status
        .code()
}

#[test]
fn catalog_show_unknown_id_is_not_found() {
    let (_tmp, root) = demo_copy();
    assert_eq!(
        code(&root, &["catalog", "show", "local/rw_10mNms"]),
        Some(0)
    );
    assert_eq!(code(&root, &["catalog", "show", "local/nope"]), Some(2));
    let out = fune()
        .arg("-C")
        .arg(&root)
        .args(["--json", "catalog", "show", "local/nope"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["error"]["code"], "not_found");
}

#[test]
fn budget_exit_code_is_the_same_for_json_and_table() {
    let (_tmp, root) = demo_copy();
    // 通る
    for flags in [&["budget", "mass"][..], &["--json", "budget", "mass"]] {
        assert_eq!(code(&root, flags), Some(0), "{flags:?}");
    }
    // 入力が足りない（データ量のモードの割合を消す）
    let ops = root.join("missing.json");
    std::fs::write(
        &ops,
        r#"[{ "op": "set_setting", "path": "analysis.power.mode_share", "value": null }]"#,
    )
    .unwrap();
    let ops = ops.to_str().unwrap();
    for flags in [
        &["budget", "data", "--ops", ops][..],
        &["--json", "budget", "data", "--ops", ops],
    ] {
        assert_eq!(code(&root, flags), Some(1), "{flags:?}");
    }
    // 違反（質量の上限を 1 kg に下げる。上限は要求 `R_MASS` が持つ）
    tighten_mass_limit(&root);
    for flags in [&["budget", "mass"][..], &["--json", "budget", "mass"]] {
        assert_eq!(code(&root, flags), Some(1), "{flags:?}");
    }
}

fn replace_text(root: &Path, path: &str, from: &str, to: &str) {
    let file = root.join(path);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains(from), "{path}: {from}");
    std::fs::write(file, text.replace(from, to)).unwrap();
}

fn json_output(root: &Path, args: &[&str]) -> (i32, serde_json::Value) {
    let out = fune()
        .arg("-C")
        .arg(root)
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{args:?}: {e}\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.code().unwrap(), value)
}

fn compliance_row(root: &Path, id: &str) -> serde_json::Value {
    let (_, report) = json_output(root, &["requirement", "compliance"]);
    report["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == id)
        .unwrap()
        .clone()
}

fn remove_maneuvers(root: &Path) {
    for id in ["DEORBIT", "RAISE"] {
        std::fs::remove_file(root.join(format!("maneuvers/{id}.toml"))).unwrap();
    }
}

fn invalidate_propulsion_run(root: &Path) {
    std::fs::write(
        root.join("analysis/propulsion.toml"),
        "dry_mass = { value = 0.0, unit = \"kg\" }\n",
    )
    .unwrap();
}

#[test]
fn uncounted_mass_prevents_compliance_but_preserves_violation() {
    let (_tmp, root) = demo_copy();
    remove_maneuvers(&root);
    for id in ["EPT", "XE_TANK"] {
        std::fs::remove_file(root.join(format!("parts/propulsion/{id}.toml"))).unwrap();
    }
    let (exit, before) = json_output(&root, &["budget", "mass"]);
    assert_eq!(exit, 0);
    assert_eq!(before["propellant"]["status"], "no_propulsion");
    assert_eq!(compliance_row(&root, "R_MASS")["verdict"], "ok");
    replace_text(
        &root,
        "parts/thermal/HTR_CAM.toml",
        "[attr.mass]\nvalue       = 4.0\nunit        = \"g\"\nfrom.source = \"tbd\"\n\n",
        "",
    );
    let (_, after) = json_output(&root, &["budget", "mass"]);
    let dry_mass = |v: &serde_json::Value| v["total"]["si"].as_f64().unwrap();
    // 部品は成長余裕 5 % 込みで減り、ハーネスの暫定見積もり（部品の 5 %）もその分だけ減る
    assert!((dry_mass(&before) - dry_mass(&after) - 0.004 * (1.05 + 0.05)).abs() < 1e-12);
    assert_eq!(after["verdict"], "ok");
    let row = compliance_row(&root, "R_MASS");
    assert_eq!(row["reason"], "missing_inputs", "{row}");
    assert!(row["detail"].as_str().unwrap().contains("HTR_CAM"));
    tighten_mass_limit(&root);
    assert_eq!(compliance_row(&root, "R_MASS")["verdict"], "violation");
}

#[test]
fn an_unassigned_part_blocks_power_compliance_only_in_its_mode() {
    let (_tmp, root) = demo_copy();
    replace_text(
        &root,
        "modes/SAFE.toml",
        "GPS     = { state = \"off\" }\n",
        "",
    );
    replace_text(
        &root,
        "requirements/R_POWER.toml",
        "[verify]",
        "[quantify]\ncases = [\"cold_safe\", \"hot_imaging\"]\n\n[verify]",
    );
    let row = compliance_row(&root, "R_POWER");
    let cases = row["cases"].as_array().unwrap();
    assert_eq!(cases[1]["case"], "hot_imaging");
    assert_eq!(cases[1]["verdict"], "ok");
    assert_eq!(cases[0]["case"], "cold_safe");
    assert_eq!(cases[0]["reason"], "missing_inputs", "{row}");
    assert!(row["detail"].as_str().unwrap().contains("GPS"));
}

fn tighten_mass_limit(root: &Path) {
    replace_text(
        root,
        "requirements/R_MASS.toml",
        "value = { value = 12.0, unit = \"kg\" }",
        "value = { value = 1.0, unit = \"kg\" }",
    );
}

fn check_propellant_compliance(edit: fn(&Path), status: &str, reason: &str, detail: &str) {
    let (_tmp, root) = demo_copy();
    edit(&root);
    let (_, budget) = json_output(&root, &["budget", "mass"]);
    assert_eq!(budget["propellant"]["status"], status, "{budget}");
    assert_eq!(budget["verdict"], "ok");
    let row = compliance_row(&root, "R_MASS");
    assert_eq!(row["reason"], reason, "{row}");
    assert!(row["detail"].as_str().unwrap().contains(detail), "{row}");
    tighten_mass_limit(&root);
    assert_eq!(compliance_row(&root, "R_MASS")["verdict"], "violation");
}

#[test]
fn missing_propellant_inputs_prevent_mass_compliance() {
    check_propellant_compliance(remove_maneuvers, "missing", "missing_inputs", "maneuvers");
}

#[test]
fn failed_propellant_analysis_prevents_mass_compliance() {
    check_propellant_compliance(invalidate_propulsion_run, "failed", "failed", "Dry mass");
}

#[test]
fn missing_propellant_inputs_fail_the_mass_budget() {
    let (_tmp, root) = demo_copy();
    remove_maneuvers(&root);
    assert_eq!(json_output(&root, &["budget", "mass"]).0, 1);
    assert_eq!(code(&root, &["budget", "mass"]), Some(1));
}

#[test]
fn failed_propellant_analysis_fails_the_mass_budget() {
    let (_tmp, root) = demo_copy();
    invalidate_propulsion_run(&root);
    assert_eq!(json_output(&root, &["budget", "mass"]).0, 1);
    assert_eq!(code(&root, &["budget", "mass"]), Some(1));
}

fn check_bad_allocation_unit(unit: &str) {
    let (_tmp, root) = demo_copy();
    replace_text(
        &root,
        "budget/allocation.toml",
        "1.6, unit = \"kg\"",
        &format!("1.6, unit = \"{unit}\""),
    );
    let (exit, result) = json_output(&root, &["budget", "mass"]);
    assert_eq!(exit, 2, "{result}");
    assert_eq!(result["error"]["code"], "invalid_input");
    let message = result["error"]["message"].as_str().unwrap();
    assert!(message.contains("budget.mass.alloc.aocs"), "{message}");
    assert!(message.contains(unit), "{message}");
}

#[test]
fn unknown_allocation_unit_is_an_error() {
    check_bad_allocation_unit("nonesuch");
}

#[test]
fn wrong_allocation_dimension_is_an_error() {
    check_bad_allocation_unit("W");
}
