//! 関節の可動範囲の円錐の遮りのテスト。手計算（円錐の縁に入る角度）・動く担い手・承知済み・固定の関節・関節の無い設計の不変。

use super::*;
use crate::spec::Verdict;
use crate::structure::acknowledged::Acknowledgement;
use crate::structure::joint_range::SweptJoint;
use sat_astro::math::Quat;

const DEG: f64 = std::f64::consts::PI / 180.0;

fn tiny(id: &str, center: Vec3) -> InterferenceBox {
    InterferenceBox {
        id: id.to_owned(),
        count: 1,
        position: center,
        orientation: Quat::IDENTITY,
        size: Vec3::new(0.001, 0.001, 0.001),
        mount_ancestors: Vec::new(),
    }
}

fn sensor(half_deg: f64) -> ConeCarrier {
    ConeCarrier {
        id: "S".to_owned(),
        kind: ConeKind::FieldOfView,
        position: Vec3::ZERO,
        axis: Some(Vec3::X),
        half_angle: Some(Qty::from_raw(half_deg * DEG)),
        mount_ancestors: Vec::new(),
    }
}

fn joint(id: &str, pivot: Vec3, range: [f64; 2], moves: &[&str]) -> SweptJoint {
    SweptJoint {
        id: id.to_owned(),
        axis: Vec3::Z,
        pivot,
        range: Some([Qty::from_raw(range[0] * DEG), Qty::from_raw(range[1] * DEG)]),
        fixed_angle: None,
        moves: moves.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn input(boxes: Vec<InterferenceBox>, joints: Vec<SweptJoint>) -> ConeClearanceInput {
    ConeClearanceInput {
        boxes,
        unsized_parts: Vec::new(),
        carriers: vec![sensor(30.0)],
        range: None,
        acknowledged: Vec::new(),
        joints,
    }
}

/// 点状の部品 `P`（一辺 1 mm）が、支点 (3, 0.4, 0) のまわりを回る。θ = 0 では (3, 2.4, 0) で、センサ（原点、軸 +x、半頂角 30°）の
/// 視野の外（軸からの角 38.7°）。手計算: 中心は `(3 − 2·sinθ, 0.4 + 2·cosθ)`、視野の縁 `y = x·tan30°` に入るのは
/// `2·cosθ + 2·tan30°·sinθ = 3·tan30° − 0.4`、つまり θ = 30° + acos((3·tan30° − 0.4)/(2/cos30°)) = 30° + acos(0.57679)。
fn panel_scene(joints: Vec<SweptJoint>) -> ConeClearanceInput {
    input(vec![tiny("P", Vec3::new(3.0, 2.4, 0.0))], joints)
}

fn entry_angle() -> f64 {
    let t = (30.0f64 * DEG).tan();
    30.0 * DEG + ((3.0 * t - 0.4) / (2.0 / (30.0f64 * DEG).cos())).acos()
}

#[test]
fn a_part_that_swings_into_a_cone_is_found_from_the_hand_computed_angle() {
    let pivot = Vec3::new(3.0, 0.4, 0.0);
    let out =
        ConeClearance::run(&panel_scene(vec![joint("P", pivot, [0.0, 90.0], &["P"])])).unwrap();
    let cone = &out.cones[0];
    assert!(
        cone.obstructions.is_empty(),
        "outside the cone at the written pose"
    );
    assert_eq!(out.joint_obstructions.len(), 1);
    let o = &out.joint_obstructions[0];
    assert_eq!((o.carrier.as_str(), o.part.as_str()), ("S", "P"));
    assert!(!o.at_written_pose);
    let r = &o.by_joint[0];
    assert_eq!(r.joint, "P");
    let theta0 = entry_angle();
    let step = out.joint_sweeps[0].angle_step.value();
    let first = r.intervals[0].from_angle.value();
    assert!(
        first >= theta0 - 1e-3 && first < theta0 + step,
        "start {first} not within one step of {theta0}"
    );
    // 最悪は軸に最も近い標本（範囲の端 90°: 中心 (1, 0.4)、軸からの角は atan(0.4) = 21.8°。立方体の大きさぶん小さい）
    assert!((r.worst_angle.value() - 90.0 * DEG).abs() < 1e-12);
    assert!((r.worst_min_angle.value() - 0.4f64.atan()).abs() < 1e-3);
    let c = out
        .checks
        .iter()
        .find(|c| c.key == "obstruction:S:P")
        .unwrap();
    assert_eq!(c.verdict, Verdict::Warning);
    assert!(c.message.contains("joint `P`"));
    assert_eq!(out.cones_obstructed, 1);
}

/// 担い手が関節で動く場合: センサが原点の関節で z 軸まわりに回ると、視野が回って、動かない部品に当たる。
/// 部品は方向 47° の距離 3 m（半頂角 20° の円錐が θ + 20° ≥ 47° で入る → θ = 27°）。
#[test]
fn a_cone_that_turns_with_its_carrier_sweeps_into_a_fixed_part() {
    let mut i = input(
        vec![tiny(
            "P",
            Vec3::new(
                3.0 * (47.0f64 * DEG).cos(),
                3.0 * (47.0f64 * DEG).sin(),
                0.0,
            ),
        )],
        vec![joint("S", Vec3::ZERO, [0.0, 60.0], &["S"])],
    );
    i.carriers = vec![sensor(20.0)];
    let out = ConeClearance::run(&i).unwrap();
    assert!(out.cones[0].obstructions.is_empty());
    let r = &out.joint_obstructions[0].by_joint[0];
    let step = out.joint_sweeps[0].angle_step.value();
    let first = r.intervals[0].from_angle.value();
    assert!(
        first >= 27.0 * DEG - 1e-3 && first < 27.0 * DEG + step,
        "{first}"
    );
    // 軸が部品の向き 47° に最も近いのは、範囲の 45°（サンプル）。そのときの角は 2°
    assert!((r.worst_angle.value() - 45.0 * DEG).abs() < 1e-12);
    assert!((r.worst_min_angle.value() - 2.0 * DEG).abs() < 1e-3);
    // 担い手と部品が同じ関節に動かされるなら、相対が変わらないので走査しない
    let mut same = i.clone();
    same.joints[0].moves = vec!["S".to_owned(), "P".to_owned()];
    let out = ConeClearance::run(&same).unwrap();
    assert!(out.joint_obstructions.is_empty());
    assert_eq!(out.joint_sweeps[0].items_swept, 0);
}

/// 範囲が円錐に届かなければ何も足さない。承知済みは範囲でも承知済み。
#[test]
fn an_unreached_cone_adds_nothing_and_an_acknowledged_pair_stays_acknowledged() {
    let pivot = Vec3::new(3.0, 0.4, 0.0);
    let out =
        ConeClearance::run(&panel_scene(vec![joint("P", pivot, [0.0, 60.0], &["P"])])).unwrap();
    assert!(out.joint_obstructions.is_empty());
    assert_eq!(out.checks[0].verdict, Verdict::Ok);
    let mut i = panel_scene(vec![joint("P", pivot, [0.0, 90.0], &["P"])]);
    i.acknowledged = vec![Acknowledgement {
        first: "S".to_owned(),
        second: "P".to_owned(),
        reason: "the drive is limited by a stop".to_owned(),
        configuration: None,
    }];
    let out = ConeClearance::run(&i).unwrap();
    let o = &out.joint_obstructions[0];
    assert!(o.acknowledged);
    let c = out
        .checks
        .iter()
        .find(|c| c.key == "obstruction:S:P")
        .unwrap();
    assert_eq!(c.verdict, Verdict::Ok);
    assert!(
        c.message
            .starts_with("Acknowledged: the drive is limited by a stop.")
    );
}

/// 固定の関節は書かれた角度の 1 つだけ。90° は円錐に入る（上の最悪の標本と同じ）ので区間はその角度だけ、0 は走査しない。
#[test]
fn a_fixed_joint_is_evaluated_at_its_angle_only() {
    let pivot = Vec3::new(3.0, 0.4, 0.0);
    let fixed = |deg: f64| SweptJoint {
        range: None,
        fixed_angle: Some(Qty::from_raw(deg * DEG)),
        ..joint("P", pivot, [0.0, 1.0], &["P"])
    };
    let out = ConeClearance::run(&panel_scene(vec![fixed(90.0)])).unwrap();
    assert_eq!(out.joint_sweeps[0].samples, 1);
    let r = &out.joint_obstructions[0].by_joint[0];
    assert_eq!(r.intervals.len(), 1);
    assert!((r.intervals[0].from_angle.value() - 90.0 * DEG).abs() < 1e-12);
    let out = ConeClearance::run(&panel_scene(vec![fixed(0.0)])).unwrap();
    assert!(out.joint_sweeps.is_empty());
}

/// 関節が無ければ、新しい欄は出力と入力に出ない。
#[test]
fn without_a_joint_there_are_no_range_fields() {
    let out = ConeClearance::run(&panel_scene(Vec::new())).unwrap();
    let json = serde_json::to_value(&out).unwrap();
    assert!(json.get("joint_sweeps").is_none());
    assert!(json.get("joint_obstructions").is_none());
    assert!(
        serde_json::to_value(panel_scene(Vec::new()))
            .unwrap()
            .get("joints")
            .is_none()
    );
}
