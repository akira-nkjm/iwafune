//! 関節の組み合わせの走査のテスト。手計算（重心の位置）・連鎖の順・間引いた格子の探し直し・関節 1 つの不変を確かめる。

use super::*;
use crate::structure::joint_range::is_coarsened;
use std::f64::consts::{FRAC_PI_2, PI};

fn mass(id: &str, mass: f64, position: Vec3, moved_by: &[&str]) -> MassPropertiesItem {
    MassPropertiesItem {
        id: id.to_owned(),
        mass: Qty::from_raw(mass),
        count: 1,
        position,
        size: Some(Vec3::new(0.1, 0.2, 0.3)),
        orientation: None,
        inertia: None,
        shape: Default::default(),
        moved_by: moved_by.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn joint(id: &str, axis: Vec3, pivot: Vec3, range: Option<[f64; 2]>) -> MassPropertiesJoint {
    MassPropertiesJoint {
        id: id.to_owned(),
        axis,
        pivot,
        range: range.map(|r| r.map(Qty::from_raw)),
    }
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9 * b.abs().max(1.0), "{a} vs {b}");
}

/// 機体 9 kg が原点、1 kg の翼が (±2, 0, 0) にあり、それぞれ原点を通る z 軸まわりに全周回る（合計 11 kg）。
fn wings() -> (Vec<MassPropertiesItem>, Vec<MassPropertiesJoint>) {
    (
        vec![
            mass("bus", 9.0, Vec3::ZERO, &[]),
            mass("a", 1.0, Vec3::new(2.0, 0.0, 0.0), &["ja"]),
            mass("b", 1.0, Vec3::new(-2.0, 0.0, 0.0), &["jb"]),
        ],
        vec![
            joint("ja", Vec3::Z, Vec3::ZERO, None),
            joint("jb", Vec3::Z, Vec3::ZERO, None),
        ],
    )
}

/// 重心の y は、片方だけ回すと 2/11 m まで、両方が +y を向くと 4/11 m。そのときの角度は a が +90°、b が −90°。
#[test]
fn two_wings_move_the_centre_of_mass_twice_as_far_as_one() {
    let (items, joints) = wings();
    let c = joint_combination(&items, &joints).unwrap().unwrap();
    assert_eq!(c.joints, ["ja", "jb"]);
    close(c.center_of_mass.max.y, 4.0 / 11.0);
    close(c.center_of_mass.min.y, -4.0 / 11.0);
    let angles = &c.center_of_mass.max_angles[1];
    close(angles[0].value(), FRAC_PI_2);
    close(angles[1].value(), -FRAC_PI_2);
    assert!(!is_coarsened(c.angle_step.value()));
    // 書かれた姿勢 1 + 関節ごと 73 × 2 + 直積 73²
    assert_eq!(c.samples, 1 + 2 * 73 + 73 * 73);
}

/// 連鎖: 親は原点、子は (1, 0, 0) の z 軸（どちらも 0 から 90°）、先端の 1 kg は (2, 0, 0)。先端は
/// (cos α + cos(α+β), sin α + sin(α+β)) にあり、x の最小は α = β = 90° の −1（片方だけでは 0）、y は負にならない
/// （重ねる順を逆にすると負になる）。機体 1 kg が原点にあるので重心はその半分。
#[test]
fn a_chain_turns_the_child_first() {
    let range = Some([0.0, FRAC_PI_2]);
    let items = [
        mass("bus", 1.0, Vec3::ZERO, &[]),
        mass("tip", 1.0, Vec3::new(2.0, 0.0, 0.0), &["child", "parent"]),
    ];
    let joints = [
        joint("child", Vec3::Z, Vec3::X, range),
        joint("parent", Vec3::Z, Vec3::ZERO, range),
    ];
    let c = joint_combination(&items, &joints).unwrap().unwrap();
    close(c.center_of_mass.min.x, -0.5);
    close(c.center_of_mass.min.y, 0.0);
    for a in &c.center_of_mass.min_angles[0] {
        close(a.value(), FRAC_PI_2);
    }
}

/// 上限のために粗くした格子でも、探し直した最大・最小は 5° の格子をすべて評価したものと同じ（この例では山が 1 つ）。
#[test]
fn a_thinned_grid_is_refined_to_the_full_grid() {
    let (items, joints) = wings();
    let full = search(&items, &joints, MAX_COMBINATIONS).unwrap().unwrap();
    let thin = search(&items, &joints, 100).unwrap().unwrap();
    assert!(is_coarsened(thin.angle_step.value()));
    let pairs = [
        (&full.center_of_mass, &thin.center_of_mass),
        (&full.inertia_diagonal, &thin.inertia_diagonal),
    ];
    for (a, b) in pairs {
        assert!((a.max - b.max).norm() < 1e-9 && (a.min - b.min).norm() < 1e-9);
    }
    close(
        thin.largest_principal_spread.spread.value(),
        full.largest_principal_spread.spread.value(),
    );
}

/// 関節が多くても上限の中で終わり、4 つなら格子を粗くする。書かれた角度 0 が範囲の外でも候補に残る。
#[test]
fn many_joints_stay_within_the_limit() {
    let mut items = vec![mass("bus", 9.0, Vec3::ZERO, &[])];
    let mut joints = Vec::new();
    for k in 0..4 {
        let id = format!("j{k}");
        items.push(mass(&id, 1.0, Vec3::new(1.0, 0.0, 0.0), &[&id]));
        let range = (k == 0).then_some([FRAC_PI_2, PI]);
        joints.push(joint(&id, Vec3::Z, Vec3::ZERO, range));
    }
    let c = joint_combination(&items, &joints).unwrap().unwrap();
    assert!(is_coarsened(c.angle_step.value()));
    // どれも +x を向くのが書かれた姿勢: 重心の x は 4/13
    close(c.center_of_mass.max.x, 4.0 / 13.0);
    close(c.center_of_mass.min.x, -4.0 / 13.0);
}

#[test]
fn one_joint_has_nothing_to_combine() {
    let (items, joints) = wings();
    assert!(joint_combination(&items, &joints[..1]).unwrap().is_none());
    assert!(joint_combination(&items[..2], &joints).unwrap().is_none());
}
