//! 要素の軌道の数値伝播の力（#549 の段 3）: 抗力と太陽輻射圧は設計の機体の値（`orbit.decay` と同じ出どころ）で入り、
//! 値の足りない力だけが外れる（外した理由は記録され、`fune check` が情報として伝える）。

use fune_model::design::PropagatorKind;
use fune_model::value::Quantity;
use fune_model::{Design, Resolved};
use fune_projection::{Context, MissingInputs, PropagationLog, PropagationReport, project_json};
use sat_analysis::orbit::decay::{DEFAULT_DRAG_COEFFICIENT, OrbitDecayInput, drag_area_of};
use sat_analysis::structure::interference::InterferenceBox;
use sat_astro::force::{ForceConfig, ForceTerm, LeftOutReason};
use std::path::Path;

fn numerical_demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let mut design = fune_store::load(&root).expect("demo").design;
    design.conditions.orbit.as_mut().expect("orbit").propagator = Some(PropagatorKind::Numerical);
    design
}

/// 時系列の軌道を数値伝播にしたときの記録（力と、外した力）。
fn recorded(design: &Design) -> (ForceConfig, Vec<sat_astro::force::LeftOutForce>) {
    let resolved: Resolved = fune_model::resolve(design);
    let log = PropagationLog::new();
    let ctx = Context::bare(design, &resolved).with_propagation(Some(&log));
    ctx.case_trajectory(&mut MissingInputs::new())
        .expect("orbit");
    match log.report() {
        Some(PropagationReport::Numerical {
            forces, left_out, ..
        }) => (forces, left_out),
        other => panic!("{other:?}"),
    }
}

/// `orbit.decay` の入力から出した面積質量比と Cd（同じ出どころの確認）。
fn decay_values(design: &Design) -> (f64, f64) {
    let resolved: Resolved = fune_model::resolve(design);
    let ctx = Context::new(design, &resolved, Some("eclipse_worst")).expect("case");
    let json = project_json("orbit.decay", &ctx).expect("decay input");
    let input: OrbitDecayInput = serde_json::from_value(json).expect("typed input");
    let boxes: Vec<InterferenceBox> = input.body_boxes.clone();
    let area = drag_area_of(input.drag_area, &boxes, &input.joints)
        .expect("area")
        .area;
    (
        area.value() / input.mass.value(),
        input.drag_coefficient.unwrap_or(DEFAULT_DRAG_COEFFICIENT),
    )
}

/// 値がそろった設計: 抗力は `orbit.decay` と同じ質量・面積・Cd、太陽輻射圧は同じ面積質量比と `analysis.aocs.srp_coefficient`。外す力は無い。
#[test]
fn the_demo_carries_drag_and_srp_with_the_design_values() {
    let design = numerical_demo();
    let (forces, left_out) = recorded(&design);
    assert!(left_out.is_empty(), "{left_out:?}");
    let (area_to_mass, cd) = decay_values(&design);
    let drag = forces.drag.expect("drag");
    assert_eq!((drag.area_to_mass, drag.cd), (area_to_mass, cd));
    let srp = forces.srp.expect("srp");
    let cr = design
        .analysis
        .aocs
        .as_ref()
        .and_then(|a| a.srp_coefficient)
        .expect("the demo writes Cr");
    assert_eq!((srp.area_to_mass, srp.cr), (area_to_mass, cr));
    assert_eq!(
        forces.describe(),
        "J2 gravity, third bodies Sun and Moon, atmospheric drag, solar radiation pressure"
    );
}

/// Cd と Cr を書かなければ既定値（Cd は `orbit.decay` の既定、Cr は同じ場所の既定）が入る。
#[test]
fn unwritten_coefficients_take_the_defaults() {
    let mut design = numerical_demo();
    design.analysis.aocs = None;
    let (forces, left_out) = recorded(&design);
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(forces.drag.expect("drag").cd, DEFAULT_DRAG_COEFFICIENT);
    assert_eq!(
        forces.srp.expect("srp").cr,
        sat_analysis::orbit::decay::DEFAULT_REFLECTIVITY_COEFFICIENT
    );
}

/// 抗力の面積が無ければ抗力だけが外れる（太陽輻射圧は `analysis.aocs.srp_area` で残る）。理由が記録される。
#[test]
fn without_the_drag_area_drag_alone_is_left_out() {
    let mut design = numerical_demo();
    design
        .conditions
        .orbit
        .as_mut()
        .expect("orbit")
        .decay
        .get_or_insert_with(Default::default)
        .drag_area = Some(Quantity::new(0.0, "m^2"));
    design
        .analysis
        .aocs
        .get_or_insert_with(Default::default)
        .srp_area = Some(Quantity::new(0.05, "m^2"));
    let (forces, left_out) = recorded(&design);
    assert!(forces.drag.is_none() && forces.srp.is_some());
    assert_eq!(left_out.len(), 1);
    assert_eq!(left_out[0].term, ForceTerm::Drag);
    assert_eq!(left_out[0].reason, LeftOutReason::NoDragArea);
}

