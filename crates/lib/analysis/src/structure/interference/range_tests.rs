//! 関節の可動範囲の干渉のテスト。手計算（隙間と腕の長さから出る角度）・刻みの見落としの上限・承知済み・固定の関節・関節の無い設計の不変。

use super::*;
use crate::spec::Verdict;
use crate::structure::acknowledged::Acknowledgement;
use crate::structure::joint_range::{MAX_STEP, SweptJoint};
use obb::OrientedBox;
use sat_astro::math::joint::RigidMotion;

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

/// z 軸まわりの関節（支点は原点）。範囲は度で。`P` を動かす。
fn hinge(range: [f64; 2]) -> SweptJoint {
    SweptJoint {
        id: "P".to_owned(),
        axis: Vec3::Z,
        pivot: Vec3::ZERO,
        range: Some([Qty::from_raw(range[0] * DEG), Qty::from_raw(range[1] * DEG)]),
        fixed_angle: None,
        moves: vec!["P".to_owned()],
    }
}

/// 板 `P`: x 方向に 1.0 m、厚さ 0.02 m（y）、高さ 0.2 m（z）。原点の関節から +x へ伸びる。
/// 障害物 `O`: 一辺 0.1 m の立方体で、中心 (0.8, 0.2, 0)（下面は y = 0.15、x は 0.75〜0.85）。
fn scene(joints: Vec<SweptJoint>) -> InterferenceInput {
    InterferenceInput {
        boxes: vec![
            solid("P", [0.5, 0.0, 0.0], [1.0, 0.02, 0.2]),
            solid("O", [0.8, 0.2, 0.0], [0.1, 0.1, 0.1]),
        ],
        unsized_parts: Vec::new(),
        tolerance: None,
        acknowledged: Vec::new(),
        joints,
    }
}

/// 手計算: 板の上の面（法線の側に厚さの半分 0.01）が、立方体の下の右の角 (0.85, 0.15) に当たる角度 θ0 は
/// `0.15·cosθ − 0.85·sinθ = 0.01`、つまり θ0 = acos(0.01/R) − atan2(0.85, 0.15)（R = √(0.15² + 0.85²)）。
/// 板の下の面が立方体の上の左の角 (0.75, 0.25) を過ぎて離れる角度 θ1 は `0.25·cosθ − 0.75·sinθ = −0.01`、
/// θ1 = acos(−0.01/R′) − atan2(0.75, 0.25)（R′ = √(0.25² + 0.75²)）。重なるのは θ0 から θ1 の間。
fn contact_angles() -> (f64, f64) {
    let r = (0.15f64 * 0.15 + 0.85 * 0.85).sqrt();
    let r2 = (0.25f64 * 0.25 + 0.75 * 0.75).sqrt();
    (
        (0.01 / r).acos() - 0.85f64.atan2(0.15),
        (-0.01 / r2).acos() - 0.75f64.atan2(0.25),
    )
}

