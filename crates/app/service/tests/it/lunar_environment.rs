//! 月周回の設計に対する環境モデルの判定を、サービスの解析出力で確かめる。

use fune_service::dto::{AnalysisRunResult, AnalysisRunStatus, Op, RunAnalysisRequest, Verdict};
use fune_service::{Workspace, analysis};
use serde_json::json;
use std::path::Path;

/// デモの軌道を、高度 100 km の月の極軌道にする編集。
fn lunar_ops() -> Vec<Op> {
    serde_json::from_value(json!([
        { "op": "set_setting", "path": "conditions.orbit.sun_synchronous", "value": null },
        { "op": "set_setting", "path": "conditions.orbit.inclination",
          "value": { "type": "quantity", "value": { "value": 90.0, "unit": "deg" } } },
        { "op": "set_setting", "path": "conditions.orbit.altitude",
          "value": { "type": "quantity", "value": { "value": 100.0, "unit": "km" } } },
        { "op": "set_setting", "path": "conditions.orbit.central",
          "value": { "type": "text", "value": "moon" } }
    ]))
    .expect("orbit edits")
}

fn analyze_lunar_demo(id: &str) -> AnalysisRunResult {
    analyze(id, lunar_ops())
}

/// デモに `ops` を（書き込まずに）当てて解析する。
fn analyze(id: &str, ops: Vec<Op>) -> AnalysisRunResult {
    let ws =
        Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
            .expect("demo");
    analysis::run_analysis(
        &ws,
        id,
        &RunAnalysisRequest {
            ops,
            ..RunAnalysisRequest::default()
        },
    )
    .expect("analysis result")
}

#[test]
fn lunar_rw_unloading_reports_zero_aero_and_magnetic_disturbances() {
    let run = analyze_lunar_demo("aocs.rw_unloading");
    assert_eq!(run.status, AnalysisRunStatus::Ok);
    let output = run.output.expect("unloading output");
    for key in ["aero", "magnetic"] {
        let torque = output["disturbances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|term| term["key"] == key)
            .expect("disturbance term");
        assert_eq!(torque["mean"], 0.0);
        assert_eq!(torque["peak"], 0.0);
    }
    let check = run
        .checks
        .iter()
        .find(|c| c.key == "environment_models")
        .unwrap();
    assert_eq!(check.verdict, Verdict::Ok);
    assert!(check.message.contains("no atmosphere"));
    assert!(check.message.contains("no magnetic field"));
}

#[test]
fn lunar_unload_time_reports_that_magnetorquers_cannot_unload() {
    let run = analyze_lunar_demo("aocs.unload_time");
    assert_eq!(run.status, AnalysisRunStatus::Ok);
    let output = run.output.as_ref().expect("unload time output");
    // キーの欠落ではなく、明示の null（出力に書かれている）
    assert_eq!(output.get("mtq"), Some(&serde_json::Value::Null));
    assert_eq!(output.get("rcs"), Some(&serde_json::Value::Null));
    let check = run
        .checks
        .iter()
        .find(|c| c.key == "mtq_field_model")
        .unwrap();
    assert_eq!(check.verdict, Verdict::Violation);
    let message = check.message_en.as_deref().expect("English reason");
    assert!(message.contains("no global magnetic field"));
    assert!(message.contains("cannot unload"));
    assert!(analysis::fails(&run));
}

#[test]
fn lunar_decay_reports_that_the_earth_model_does_not_apply() {
    let run = analyze_lunar_demo("orbit.decay");
    assert_eq!(run.status, AnalysisRunStatus::MissingInputs);
    assert!(run.output.is_none());
    assert!(run.missing.iter().any(|item| {
        item.path == "conditions.orbit.central"
            && item.reason.starts_with("Not applicable")
            && item.fixes.is_empty()
    }));
}

/// 部分月食（2035-08-19）の日の月周回: 軌道の時系列を使う解析はどれも、月の影と地球の影を分けた区間を系列に付ける
/// （グラフの帯が天体ごとに分かれる。#788）。地球の周回では地球の影だけ。
#[test]
fn orbit_time_series_name_the_body_that_casts_each_shadow() {
    let ids = [
        "power.energy_balance",
        "power.orbit_generation",
        "thermal.transient",
        "aocs.sensor_fov",
        "aocs.rw_unloading",
    ];
    let epoch: Vec<Op> = serde_json::from_value(json!([
        { "op": "set_setting", "path": "conditions.orbit.epoch",
          "value": { "type": "text", "value": "2035-08-19T00:00:00Z" } }
    ]))
    .expect("epoch edit");
    let casters = |ops: &[Op], id: &str| -> Vec<(String, bool)> {
        let run = analyze(id, ops.to_vec());
        assert_eq!(run.status, AnalysisRunStatus::Ok, "{id}: {:?}", run.error);
        let output = run.output.expect("output");
        let shadows = output["series"]["shadows"]
            .as_array()
            .unwrap_or_else(|| panic!("{id}: no shadows"));
        shadows
            .iter()
            .map(|s| {
                assert!(!s["outer"].as_array().unwrap().is_empty(), "{id}");
                (
                    s["caster"].as_str().unwrap().to_owned(),
                    s["central"].as_bool().unwrap(),
                )
            })
            .collect()
    };
    let lunar: Vec<Op> = lunar_ops().into_iter().chain(epoch).collect();
    for id in ids {
        assert_eq!(
            casters(&lunar, id),
            [("moon".to_owned(), true), ("earth".to_owned(), false)],
            "{id}"
        );
        assert_eq!(casters(&[], id), [("earth".to_owned(), true)], "{id}");
    }
}
