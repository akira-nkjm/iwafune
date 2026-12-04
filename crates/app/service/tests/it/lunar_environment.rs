//! 月周回の設計に対する環境モデルの判定を、サービスの解析出力で確かめる。

use fune_service::dto::{AnalysisRunResult, AnalysisRunStatus, RunAnalysisRequest, Verdict};
use fune_service::{Workspace, analysis};
use serde_json::json;
use std::path::Path;

fn analyze_lunar_demo(id: &str) -> AnalysisRunResult {
    let ws =
        Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
            .expect("demo");
    let ops = serde_json::from_value(json!([
        { "op": "set_setting", "path": "conditions.orbit.sun_synchronous", "value": null },
        { "op": "set_setting", "path": "conditions.orbit.inclination",
          "value": { "type": "quantity", "value": { "value": 90.0, "unit": "deg" } } },
        { "op": "set_setting", "path": "conditions.orbit.altitude",
          "value": { "type": "quantity", "value": { "value": 100.0, "unit": "km" } } },
        { "op": "set_setting", "path": "conditions.orbit.central",
          "value": { "type": "text", "value": "moon" } }
    ]))
    .expect("orbit edits");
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
