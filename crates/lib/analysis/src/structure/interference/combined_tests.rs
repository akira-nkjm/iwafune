//! 関節を同時に動かした干渉のテスト。関節 1 つずつでは届かない組・連鎖・固定の関節・間引いた格子・関節 1 つの不変。

use super::*;
use crate::spec::Verdict;
use crate::structure::acknowledged::Acknowledgement;
use crate::structure::joint_range::is_coarsened;

const DEG: f64 = std::f64::consts::PI / 180.0;

fn solid(id: &str, center: [f64; 3], size: [f64; 3]) -> InterferenceBox {
    InterferenceBox {
        id: id.to_owned(),
        count: 1,
        position: Vec3::new(center[0], center[1], center[2]),
        orientation: Quat::IDENTITY,
        size: Vec3::new(size[0], size[1], size[2]),
        mount_ancestors: Vec::new(),
    }
}

/// z 軸まわりの関節（支点は x 軸の上。範囲は度）。
fn hinge(id: &str, x: f64, range: [f64; 2], moves: &[&str]) -> SweptJoint {
    SweptJoint {
        id: id.to_owned(),
        axis: Vec3::Z,
        pivot: Vec3::new(x, 0.0, 0.0),
        range: Some(range.map(|d| Qty::from_raw(d * DEG))),
        fixed_angle: None,
        moves: moves.iter().map(|m| (*m).to_owned()).collect(),
    }
}

fn input(boxes: Vec<InterferenceBox>, joints: Vec<SweptJoint>) -> InterferenceInput {
    InterferenceInput {
        boxes,
        unsized_parts: Vec::new(),
        tolerance: None,
        acknowledged: Vec::new(),
        joints,
    }
}

/// 長さ 1 m の 2 本の板が、x = 0 と x = 1.4 m から +y へ立ち、互いのほうへ 60° まで倒れる。片方だけでは先端が
/// sin 60° = 0.87 m までしか届かず、2 本が倒れると中央（x = 0.7 m、sin θ > 0.7 で 45° 以上）で交わる。
fn two_flaps() -> InterferenceInput {
    input(
        vec![
            solid("A", [0.0, 0.5, 0.0], [0.02, 1.0, 0.2]),
            solid("B", [1.4, 0.5, 0.0], [0.02, 1.0, 0.2]),
        ],
        vec![
            hinge("A", 0.0, [-60.0, 0.0], &["A"]),
            hinge("B", 1.4, [0.0, 60.0], &["B"]),
        ],
    )
}

fn check<'a>(out: &'a InterferenceOutput, key: &str) -> &'a Check {
    out.checks.iter().find(|c| c.key == key).expect("check")
}

#[test]
fn two_flaps_meet_only_when_both_turn() {
    let out = Interference::run(&two_flaps()).unwrap();
    assert!(out.overlaps.is_empty());
    let pair = &out.joint_overlaps[0];
    assert!(pair.by_joint.is_empty() && !pair.at_written_pose);
    let c = pair.joints_combined.as_ref().unwrap();
    assert_eq!(pair.worst_depth(), c.worst_depth.value());
    let angle = |id: &str| {
        let a = c.angles.iter().find(|a| a.joint == id).unwrap();
        a.angle.value() / DEG
    };
    assert!(angle("A") < -40.0 && angle("B") > 40.0);
    let summary = out.joint_combination.as_ref().unwrap();
    assert_eq!((summary.pairs, summary.samples), (1, 13 * 13));
    let warning = check(&out, "overlap:A:B");
    assert_eq!(warning.verdict, Verdict::Warning);
    assert!(warning.message.contains("joints moved together"));
    let note = check(&out, "joint_clearance_combined");
    assert_eq!(note.verdict, Verdict::Ok);
    assert!(note.message.contains("169 poses"), "{}", note.message);
}