/// 書かれた姿勢（θ = 0）では離れていて、範囲の途中から重なる。重なる区間の始まりは手計算の角度から刻み 1 つ以内、
/// 最悪は範囲の端（30°）で、その深さも手計算（角で測った食い込み）と合う。
#[test]
fn a_panel_that_swings_into_a_box_is_found_from_the_hand_computed_angle() {
    let out = Interference::run(&scene(vec![hinge([0.0, 30.0])])).unwrap();
    assert!(out.overlaps.is_empty(), "clear at the written pose");
    assert_eq!(out.joint_overlaps.len(), 1);
    let pair = &out.joint_overlaps[0];
    assert_eq!((pair.first.as_str(), pair.second.as_str()), ("O", "P"));
    assert!(!pair.acknowledged);
    let r = &pair.by_joint[0];
    assert_eq!(r.joint, "P");
    let (theta0, theta1) = contact_angles();
    let step = out.joint_sweeps[0].angle_step.value();
    assert!((step - 5.0 * DEG).abs() < 1e-12);
    let first = r.intervals[0].from_angle.value();
    assert!(
        first >= theta0 && first < theta0 + step,
        "start {first} not within one step of {theta0}"
    );
    // 区間の終わりも、手計算の角度から刻み 1 つ以内（内側）
    assert_eq!(r.intervals.len(), 1);
    let last = r.intervals[0].to_angle.value();
    assert!(
        last <= theta1 && last > theta1 - step,
        "end {last} vs {theta1}"
    );
    // 最悪の深さの手計算: 重なりを最も浅く解く軸は板の法線で、深さは
    // `0.01 + 0.05·(cosθ + sinθ) − |0.2·cosθ − 0.8·sinθ|`（板の半厚 + 立方体の射影の半幅 − 中心の法線方向の距離）。
    // 区間のサンプルでこれが最大になる角度と値を、出力と比べる。
    let depth_at =
        |t: f64| 0.01 + 0.05 * (t.cos() + t.sin()) - (0.2 * t.cos() - 0.8 * t.sin()).abs();
    let (best_angle, best) = [10.0, 15.0]
        .iter()
        .map(|d| (d * DEG, depth_at(d * DEG)))
        .fold((0.0, f64::MIN), |a, b| if b.1 > a.1 { b } else { a });
    assert!((r.worst_angle.value() - best_angle).abs() < 1e-12);
    assert!(
        (r.worst_depth.value() - best).abs() < 1e-9,
        "{} vs {best}",
        r.worst_depth.value()
    );
    // 警告で、重なりの文に関節と見落としの上限が出る
    let warning = out
        .checks
        .iter()
        .find(|c| c.key == "overlap:O:P")
        .expect("a check per pair");
    assert_eq!(warning.verdict, Verdict::Warning);
    assert!(warning.message.contains("joint `P`"));
    assert!(warning.message.contains("between samples"));
}

/// 見落としの上限: 細かい格子（0.1° 刻み）で測った最大の深さは、5° 格子の最大の深さより、高々「見落としの上限」だけ深い
/// （上限は `2R·sin(h/4)`、`R` は軸から最も遠い動く点）。
#[test]
fn the_coarse_grid_misses_no_more_than_the_documented_margin() {
    let input = scene(vec![hinge([0.0, 30.0])]);
    let out = Interference::run(&input).unwrap();
    let coarse = out.joint_overlaps[0].by_joint[0].worst_depth.value();
    let margin = out.joint_sweeps[0].miss_margin.value();
    let boxes: Vec<&InterferenceBox> = input.boxes.iter().collect();
    let (p, o) = (boxes[0], boxes[1]);
    let obstacle = OrientedBox::from_size(o.position, o.orientation, o.size);
    let mut fine: f64 = 0.0;
    for k in 0..=300 {
        let m = RigidMotion::about(Vec3::Z, f64::from(k) * 0.1 * DEG, Vec3::ZERO);
        let (pos, ori) = m.pose(p.position, p.orientation);
        let panel = OrientedBox::from_size(pos, ori, p.size);
        fine = fine.max(obb::separation(&panel, &obstacle).depth());
    }
    assert!(fine >= coarse - 1e-12);
    assert!(fine - coarse <= margin, "{} > {margin}", fine - coarse);
    // 軸から最も遠い点（板の端の外接球）の距離は手計算できる: 板の中心 0.5 + 半対角 √(0.5² + 0.01² + 0.1²)
    let reach = 0.5 + (0.25f64 + 0.0001 + 0.01).sqrt();
    assert!((out.joint_sweeps[0].reach.value() - reach).abs() < 1e-12);
    let expect = 2.0 * reach * (out.joint_sweeps[0].angle_step.value() / 4.0).sin();
    assert!((margin - expect).abs() < 1e-12);
}

/// 範囲が干渉の角度に届かなければ、範囲の走査は何も足さない（書かれた姿勢の結果も変わらない）。
#[test]
fn a_range_that_stays_clear_adds_nothing_but_the_sweep_note() {
    let out = Interference::run(&scene(vec![hinge([-30.0, 5.0])])).unwrap();
    assert!(out.joint_overlaps.is_empty());
    assert_eq!(out.joint_sweeps.len(), 1);
    assert_eq!(out.checks[0].verdict, Verdict::Ok);
    assert!(out.checks.iter().any(|c| c.key == "joint_clearance"));
}

