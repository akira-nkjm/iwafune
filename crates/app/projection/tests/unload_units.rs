//! `aocs.unload_time` の入力が、モードで使える台数（`active`）を見ること。
//! 使える台数が 0 のホイールは入れず、使えるアンロードの手段が残らなければ不足入力にする。

use fune_model::design::{Redundancy, StateAssign};
use fune_projection::Context;
use std::path::Path;

fn demo() -> fune_model::Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root)
        .expect("the demo should load")
        .design
}

/// モード MISSION（ケース hot_imaging のモード）の割り当てで、冷予備の部品 `id` の使える台数を 0 にする。
fn assign_none_active(design: &mut fune_model::Design, id: &str) {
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
        .insert(id.into(), assign);
}

/// 使える台数が 0 のホイールは、アンロード時間の入力にも入れない（最大の 1 台を決める値に使わない）。
#[test]
fn unload_time_leaves_out_a_wheel_with_no_units_in_use() {
    let mut design = demo();
    assign_none_active(&mut design, "RW_X");
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let input = fune_projection::aocs::unload_time(&ctx).unwrap();
    let ids: Vec<&str> = input.wheels.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, ["RW_Y", "RW_Z"]);
}

/// どの磁気トルカも使えず、スラスタも無ければ、空の判定（問題なし）ではなく不足入力になる。
#[test]
fn unload_time_without_any_unloading_means_is_missing_an_input() {
    let mut design = demo();
    for id in ["MTQ_X", "MTQ_Y", "MTQ_Z"] {
        assign_none_active(&mut design, id);
    }
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, Some("hot_imaging")).unwrap();
    let missing = fune_projection::aocs::unload_time(&ctx).unwrap_err();
    let reasons: Vec<String> = missing.into_vec().into_iter().map(|m| m.reason).collect();
    assert!(
        reasons
            .iter()
            .any(|r| r == "No magnetorquer or thruster in use in this mode"),
        "{reasons:?}"
    );
}
