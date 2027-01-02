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
        nozzle: None,
        apex: None,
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

/// 1 つの関節の値が不正で走査できなくても、書かれた姿勢の結果は残る（その関節だけ走査から外れ、注意に理由が出る）。
/// 書かれた姿勢で視野の中にある箱 `IN`（原点から 3 m、軸上）は、関節の値に関わらず報告される。
#[test]
fn an_invalid_joint_does_not_drop_the_written_pose_result() {
    let pivot = Vec3::new(3.0, 0.4, 0.0);
    let bad = SweptJoint {
        range: None,
        fixed_angle: Some(Qty::from_raw(f64::NAN)),
        ..joint("BAD", pivot, [0.0, 1.0], &["P"])
    };
    let mut scene = panel_scene(vec![bad]);
    scene.boxes.push(tiny("IN", Vec3::new(3.0, 0.0, 0.0)));
    let out = ConeClearance::run(&scene).expect("the written pose is still judged");
    assert!(out.cones[0].obstructions.iter().any(|o| o.part == "IN"));
    assert!(out.joint_sweeps.is_empty());
    let warning = out
        .checks
        .iter()
        .find(|c| c.key == "joint_clearance")
        .expect("a warning names the joint that was not swept");
    assert!(warning.message.contains("BAD") && warning.message.contains("finite"));
}