/// 質量の欄が空の部品があれば、部分合計を機体質量にせず、質量なしとして抗力と太陽輻射圧が外れる。
#[test]
fn a_partial_mass_total_is_not_used_as_the_craft_mass() {
    let mut design = numerical_demo();
    let item = design.catalog.get_mut("local/cam_ms_5m").expect("camera");
    item.attr.remove("mass").expect("the camera writes a mass");
    let (forces, left_out) = recorded(&design);
    assert!(forces.drag.is_none() && forces.srp.is_none());
    assert_eq!(left_out.len(), 2, "{left_out:?}");
    assert!(left_out.iter().all(|l| l.reason == LeftOutReason::NoMass));
}

/// 寸法の形が誤っている部品（`value.syntax`）があれば、その部品を除いた面積を使わず、面積なしとして抗力を外す。軌道を使う解析は止めない。
#[test]
fn a_malformed_part_size_leaves_out_the_drag_only() {
    use fune_model::design::EntityKey;
    let mut design = numerical_demo();
    let ept = design.parts.get_mut("EPT").expect("EPT");
    ept.attr.remove("size").expect("EPT writes a size");
    design
        .malformed_attrs
        .entry(EntityKey::Part("EPT".into()))
        .or_default()
        .insert("size".into());
    let (forces, left_out) = recorded(&design);
    assert!(forces.drag.is_none());
    let drag = left_out.iter().find(|l| l.term == ForceTerm::Drag);
    assert_eq!(drag.expect("drag").reason, LeftOutReason::NoDragArea);

    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("eclipse_worst")).expect("case");
    project_json("orbit.geometry", &ctx).expect("the orbit does not need the size");
    assert!(project_json("orbit.decay", &ctx).is_err());
}

/// 部品が無く質量も面積も無ければ、両方が外れて重力と第三体だけになる。伝播は数値のまま（誤りにしない）。
#[test]
fn without_any_part_both_forces_are_left_out() {
    let mut design = numerical_demo();
    design.parts.clear();
    let (forces, left_out) = recorded(&design);
    assert!(forces.drag.is_none() && forces.srp.is_none());
    assert_eq!(forces.describe(), "J2 gravity, third bodies Sun and Moon");
    assert_eq!(left_out.len(), 2);
}

/// `fune check`: 値がそろっていれば何も言わず、外す力があれば警告でなく情報（設計は有効）。
#[test]
fn check_reports_left_out_forces_as_information() {
    let diagnostics = |design: &Design| {
        let resolved: Resolved = fune_model::resolve(design);
        fune_projection::propagation_check::check(design, &resolved)
    };
    assert!(diagnostics(&numerical_demo()).is_empty());
    let mut design = numerical_demo();
    design.parts.clear();
    let found = diagnostics(&design);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, "propagation.force_left_out");
    assert_eq!(found[0].severity, fune_model::Severity::Info);
    assert!(
        found[0]
            .message
            .contains("atmospheric drag left out: no spacecraft mass")
    );
    assert!(
        found[0]
            .message
            .contains("solar radiation pressure left out: no spacecraft mass")
    );
}

/// 書かなければ（`j2`）力を作らず、何も記録しない。
#[test]
fn without_the_setting_nothing_is_built() {
    let mut design = numerical_demo();
    design.conditions.orbit.as_mut().expect("orbit").propagator = None;
    let resolved: Resolved = fune_model::resolve(&design);
    let log = PropagationLog::new();
    let ctx = Context::bare(&design, &resolved).with_propagation(Some(&log));
    ctx.case_trajectory(&mut MissingInputs::new())
        .expect("orbit");
    assert_eq!(log.report(), None);
}

/// 抗力の面積は関節の角度に従い、`orbit.decay` と数値伝播が同じ面積を使う。パドルを 90° に固定すると追尾の平均と違う面積になり、
/// 角度を読めない関節は、書かれた姿勢の面積で数えず、抗力を外す（`orbit.decay` は不足入力）。
#[test]
fn the_drag_area_follows_the_joints() {
    use fune_model::design::JointLaw;
    let tracked = numerical_demo();
    let mut fixed = tracked.clone();
    let set = |d: &mut Design, unit: &str| {
        let joint = d.parts.get_mut("SAP_PY").unwrap().joint.as_mut().unwrap();
        joint.law = JointLaw::Fixed;
        joint.angle = Some(Quantity {
            value: 90.0,
            unit: unit.to_owned(),
            from: None,
        });
    };
    set(&mut fixed, "deg");
    let area = |d: &Design| recorded(d).0.drag.expect("drag").area_to_mass;
    assert_eq!(area(&fixed), decay_values(&fixed).0);
    assert!((area(&fixed) / area(&tracked) - 1.0).abs() > 1e-4);

    let mut unreadable = tracked.clone();
    set(&mut unreadable, "m");
    let (forces, left_out) = recorded(&unreadable);
    assert!(forces.drag.is_none());
    assert_eq!(left_out[0].reason, LeftOutReason::NoDragArea);
    let resolved: Resolved = fune_model::resolve(&unreadable);
    let ctx = Context::new(&unreadable, &resolved, Some("eclipse_worst")).expect("case");
    assert!(project_json("orbit.decay", &ctx).is_err());
}
