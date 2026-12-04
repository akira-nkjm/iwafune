//! 日付つきの地球 → 月の遷移（`[transfer]`）を service 経由で: 検査は親子の天体を受け付け（`maneuver.transfer_bodies` を出さない）、
//! `propulsion.maneuvers` と `propulsion.dv_budget` は両端の噴射を数え、多体の確認（太陽と惑星の巡航）は対象外で空。
//! 数値の検証は sat-astro（`transfer::child`）にある。
use fune_model::design::{
    CentralBodyKind, Maneuver, ManeuverCategory, ManeuverConstraints, ManeuverMethod,
    ManeuverTarget, ManeuverTransfer,
};
use fune_model::value::Quantity;
use fune_service::dto::{AnalysisRunStatus, Op, RunAnalysisRequest};
use fune_service::{Workspace, analysis, preview};
use std::path::Path;

fn demo() -> Workspace {
    Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
        .unwrap()
}

fn moon_maneuver() -> Maneuver {
    Maneuver {
        id: "LOI".into(),
        label: None,
        category: ManeuverCategory::Insertion,
        method: ManeuverMethod::Impulsive,
        thruster: Some("EPT".into()),
        after: Some("DEORBIT".into()),
        via_altitude: None,
        delta_v: None,
        target: ManeuverTarget {
            body: Some(CentralBodyKind::Moon),
            altitude: Some(Quantity::new(100.0, "km")),
            ..ManeuverTarget::default()
        },
        constraints: ManeuverConstraints::default(),
        transfer: Some(ManeuverTransfer {
            departure: Some("2030-01-10T00:00:00Z".into()),
            arrival: Some("2030-01-14T00:00:00Z".into()),
            departure_by: None,
            flybys: Vec::new(),
        }),
    }
}

fn request() -> RunAnalysisRequest {
    RunAnalysisRequest {
        ops: vec![Op::CreateManeuver {
            maneuver: moon_maneuver(),
        }],
        ..Default::default()
    }
}

#[test]
fn the_check_accepts_a_body_and_its_moon() {
    let s = preview::snapshot_with(&demo(), &request().ops).unwrap();
    let codes: Vec<_> = s
        .diagnostics
        .iter()
        .map(|d| d.diagnostic.code.as_str())
        .collect();
    assert!(!codes.contains(&"maneuver.transfer_bodies"), "{codes:?}");
    assert!(
        !codes.iter().any(|c| c.starts_with("maneuver.transfer_")),
        "{codes:?}"
    );
}

#[test]
fn the_maneuvers_and_the_budget_count_both_burns() {
    let ws = demo();
    let m = analysis::run_analysis(&ws, "propulsion.maneuvers", &request()).unwrap();
    assert_eq!(m.status, AnalysisRunStatus::Ok, "{:?}", m.error);
    let out = m.output.unwrap();
    let loi = out["maneuvers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == "LOI")
        .expect("LOI");
    assert_eq!(loi["burns"].as_array().unwrap().len(), 2);
    assert_eq!(loi["dated_transfer"]["maneuver"], "LOI");
    let b = analysis::run_analysis(&ws, "propulsion.dv_budget", &request()).unwrap();
    assert_eq!(b.status, AnalysisRunStatus::Ok, "{:?}", b.error);
    assert_eq!(
        b.output.unwrap()["dated_transfers"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // 多体の確認は太陽と惑星の巡航の確認で、月の遷移は対象外（空。誤りでも不足でもない）
    let t = analysis::run_analysis(&ws, "propulsion.transfer_check", &request()).unwrap();
    assert_eq!(t.status, AnalysisRunStatus::Ok, "{:?}", t.error);
    assert_eq!(t.output.unwrap()["transfers"].as_array().unwrap().len(), 0);
}