/// 走査できなかった関節は、要約の `ok` で隠れない: 出力の `unswept_joints` に名前と理由が構造で残り、要約は「確かめていない」と述べて警告になる。
/// 別の関節が走査できて、調べた範囲に命中がなくても、「関節の範囲を走査して命中がなかった」とだけは言わない。
/// （`GOOD` は 0〜10° しか回らないので、視野に入る約 85° まで届かず命中しない。`BAD` の固定角度は有限でない）
#[test]
fn an_unswept_joint_is_not_hidden_by_the_summary() {
    let pivot = Vec3::new(3.0, 0.4, 0.0);
    let bad = SweptJoint {
        range: None,
        fixed_angle: Some(Qty::from_raw(f64::NAN)),
        ..joint("BAD", pivot, [0.0, 1.0], &["P"])
    };
    let good = joint("GOOD", pivot, [0.0, 10.0], &["P"]);
    let out = ConeClearance::run(&panel_scene(vec![good, bad])).unwrap();
    assert!(out.joint_obstructions.is_empty());
    assert_eq!(out.joint_sweeps.len(), 1);
    assert_eq!(out.unswept_joints.len(), 1);
    assert_eq!(out.unswept_joints[0].id, "BAD");
    assert!(out.unswept_joints[0].reason.contains("finite"));
    let summary = out
        .checks
        .iter()
        .find(|c| c.key == "cone_clearance")
        .expect("the summary");
    assert_eq!(summary.verdict, Verdict::Warning);
    assert!(summary.message.contains("NOT swept") && summary.message.contains("BAD"));
    assert!(!summary.message.contains("swept too and no part enters"));
    // 全部走査できる設計では、これまでどおり ok の要約で、出力に欄が出ない
    let clean = ConeClearance::run(&panel_scene(vec![joint(
        "GOOD",
        pivot,
        [0.0, 10.0],
        &["P"],
    )]))
    .unwrap();
    assert!(clean.unswept_joints.is_empty());
    assert!(
        serde_json::to_value(&clean)
            .unwrap()
            .get("unswept_joints")
            .is_none()
    );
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

fn cube(id: &str, center: Vec3, side: f64) -> InterferenceBox {
    InterferenceBox {
        size: Vec3::new(side, side, side),
        ..tiny(id, center)
    }
}

/// 距離の上限が無いときの既定は、関節が動かす物が届く全域を含む。担い手 S が (1, 0, 0) にあり、原点を通る z 軸の関節で 180° まで回る
/// （円錐の半頂角 10°、軸は書かれた姿勢で −x）。箱 T（一辺 0.02 m）は (0.9, 0.1, 0) にあり動かない。書かれた姿勢では、頂点から T へは
/// (−0.1, 0.1) で軸 −x から 45° なので視野の外。180° では頂点が (−1, 0, 0)、軸が +x で、T は 1.9 m 先の軸から atan(0.1/1.9) ≈ 3.0° で
/// 視野の中。書かれた姿勢の箱と位置だけから既定を決めると対角線は約 0.3 m で、1.9 m 先の T は除かれて見落とす。
/// 既定は支点から担い手までの 1 m を半径にした球の箱（一辺 2 m）を含むので √12 ≈ 3.46 m 以上になり、T は見つかる。
/// 上限を書いた設計は、書いた値のとおりに除く（0.5 m なら、180° で 1.9 m 先にある T は数えない）。
#[test]
fn the_default_range_covers_where_a_joint_carries_the_cone() {
    let mut i = input(
        vec![cube("T", Vec3::new(0.9, 0.1, 0.0), 0.02)],
        vec![joint("J", Vec3::ZERO, [0.0, 180.0], &["S"])],
    );
    i.carriers = vec![ConeCarrier {
        position: Vec3::new(1.0, 0.0, 0.0),
        axis: Some(-Vec3::X),
        ..sensor(10.0)
    }];
    let out = ConeClearance::run(&i).unwrap();
    assert!(out.range_is_default);
    assert!(out.range.value() >= 12.0_f64.sqrt() - 1e-9);
    assert!(
        out.cones[0].obstructions.is_empty(),
        "clear at the written pose"
    );
    let hit = &out.joint_obstructions[0];
    assert_eq!((hit.carrier.as_str(), hit.part.as_str()), ("S", "T"));
    let last = hit.by_joint[0].intervals.last().unwrap();
    assert!((last.to_angle.value() - 180.0 * DEG).abs() < 1e-9);
    i.range = Some(Qty::from_raw(0.5));
    let written = ConeClearance::run(&i).unwrap();
    assert!(!written.range_is_default);
    let reaches_180 = written.joint_obstructions.iter().any(|o| {
        o.by_joint[0]
            .intervals
            .iter()
            .any(|v| (v.to_angle.value() - 180.0 * DEG).abs() < 1e-9)
    });
    assert!(!reaches_180);
}

/// 動くのが箱のとき（担い手は動かない）も同じ。担い手は原点で軸 +x、半頂角 10°。箱 T は (0.05, 0.1, 0) で、書かれた姿勢では軸から 63° の
/// 近くで視野の外（書かれた姿勢の箱と位置の対角線は約 0.2 m）。T は支点 (5, 0, 0) の関節で 180° 回ると (9.95, −0.1, 0) へ行き、
/// 頂点から 9.95 m 先の軸から 0.58° で視野の中。既定は支点から T までの距離 4.95 m に T を包む球の半径を足した球を含むので届く。
#[test]
fn the_default_range_covers_where_a_joint_carries_a_box() {
    let mut i = input(
        vec![cube("T", Vec3::new(0.05, 0.1, 0.0), 0.02)],
        vec![joint("J", Vec3::new(5.0, 0.0, 0.0), [0.0, 180.0], &["T"])],
    );
    i.carriers = vec![sensor(10.0)];
    let out = ConeClearance::run(&i).unwrap();
    assert!(out.cones[0].obstructions.is_empty());
    let hit = &out.joint_obstructions[0];
    assert_eq!((hit.carrier.as_str(), hit.part.as_str()), ("S", "T"));
}

/// 関節で回る担い手と、その取付先の箱 FRAME（一辺 2 m、原点）。頂点は支点 (1.5, 0, 0) から 1 m 先で、角度 θ のとき
/// (1.5 + cosθ, sinθ)、軸は θ の向き。θ = 0 では箱から離れる向き。頂点が箱の面 x = 1 に着くのは θ = 120° で、その手前では、
/// 円錐の縁（θ + 30° の向き）が箱の角をかすめる（θ = 115° では x = 1 で y = 0.96 < 1）。120° からは頂点が箱の中なので除く。
#[test]
fn a_mount_ancestor_is_swept_only_where_the_written_apex_is_outside_its_box() {
    let mut frame = tiny("FRAME", Vec3::ZERO);
    frame.size = Vec3::new(2.0, 2.0, 2.0);
    let swept = |apex: Option<Vec3>| {
        let mut s = input(
            vec![frame.clone()],
            vec![joint("J", Vec3::new(1.5, 0.0, 0.0), [0.0, 180.0], &["S"])],
        );
        s.carriers[0].position = Vec3::new(2.5, 0.0, 0.0);
        s.carriers[0].mount_ancestors = vec!["FRAME".to_owned()];
        s.carriers[0].apex = apex;
        ConeClearance::run(&s).unwrap()
    };
    let out = swept(Some(Vec3::new(2.5, 0.0, 0.0)));
    assert!(out.cones[0].obstructions.is_empty());
    assert_eq!(out.joint_obstructions.len(), 1);
    assert_eq!(out.joint_obstructions[0].part, "FRAME");
    let intervals = &out.joint_obstructions[0].by_joint[0].intervals;
    assert_eq!(intervals.len(), 1);
    let (from, to) = (
        intervals[0].from_angle.value(),
        intervals[0].to_angle.value(),
    );
    assert!(from > 105.0 * DEG && from < 116.0 * DEG, "{from}");
    assert!(to > 114.0 * DEG && to < 120.0 * DEG, "{to}");
    assert!(swept(None).joint_obstructions.is_empty());
}

/// 担い手 S（原点、軸 +x、半頂角 10°）は 0 から 30° 回り、視野の縁は 40° まで届く。点状の T は支点 (3, 3, 0) から 0.5 m で
/// 書かれた姿勢は 49.4°、回ると中心の向き 45° から asin(0.5/4.243) = 6.8° 下の 38.2° まで来る。片方だけでは入らず
/// （T が 49.4° なら 40° の外、S が動かなければ 38.2° は 10° の外）、両方が動くと入る。
#[test]
fn a_cone_and_a_part_that_both_turn_meet_only_together() {
    let pivot = Vec3::new(3.0, 3.0, 0.0);
    let joints = vec![
        joint("S", Vec3::ZERO, [0.0, 30.0], &["S"]),
        joint("T", pivot, [-180.0, 180.0], &["T"]),
    ];
    let scene = |joints| {
        let mut i = input(vec![tiny("T", Vec3::new(3.0, 3.5, 0.0))], joints);
        i.carriers = vec![sensor(10.0)];
        ConeClearance::run(&i).unwrap()
    };
    let out = scene(joints.clone());
    assert!(out.cones[0].obstructions.is_empty());
    let hit = &out.joint_obstructions[0];
    assert!(hit.by_joint.is_empty());
    let c = hit.joints_combined.as_ref().unwrap();
    // 最も近い姿勢は S が 30°、T が最も下: 残りの角は 8.2°（点の大きさと刻みの分の幅を見る）
    assert!((c.worst_min_angle.value() / DEG - 8.2).abs() < 0.1);
    assert!((c.angles[0].angle.value() - 30.0 * DEG).abs() < 1e-12);
    let keys: Vec<&str> = out.checks.iter().map(|c| c.key.as_str()).collect();
    assert!(keys.contains(&"obstruction:S:T") && keys.contains(&"joint_clearance_combined"));
    assert_eq!(out.joint_combination.unwrap().pairs, 1);
    for alone in joints {
        assert!(scene(vec![alone]).joint_obstructions.is_empty());
    }
}

/// 連鎖した関節の届く範囲も既定の上限に入る: 親は原点、子は (1, 0, 0)、箱は (0.5, 0, 0)。子が箱を (1.5, 0, 0) へ動かし、
/// 親がそれを半径 1.5 m で回すので、上限は一辺 3 m の立方体の対角線以上。
#[test]
fn the_default_range_covers_a_chain_of_joints() {
    let i = input(
        vec![tiny("T", Vec3::new(0.5, 0.0, 0.0))],
        vec![
            joint("P", Vec3::ZERO, [-180.0, 180.0], &["P", "T"]),
            joint("T", Vec3::X, [-180.0, 180.0], &["T"]),
        ],
    );
    let out = ConeClearance::run(&i).unwrap();
    assert!(out.range.value() >= 3.0 * 3.0_f64.sqrt() - 1e-9);
}