/// 関節が無ければ、新しい欄は出力に出ない（JSON は変わらない）。
#[test]
fn without_a_joint_the_output_has_no_range_fields() {
    let out = Interference::run(&scene(Vec::new())).unwrap();
    let json = serde_json::to_value(&out).unwrap();
    for key in ["joint_overlaps", "joint_sweeps"] {
        assert!(json.get(key).is_none(), "{key}");
    }
    let input = serde_json::to_value(scene(Vec::new())).unwrap();
    assert!(input.get("joints").is_none());
    assert!(
        out.checks
            .iter()
            .all(|c| !c.key.starts_with("joint_clearance"))
    );
}

/// 承知済みの組は、範囲で重なっても承知済み（判定は ok で理由が文の頭に出る）。
#[test]
fn an_acknowledged_pair_stays_acknowledged_over_the_range() {
    let mut input = scene(vec![hinge([0.0, 30.0])]);
    input.acknowledged = vec![Acknowledgement {
        first: "P".to_owned(),
        second: "O".to_owned(),
        reason: "the stop prevents this travel".to_owned(),
        configuration: None,
    }];
    let out = Interference::run(&input).unwrap();
    let pair = &out.joint_overlaps[0];
    assert!(pair.acknowledged);
    assert_eq!(
        pair.reason.as_deref(),
        Some("the stop prevents this travel")
    );
    let c = out.checks.iter().find(|c| c.key == "overlap:O:P").unwrap();
    assert_eq!(c.verdict, Verdict::Ok);
    assert!(
        c.message
            .starts_with("Acknowledged: the stop prevents this travel.")
    );
}

/// 固定の関節は書かれた角度の 1 つだけを見る。25° なら重ならない（重なるのは約 9.3° から 19.2° の間）ので範囲の行は出ず、
/// 15° なら出て、区間はその角度だけ。角度 0 は書かれた姿勢と同じなので走査しない。
#[test]
fn a_fixed_joint_is_evaluated_at_its_angle_only() {
    let fixed = |deg: f64| SweptJoint {
        range: None,
        fixed_angle: Some(Qty::from_raw(deg * DEG)),
        ..hinge([0.0, 1.0])
    };
    let at_15 = Interference::run(&scene(vec![fixed(15.0)])).unwrap();
    assert_eq!(at_15.joint_sweeps[0].samples, 1);
    let r = &at_15.joint_overlaps[0].by_joint[0];
    assert_eq!(r.intervals.len(), 1);
    assert!((r.intervals[0].from_angle.value() - 15.0 * DEG).abs() < 1e-12);
    assert_eq!(
        r.intervals[0].from_angle.value(),
        r.intervals[0].to_angle.value()
    );
    // 固定の 1 サンプルは刻みが無いので、見落としの上限も 0
    assert_eq!(at_15.joint_sweeps[0].miss_margin.value(), 0.0);
    let at_25 = Interference::run(&scene(vec![fixed(25.0)])).unwrap();
    assert!(at_25.joint_overlaps.is_empty());
    assert_eq!(at_25.joint_sweeps[0].samples, 1);
    let at_0 = Interference::run(&scene(vec![fixed(0.0)])).unwrap();
    assert!(at_0.joint_sweeps.is_empty());
    assert!(at_0.joint_overlaps.is_empty());
}

