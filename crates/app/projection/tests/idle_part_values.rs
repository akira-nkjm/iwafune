//! AOCS の射影は、モードで使える台数が 0 の部品の値を読まない（`docs/analyses/aocs.md` の除外の規則）。
//! 使わない部品の値が欠けていても、使う部品がそろっていれば解析を止めない。スラスタは蝕の割り当ても見る。

use fune_model::design::{Redundancy, StateAssign};
use fune_projection::Context;
use std::path::Path;

fn demo() -> fune_model::Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root)
        .expect("the demo should load")
        .design
}

/// 部品 `from` の複製 `id` を足し、属性 `attr` を数値として読めない値（文字列）にする。
fn clone_with_unreadable(design: &mut fune_model::Design, from: &str, id: &str, attr: &str) {
    use fune_model::value::{Authored, Value};
    let mut p = design.parts[from].clone();
    p.id = id.into();
    p.attr
        .insert(attr.into(), Authored::bare(Value::Text("unknown".into())));
    design.parts.insert(id.into(), p);
}

/// 部品 `id` を員数 2 の冷予備にし、MISSION（ケース hot_imaging のモード）の割り当て `assign` の使える台数を 0 にする。
fn idle_in_mission(design: &mut fune_model::Design, id: &str) -> StateAssign {
    let p = design.parts.get_mut(id).unwrap();
    p.count = 2;
    p.redundancy = Redundancy::Cold;
    let mut assign = StateAssign::new("off");
    assign.active = Some(0);
    design
        .modes
        .get_mut("MISSION")
        .unwrap()
        .states
        .insert(id.into(), assign.clone());
    assign
}

fn reasons(missing: fune_projection::MissingInputs) -> Vec<String> {
    missing.into_vec().into_iter().map(|m| m.reason).collect()
}

/// 使える台数が 0 のホイールの値が読めなくても、RW の評価とアンロード時間は使うホイールで進む。
#[test]
fn an_idle_wheel_with_an_unreadable_value_does_not_stop_the_analyses() {
    let mut design = demo();
    clone_with_unreadable(&mut design, "RW_X", "RW_X2", "max_torque");
    idle_in_mission(&mut design, "RW_X2");
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let rw = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION"))
        .map_err(reasons)
        .unwrap();
    let ids: Vec<&str> = rw.wheels.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, ["RW_X", "RW_Y", "RW_Z"]);
    fune_projection::aocs::unload_time(&ctx)
        .map_err(reasons)
        .unwrap();
}

/// 使える台数が 0 の磁気トルカの値が読めなくても、アンロード時間は使う磁気トルカで進む。
#[test]
fn an_idle_magnetorquer_with_an_unreadable_value_does_not_stop_unload_time() {
    let mut design = demo();
    clone_with_unreadable(&mut design, "MTQ_X", "MTQ_X2", "max_dipole");
    idle_in_mission(&mut design, "MTQ_X2");
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let input = fune_projection::aocs::unload_time(&ctx)
        .map_err(reasons)
        .unwrap();
    let ids: Vec<&str> = input.magnetorquers.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["MTQ_X", "MTQ_Y", "MTQ_Z"]);
}

/// 日照中も蝕の中も使える台数が 0 のスラスタは、値（推力・比推力・向き）が無くても解析を止めない。
/// 蝕の上書きで噴射するスラスタは除かず、値の不足を報告する。
#[test]
fn an_idle_thruster_is_left_out_unless_it_fires_in_eclipse() {
    let mut design = demo();
    let mut p = design.parts["RW_X"].clone();
    p.id = "THR_IDLE".into();
    p.catalog = None;
    p.kind = Some("thruster".into());
    p.ports.clear();
    design.parts.insert("THR_IDLE".into(), p);
    let assign = idle_in_mission(&mut design, "THR_IDLE");
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let rw = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION"))
        .map_err(reasons)
        .unwrap();
    assert!(rw.rcs.is_none());
    fune_projection::aocs::unload_time(&ctx)
        .map_err(reasons)
        .unwrap();

    // 蝕の中では 1 台が噴射する: 値の不足は不足入力のまま
    let mut firing = assign;
    firing.active = Some(1);
    firing.duty.insert("on".to_owned(), 0.2);
    design
        .modes
        .get_mut("MISSION")
        .unwrap()
        .eclipse
        .insert("THR_IDLE".into(), firing);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let missing = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION")).unwrap_err();
    let reasons = reasons(missing);
    assert!(
        reasons.iter().any(|r| r.contains("Thruster values")),
        "{reasons:?}"
    );
}

/// 員数 2 の warm で稼働 0 台のスラスタの割り当てが不正（基本状態 off に duty.on > 1）なら、使える台数が 0 とは決めず、診断に渡す（部品を黙って除かない）。
#[test]
fn a_thruster_with_an_invalid_assignment_is_not_treated_as_idle() {
    use fune_model::design::Redundancy;
    let mut design = demo();
    let mut p = design.parts["RW_X"].clone();
    p.id = "THR_BAD".into();
    p.catalog = None;
    p.kind = Some("thruster".into());
    p.ports.clear();
    p.count = 2;
    p.redundancy = Redundancy::Warm;
    design.parts.insert("THR_BAD".into(), p);
    let mut assign = StateAssign::new("off");
    assign.active = Some(0);
    assign.spare_state = Some("on".into());
    assign.duty.insert("on".to_owned(), 1.2);
    design
        .modes
        .get_mut("MISSION")
        .unwrap()
        .states
        .insert("THR_BAD".into(), assign);
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let Err(missing) = fune_projection::aocs::rw_unloading_for_mode(&ctx, Some("MISSION")) else {
        panic!("the invalid assignment should not be projected");
    };
    let reasons = reasons(missing);
    assert!(
        reasons.iter().any(|r| r.contains("Thruster values")),
        "{reasons:?}"
    );
}

/// 磁気トルカの値（向き）が読めないために集められないのは、使う手段が無いことではない。「使う手段なし」の不足入力は足さない。
#[test]
fn an_unreadable_magnetorquer_is_not_reported_as_no_unloading_means() {
    use fune_model::value::{Authored, Value};
    let mut design = demo();
    for id in ["MTQ_X", "MTQ_Y", "MTQ_Z"] {
        design
            .parts
            .get_mut(id)
            .unwrap()
            .attr
            .insert("axis".into(), Authored::bare(Value::Text("unknown".into())));
    }
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let missing = fune_projection::aocs::unload_time(&ctx).unwrap_err();
    let reasons = reasons(missing);
    assert!(!reasons.is_empty());
    assert!(
        !reasons.iter().any(|r| r.contains("in use in this mode")),
        "{reasons:?}"
    );
}
