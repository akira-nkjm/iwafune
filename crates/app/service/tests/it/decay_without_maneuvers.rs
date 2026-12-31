//! マヌーバが無い推進系の設計でも `orbit.decay` が止まらないことの確かめ: 抗力の質量は部品の乾燥質量（タンクの書いた搭載量で変わらない）で、
//! 抗力係数・面積から決まる弾道係数 m/(Cd·A) を手計算と比べる。タンクに搭載量があるか無いかは判定で知らせ、
//! マヌーバがある設計（デモ）には判定を足さない。

use fune_service::dto::{RunAnalysisRequest, Verdict};
use fune_service::{Workspace, analysis};
use serde_json::{Value, json};
use std::path::Path;

fn demo() -> Workspace {
    Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
        .expect("demo")
}

/// デモのマヌーバをすべて消す（`ops` は保存せず当てるだけ）。タンクに搭載量を書く場合は `grams` を渡す。
fn without_maneuvers(grams: Option<f64>) -> Vec<fune_service::dto::Op> {
    let mut ops = vec![
        json!({ "op": "remove_maneuver", "id": "RAISE" }),
        json!({ "op": "remove_maneuver", "id": "DEORBIT" }),
    ];
    if let Some(g) = grams {
        ops.push(
            json!({ "op": "set_value", "part": "XE_TANK", "attr": "propellant_mass",
            "value": { "type": "scalar", "data": { "value": g, "unit": "g" } } }),
        );
    }
    serde_json::from_value(Value::Array(ops)).unwrap()
}

fn decay(ws: &Workspace, ops: Vec<fune_service::dto::Op>) -> fune_service::dto::AnalysisRunResult {
    let req = RunAnalysisRequest {
        ops,
        ..RunAnalysisRequest::default()
    };
    analysis::run_analysis(ws, "orbit.decay", &req).unwrap()
}

fn unplanned(r: &fune_service::dto::AnalysisRunResult) -> Option<&fune_service::dto::CheckView> {
    r.checks
        .iter()
        .find(|c| c.key == "station_keeping_unplanned")
}

fn mass_of(r: &fune_service::dto::AnalysisRunResult) -> f64 {
    r.input.as_ref().unwrap()["mass"].as_f64().unwrap()
}

/// 搭載量もマヌーバも無いタンク: 止まらず走り、そのタンクを名指す注意が出る。弾道係数の質量は乾燥質量。
#[test]
fn a_tank_without_a_load_or_maneuvers_runs_and_is_named() {
    let ws = demo();
    let r = decay(&ws, without_maneuvers(None));
    assert!(r.missing.is_empty(), "{:?}", r.missing);
    let c = unplanned(&r).expect("check");
    assert_eq!(c.verdict, Verdict::Warning);
    assert!(c.message.contains("XE_TANK"), "{}", c.message);
    assert!(c.message.contains("0 kg"), "{}", c.message);
    // m / (Cd·A): 乾燥質量 5.548 kg、Cd 2.2、面積 0.107722 m²（パドルの関節の範囲 ±90° での平均。書かれた姿勢では 0.108376）。
    // 左辺は解析が実際に使った Cd・面積（`used`）、右辺は手計算の値。使った Cd が 2.2 でなければ落ちる
    let used = &r.output.as_ref().unwrap()["used"];
    let (cd, area) = (
        used["drag_coefficient"].as_f64().unwrap(),
        used["drag_area"].as_f64().unwrap(),
    );
    assert_eq!(cd, 2.2);
    assert!((mass_of(&r) - 5.548).abs() < 1e-9);
    assert!((mass_of(&r) / (cd * area) - 5.548 / (2.2 * 0.107_722_295_176_886_29)).abs() < 1e-9);
}

/// 搭載量を書いたタンク: 走り、注意ではなく書いた量を知らせる。質量は書いた量で変わらない（乾燥質量のまま）。
#[test]
fn a_written_load_is_reported_and_leaves_the_drag_mass_unchanged() {
    let ws = demo();
    let plain = decay(&ws, without_maneuvers(None));
    let r = decay(&ws, without_maneuvers(Some(60.0)));
    assert!(r.missing.is_empty(), "{:?}", r.missing);
    let c = unplanned(&r).expect("check");
    assert_eq!(c.verdict, Verdict::Ok);
    assert!(c.message.contains("60.0 g"), "{}", c.message);
    assert_eq!(mass_of(&r), mass_of(&plain));
}

/// マヌーバがある設計（デモ）は今までどおり: 判定は足されず、軌道維持の ΔV を求める。
#[test]
fn a_design_with_maneuvers_is_unchanged() {
    let ws = demo();
    let r = decay(&ws, Vec::new());
    assert!(r.missing.is_empty(), "{:?}", r.missing);
    assert!(unplanned(&r).is_none());
    let used = &r.output.as_ref().unwrap()["used"];
    assert!(used["propulsion_delta_v"].as_f64().unwrap() > 100.0);
}