/// 書かれた姿勢で既に重なっている組は、`overlaps` の行のまま。範囲で重なり方が変わるときだけ `joint_overlaps` に同じ組の行（`at_written_pose`）が付く。
/// 板を右へ 0.2 m ずらして（O の x 0.75〜0.85 の下に入る）書かれた姿勢で重なる配置: 回すと重なりが解ける角度がある。
#[test]
fn a_pair_overlapping_at_the_written_pose_keeps_its_row_and_gains_the_range() {
    let mut input = scene(vec![hinge([-30.0, 30.0])]);
    input.boxes[1] = solid("O", [0.8, 0.0, 0.0], [0.1, 0.1, 0.1]);
    let out = Interference::run(&input).unwrap();
    assert_eq!(out.overlaps.len(), 1);
    let row = &out.overlaps[0];
    // 書かれた姿勢の深さは変わらない: 板の上面 0.01 と、立方体の下面 −0.05 の重なり（深さ 0.06 か 0.1 の小さいほう）
    assert!((row.depth.value() - 0.06).abs() < 1e-9);
    assert_eq!(out.joint_overlaps.len(), 1);
    let ranged = &out.joint_overlaps[0];
    assert!(ranged.at_written_pose);
    assert_eq!((ranged.first.as_str(), ranged.second.as_str()), ("O", "P"));
    assert!(ranged.by_joint[0].worst_depth.value() > 0.0);
    // 範囲の端では離れる（板が 30° 傾くと立方体の x 位置では 0.46 m の高さ）ので、区間は範囲全体ではない
    let covered: f64 = ranged.by_joint[0]
        .intervals
        .iter()
        .map(|i| i.to_angle.value() - i.from_angle.value())
        .sum();
    assert!(covered < 60.0 * DEG);
    // 既存の行の判定文が範囲を足す
    let c = out.checks.iter().find(|c| c.key == "overlap:O:P").unwrap();
    assert!(c.message.contains("Over the joint range it overlaps"));
}

/// 関節が動かす箱どうしの組は、相対の位置が変わらないので走査しない（組の数に数えない）。
#[test]
fn pairs_that_move_together_are_not_swept() {
    let mut input = scene(vec![hinge([0.0, 30.0])]);
    input.joints[0].moves = vec!["P".to_owned(), "O".to_owned()];
    let out = Interference::run(&input).unwrap();
    assert!(out.joint_overlaps.is_empty());
    assert_eq!(out.joint_sweeps[0].items_swept, 0);
}

/// 格子の刻みは質量特性の走査と同じ定数。
#[test]
fn the_grid_step_is_the_mass_properties_step() {
    let out = Interference::run(&scene(vec![SweptJoint {
        range: None,
        ..hinge([0.0, 1.0])
    }]))
    .unwrap();
    assert_eq!(out.joint_sweeps[0].samples, 73);
    assert!((out.joint_sweeps[0].angle_step.value() - MAX_STEP).abs() < 1e-12);
}

/// 中央で一辺 1 m の箱が x・y とも 0.142 m 重なる。体積 0.142² > 2% なので縁接触ではない。
/// 支点が 20 m ずつ先にあると、±0.001 rad の端では接線方向に約 0.02 m ずれ、体積上限が 2% 未満になる。
#[test]
fn the_sweep_bound_excludes_pairs_classified_as_edge_contacts_at_samples() {
    let mut joint = hinge([-0.001 / DEG, 0.001 / DEG]);
    joint.pivot = Vec3::new(20.858, 20.858, 0.0);
    let input = InterferenceInput {
        boxes: vec![
            solid("P", [0.858, 0.858, 0.0], [1.0; 3]),
            solid("O", [0.0; 3], [1.0; 3]),
        ],
        joints: vec![joint.clone()],
        ..scene(Vec::new())
    };
    for angle in [-0.001, 0.001] {
        let mut endpoint = input.clone();
        endpoint.joints.clear();
        let b = &mut endpoint.boxes[0];
        (b.position, b.orientation) = joint.motion(angle).pose(b.position, b.orientation);
        let result = Interference::run(&endpoint).unwrap();
        assert_eq!(result.edge_contacts.len(), 1, "angle {angle}");
    }
    let result = Interference::run(&input).unwrap();
    let sweep = &result.joint_sweeps[0];
    assert_eq!(sweep.samples, 2);
    let depth = result.overlaps[0].depth.value();
    assert!((depth - 0.142).abs() < 1e-12);
    assert!(depth > DEFAULT_TOLERANCE.value() + sweep.miss_margin.value());
    assert!(result.joint_overlaps.is_empty());
    let check = result
        .checks
        .iter()
        .find(|c| c.key == "joint_clearance")
        .unwrap();
    assert!(check.message.contains("edge contacts"), "{}", check.message);
}
