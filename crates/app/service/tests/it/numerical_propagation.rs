//! 要素の軌道の `propagator = "numerical"`（#549 の段 2）を、サービスの結果で確かめる: 時系列の解析は数値伝播を使ったことを
//! 判定 `orbit_propagation` で伝え、季節・高度低下は解析的なままだと伝える。換算できない軌道は理由つきの警告。書かなければ判定を足さない。

use fune_service::dto::{AnalysisRunResult, RunAnalysisRequest, Verdict};
use fune_service::{Workspace, analysis};
use serde_json::{Value, json};
use std::path::Path;

fn demo() -> Workspace {
    Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
        .expect("demo")
}

fn ops(items: Value) -> Vec<fune_service::dto::Op> {
    serde_json::from_value(items).expect("ops")
}

fn numerical() -> Vec<fune_service::dto::Op> {
    ops(
        json!([{ "op": "set_setting", "path": "conditions.orbit.propagator",
        "value": { "type": "text", "value": "numerical" } }]),
    )
}

fn run(ws: &Workspace, id: &str, ops: Vec<fune_service::dto::Op>) -> AnalysisRunResult {
    let req = RunAnalysisRequest {
        ops,
        ..RunAnalysisRequest::default()
    };
    analysis::run_analysis(ws, id, &req).expect("run")
}

fn note(r: &AnalysisRunResult) -> Option<&fune_service::dto::CheckView> {
    r.checks.iter().find(|c| c.key == "orbit_propagation")
}

/// 時系列の解析は、プロパゲータと力（設計の機体の値の抗力・太陽輻射圧を含む）を名指す ok の判定を持つ。
#[test]
fn time_series_results_name_the_propagator_and_the_forces() {
    let ws = demo();
    for id in [
        "power.orbit_generation",
        "thermal.transient",
        "comm.visibility",
    ] {
        let r = run(&ws, id, numerical());
        let c = note(&r).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(c.verdict, Verdict::Ok, "{id}");
        assert!(c.message_en.as_deref().is_some_and(|m| {
            m.contains("propagator = \"numerical\"")
                && m.contains("J2 gravity, third bodies Sun and Moon, atmospheric drag, solar radiation pressure")
        }));
    }
}

/// 季節解析・高度低下は解析的なままで、そのことを伝える（入力の軌道は `j2` のまま）。
#[test]
fn long_span_results_say_they_stay_analytic() {
    let ws = demo();
    for id in ["orbit.eclipse_season", "orbit.decay"] {
        let r = run(&ws, id, numerical());
        let c = note(&r).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(c.verdict, Verdict::Ok, "{id}");
        assert!(
            c.message_en
                .as_deref()
                .is_some_and(|m| m.contains("propagates the written mean elements analytically")),
            "{id}"
        );
    }
}

/// 書かなければ判定は付かない（今までと同じ結果）。
#[test]
fn without_the_setting_no_note_is_added() {
    let ws = demo();
    for id in ["power.orbit_generation", "orbit.eclipse_season"] {
        assert!(note(&run(&ws, id, Vec::new())).is_none(), "{id}");
    }
}

/// 臨界傾斜角の軌道は換算できず、J2 のまま。解析は失敗せず、理由つきの警告を持つ。
#[test]
fn a_critical_inclination_falls_back_with_a_warning() {
    let ws = demo();
    let mut all = numerical();
    all.extend(ops(json!([
        { "op": "set_setting", "path": "conditions.orbit.sun_synchronous",
          "value": { "type": "bool", "value": false } },
        { "op": "set_setting", "path": "conditions.orbit.inclination",
          "value": { "type": "quantity", "value": { "value": 63.4349, "unit": "deg" } } }
    ])));
    let r = run(&ws, "power.orbit_generation", all);
    assert!(r.error.is_none(), "{:?}", r.error);
    let c = note(&r).expect("note");
    assert_eq!(c.verdict, Verdict::Warning);
    assert!(
        c.message_en
            .as_deref()
            .is_some_and(|m| m.contains("critical inclination") && m.contains("j2")),
        "{c:?}"
    );
}

/// 値が足りず外した力は、判定の文に理由つきで残る（黙って外さない）。月の周回は大気のモデルが無く、抗力だけが外れる。
#[test]
fn a_force_left_out_is_named_with_its_reason() {
    let ws = demo();
    let mut all = numerical();
    all.extend(ops(json!([
        { "op": "set_setting", "path": "conditions.orbit.central",
          "value": { "type": "text", "value": "moon" } },
        { "op": "set_setting", "path": "conditions.orbit.ltdn", "value": null },
        { "op": "set_setting", "path": "conditions.orbit.sun_synchronous",
          "value": { "type": "bool", "value": false } },
        { "op": "set_setting", "path": "conditions.orbit.inclination",
          "value": { "type": "quantity", "value": { "value": 80.0, "unit": "deg" } } }
    ])));
    let r = run(&ws, "power.orbit_generation", all);
    assert!(r.error.is_none(), "{:?}", r.error);
    let c = note(&r).expect("note");
    assert_eq!(c.verdict, Verdict::Ok);
    let en = c.message_en.as_deref().unwrap_or_default();
    assert!(en.contains("solar radiation pressure"), "{en}");
    assert!(
        en.contains(
            "atmospheric drag left out: the atmosphere model covers orbits about the Earth only"
        ),
        "{en}"
    );
    assert!(
        c.message
            .contains("大気抵抗（大気のモデルは地球の軌道だけ）"),
        "{}",
        c.message
    );
}
