//! タンクに搭載量（属性 `propellant_mass`）を書いたデモの確かめ: 列は乾燥質量 + 書いた搭載量から始まり、ウェット質量・質量バジェットの推薬・
//! 打ち上げ機の質量の確認が同じ搭載量を使う。満タン（80 mL × 1400 kg/m³ = 112 g）では、書かないときより重い質量から噴射するので同じ ΔV でも推薬が増える。

use fune_service::dto::{BudgetKind, BudgetPropellant, BudgetRequest, RunAnalysisRequest, Verdict};
use fune_service::{Workspace, analysis, budget};
use serde_json::{Value, json};
use std::path::Path;

fn demo() -> Workspace {
    Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
        .expect("demo")
}

fn write_load(grams: f64) -> Vec<fune_service::dto::Op> {
    serde_json::from_value(
        json!([{ "op": "set_value", "part": "XE_TANK", "attr": "propellant_mass",
        "value": { "type": "scalar", "data": { "value": grams, "unit": "g" } } }]),
    )
    .unwrap()
}

fn output(ws: &Workspace, id: &str, ops: Vec<fune_service::dto::Op>) -> Value {
    let req = RunAnalysisRequest {
        ops,
        ..RunAnalysisRequest::default()
    };
    let r = analysis::run_analysis(ws, id, &req).unwrap();
    assert!(r.missing.is_empty(), "{id}: {:?}", r.missing);
    r.output.unwrap()
}

fn f(v: &Value, key: &str) -> f64 {
    v[key].as_f64().unwrap_or_else(|| panic!("{key}: {v}"))
}

/// 満タンの搭載量: 積む量 = 112 g、ウェット質量 = 乾燥 + 0.112 kg、公称の列の初期質量も同じ。
/// 使った推薬は書かないとき（0.06526 kg）より多く（重い質量から同じ ΔV）、余りは「残り − 残留」で、容量いっぱいの余裕は 0（警告）。
#[test]
fn a_full_tank_starts_the_sequence_from_the_loaded_mass() {
    let ws = demo();
    let plain = output(&ws, "propulsion.propellant", Vec::new());
    let full = output(&ws, "propulsion.propellant", write_load(112.0));
    let dry = f(&full, "dry_mass");
    assert_eq!(full["load_basis"], "written");
    assert!((f(&full, "loaded_propellant") - 0.112).abs() < 1e-12);
    assert!((f(&full, "wet_mass") - (dry + 0.112)).abs() < 1e-12);
    assert!(f(&full, "usable_propellant") > f(&plain, "usable_propellant"));
    let remaining = 0.112 - f(&full, "usable_propellant");
    assert!((f(&full, "remaining_propellant") - remaining).abs() < 1e-12);
    let surplus = remaining - f(&full, "residual_propellant");
    assert!((f(&full, "usable_surplus") - surplus).abs() < 1e-12);
    // 最後のマヌーバのあとの質量 = 乾燥 + 残り
    let draws = full["maneuver_draws"].as_array().unwrap();
    assert!((f(&draws[0], "mass_before") - (dry + 0.112)).abs() < 1e-12);
    let last = draws.last().unwrap();
    assert!((f(last, "mass_after") - (dry + remaining)).abs() < 1e-12);
    assert!((f(&last["tanks"][0], "remaining_propellant") - remaining).abs() < 1e-12);
    // 容量は 112 g で満タン: 容積の余裕 0（警告）、割合 1
    let tank = &full["tanks"][0];
    assert!((f(tank, "fill_ratio") - 1.0).abs() < 1e-12);
    let group_check = &full["groups"][0]["checks"][0];
    assert_eq!(group_check["key"], "tank_volume");
    assert_eq!(group_check["verdict"], "warning");
    // 公称の列（propulsion.maneuvers）も同じ質量から始まる
    let m = output(&ws, "propulsion.maneuvers", write_load(112.0));
    assert!((f(&m, "initial_mass") - (dry + 0.112)).abs() < 1e-12);
}

/// 質量バジェットの推薬の行は書いた搭載量（積む量 112 g）、容量は 112 g、乾燥は変わらない。
#[test]
fn the_mass_budget_counts_the_written_load() {
    let ws = demo();
    let req = BudgetRequest {
        case: None,
        ops: write_load(112.0),
    };
    let v = budget::budget(&ws, BudgetKind::Mass, &req).unwrap();
    let plain = budget::budget(
        &ws,
        BudgetKind::Mass,
        &BudgetRequest {
            case: None,
            ops: Vec::new(),
        },
    )
    .unwrap();
    let Some(BudgetPropellant::Counted {
        loaded, wet, tanks, ..
    }) = &v.propellant
    else {
        panic!("{:?}", v.propellant);
    };
    assert!((loaded.si - 0.112).abs() < 1e-12);
    assert!((tanks[0].loaded.si - 0.112).abs() < 1e-12);
    assert!((tanks[0].capacity.as_ref().unwrap().si - 0.112).abs() < 1e-12);
    let dry = v.total.as_ref().unwrap().si;
    assert!((dry - plain.total.as_ref().unwrap().si).abs() < 1e-15);
    assert!((wet.total.si - (dry + 0.112)).abs() < 1e-12);
    assert_eq!(wet.verdict, Some(Verdict::Ok));
}

/// 容量（112 g）を超える搭載量は、容積の違反（タンクの行の判定にも出る）。
#[test]
fn a_load_above_the_capacity_is_a_violation_in_the_demo() {
    let ws = demo();
    let out = output(&ws, "propulsion.propellant", write_load(140.0));
    let c = &out["groups"][0]["checks"][0];
    assert_eq!(c["key"], "tank_volume");
    assert_eq!(c["verdict"], "violation");
    assert!((c["margin"].as_f64().unwrap() - (112.0 / 140.0 - 1.0)).abs() < 1e-12);
}

/// 足りない搭載量（50 g）は、完了できない最初のマヌーバを示す違反。
#[test]
fn a_short_load_in_the_demo_names_the_maneuver() {
    let ws = demo();
    let out = output(&ws, "propulsion.propellant", write_load(50.0));
    let c = out["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["key"] == "propellant_exhausted")
        .expect("exhausted");
    assert_eq!(c["verdict"], "violation");
    assert!(c["message"].as_str().unwrap().contains("DEORBIT"), "{c}");
}