/// 承知済みの組は、同時に動かしたときだけ重なる組でも承知済み。
#[test]
fn an_acknowledged_pair_stays_acknowledged() {
    let mut i = two_flaps();
    i.acknowledged = vec![Acknowledgement {
        first: "B".to_owned(),
        second: "A".to_owned(),
        reason: "interlocked".to_owned(),
        configuration: None,
    }];
    let out = Interference::run(&i).unwrap();
    assert!(out.joint_overlaps[0].acknowledged);
    assert_eq!(check(&out, "overlap:A:B").verdict, Verdict::Ok);
}

/// 固定の関節は、書かれた角度だけで組み合わせる。A が −50° に固定なら B が倒れて当たり、−20° なら当たらない。
#[test]
fn a_fixed_joint_is_combined_at_its_angle() {
    let run = |deg: f64| {
        let mut i = two_flaps();
        i.joints[0].fixed_angle = Some(Qty::from_raw(deg * DEG));
        Interference::run(&i).unwrap()
    };
    let hit = run(-50.0);
    let c = hit.joint_overlaps[0].joints_combined.as_ref().unwrap();
    assert!((c.angles[0].angle.value() + 50.0 * DEG).abs() < 1e-12);
    assert!(run(-20.0).joint_overlaps.is_empty());
}

/// 連鎖: 親 P は原点、子 Q は (1, 0, 0)（どちらも 0 から 90°）で、Q が長さ 1 m の腕を回す。両方 90° なら腕は (0, 1) から
/// (−1, 1) へ伸び、(−0.8, 1) の障害物に当たる。片方だけでは、腕は x = 0 の y = 1〜2 か、x = 1 の y = 0〜1 にあり、届かない。
#[test]
fn a_chain_reaches_behind_its_base() {
    let i = input(
        vec![
            solid("O", [-0.8, 1.0, 0.0], [0.1, 0.1, 0.1]),
            solid("Q", [1.5, 0.0, 0.0], [1.0, 0.02, 0.2]),
        ],
        vec![
            hinge("P", 0.0, [0.0, 90.0], &["P", "Q"]),
            hinge("Q", 1.0, [0.0, 90.0], &["Q"]),
        ],
    );
    let out = Interference::run(&i).unwrap();
    let pair = &out.joint_overlaps[0];
    assert!(pair.by_joint.is_empty());
    let c = pair.joints_combined.as_ref().unwrap();
    assert_eq!(c.angles.len(), 2);
    let sum: f64 = c.angles.iter().map(|a| a.angle.value() / DEG).sum();
    assert!((165.0..=180.0).contains(&sum), "{sum}");
}

/// 関節が 4 つの組は、間引いた格子で見つけて、細かい角度で探し直す。
#[test]
fn a_pair_with_four_joints_is_searched_on_a_thinned_grid() {
    let mut i = two_flaps();
    i.joints = vec![
        hinge("A", 0.0, [-180.0, 180.0], &["A"]),
        hinge("A0", 0.0, [-180.0, 180.0], &["A0", "A"]),
        hinge("B", 1.4, [-180.0, 180.0], &["B"]),
        hinge("B0", 1.4, [-180.0, 180.0], &["B0", "B"]),
    ];
    let out = Interference::run(&i).unwrap();
    assert!(out.joint_overlaps[0].joints_combined.is_some());
    let summary = out.joint_combination.as_ref().unwrap();
    assert!(is_coarsened(summary.angle_step.value()));
    let note = check(&out, "joint_clearance_combined");
    assert!(note.message.contains("coarser"), "{}", note.message);
}

/// 走査する関節が 1 つなら、組み合わせの概要も注記も無い。
#[test]
fn one_joint_adds_nothing() {
    let mut i = two_flaps();
    i.joints.truncate(1);
    let json = serde_json::to_value(Interference::run(&i).unwrap()).unwrap();
    assert!(json.get("joint_combination").is_none());
    assert!(!json.to_string().contains("joint_clearance_combined"));
}
