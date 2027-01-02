//! 空力・太陽輻射圧の面積と圧力中心に、関節の角度が入ること（#858）。デモ（fixtures/demo-6u）の追尾するパドルで確かめる。
//! 面積・腕・トルクの手計算は `sat_analysis` の `rw_unloading/geometry_tests.rs` にある。

use fune_model::Design;
use fune_model::value::{Quantity, Vector3};
use fune_projection::{Context, aocs};
use sat_analysis::aocs::RwUnloadingInput;
use std::path::Path;

fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root).unwrap().design
}

fn input(design: &Design) -> RwUnloadingInput {
    let resolved = fune_model::resolve(design);
    let ctx = Context::new(design, &resolved, Some("hot_imaging")).unwrap();
    aocs::rw_unloading(&ctx).expect("no missing input")
}

fn torque_areas(design: &Design) -> serde_json::Value {
    let input = serde_json::to_value(input(design)).unwrap();
    sat_analysis::catalog::run_json("aocs.rw_unloading", input).unwrap()["surfaces"].clone()
}

/// 箱は書かれた姿勢のまま渡り、関節は別に渡る。関節を消した設計とは、箱が同じで面積だけが変わる。
#[test]
fn a_tracking_joint_reaches_the_projected_areas() {
    let design = demo();
    let mut still = design.clone();
    for part in still.parts.values_mut() {
        part.joint = None;
    }

    let moving = input(&design).spacecraft.geometry.unwrap();
    let written = input(&still).spacecraft.geometry.unwrap();
    assert!(!moving.joints.is_empty());
    assert!(written.joints.is_empty());
    assert_eq!(
        serde_json::to_value(&moving.boxes).unwrap(),
        serde_json::to_value(&written.boxes).unwrap()
    );
    assert_ne!(torque_areas(&design), torque_areas(&still));
}

/// 面積と圧力中心がどちらも書かれていれば、書かれた値が優先で、箱も関節も渡さない。
#[test]
fn written_areas_and_offsets_leave_the_joints_out() {
    let mut design = demo();
    let offset = Vector3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
        unit: Some("mm".into()),
        frame: None,
    };
    let aocs = design.analysis.aocs.get_or_insert_default();
    aocs.aero_area = Some(Quantity::new(0.05, "m^2"));
    aocs.srp_area = Some(Quantity::new(0.05, "m^2"));
    aocs.cp_offset_aero = Some(offset.clone());
    aocs.cp_offset_srp = Some(offset);
    assert!(input(&design).spacecraft.geometry.is_none());
}

/// 駆動の反作用の入力（#859）は、追尾の関節が質量のある部品を動かすときだけ。部品は書かれた姿勢で全部渡り、
/// 角度を固定した関節や、関節の無い設計では渡さない。
#[test]
fn the_drive_reaction_needs_a_tracking_joint() {
    let design = demo();
    let drive = input(&design).joint_drive.expect("SAP_PY tracks the Sun");
    assert_eq!(drive.joints.len(), 1);
    assert!(drive.joints[0].parts.iter().any(|p| p == "SAP_PY"));
    let moving: Vec<&str> = drive
        .items
        .iter()
        .filter(|it| !it.moved_by.is_empty())
        .map(|it| it.id.as_str())
        .collect();
    assert!(moving.contains(&"SAP_PY"), "{moving:?}");
    assert!(moving.len() < drive.items.len());

    let mut fixed = design.clone();
    let mut still = design;
    for part in fixed.parts.values_mut() {
        if let Some(joint) = &mut part.joint {
            joint.law = fune_model::design::JointLaw::Fixed;
            joint.track = None;
        }
    }
    for part in still.parts.values_mut() {
        part.joint = None;
    }
    assert!(input(&fixed).joint_drive.is_none());
    assert!(input(&still).joint_drive.is_none());
}
