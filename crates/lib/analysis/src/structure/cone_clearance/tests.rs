//! `structure.cone_clearance` のテスト（手計算との比較）。担い手の表の規則（頂点・自身の箱・取付の連鎖・半頂角が無い担い手・距離の上限）を確かめる。

use super::*;
use crate::spec::Verdict;
use crate::structure::acknowledged::Acknowledgement;
use sat_astro::math::Quat;

const DEG: f64 = std::f64::consts::PI / 180.0;

fn cube(id: &str, center: [f64; 3], side: f64) -> InterferenceBox {
    InterferenceBox {
        id: id.to_owned(),
        count: 1,
        position: Vec3::new(center[0], center[1], center[2]),
        orientation: Quat::IDENTITY,
        size: Vec3::new(side, side, side),
        mount_ancestors: Vec::new(),
    }
}

/// 原点にある担い手。軸は +x、半頂角 30°。
fn carrier(id: &str, kind: ConeKind) -> ConeCarrier {
    ConeCarrier {
        nozzle: None,
        apex: None,
        id: id.to_owned(),
        kind,
        position: Vec3::ZERO,
        axis: Some(Vec3::X),
        half_angle: Some(Qty::from_raw(30.0 * DEG)),
        mount_ancestors: Vec::new(),
    }
}

fn input(boxes: Vec<InterferenceBox>, carriers: Vec<ConeCarrier>) -> ConeClearanceInput {
    ConeClearanceInput {
        boxes,
        unsized_parts: Vec::new(),
        carriers,
        range: None,
        acknowledged: Vec::new(),
        joints: Vec::new(),
    }
}

fn run(input: &ConeClearanceInput) -> ConeClearanceOutput {
    ConeClearance::run(input).unwrap()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

/// 担い手が箱を持たなければ頂点は部品の原点。一辺 1 m の立方体が軸の上 (3, 0, 0) にあれば、角度 0・距離 2.5 m の警告 1 つ。
/// 判定文は箱での近似に触れ、違反にはならない。
#[test]
fn a_part_in_the_cone_is_a_warning_with_angle_and_distance() {
    let out = run(&input(
        vec![cube("PADDLE", [3.0, 0.0, 0.0], 1.0)],
        vec![carrier("EPT", ConeKind::Plume)],
    ));
    assert_eq!((out.cones_judged, out.cones_obstructed), (1, 1));
    let o = &out.cones[0].obstructions[0];
    assert_eq!(o.part, "PADDLE");
    close(o.min_angle.value(), 0.0);
    close(o.min_distance.value(), 2.5);
    assert_eq!(out.checks.len(), 1);
    assert_eq!(out.checks[0].verdict, Verdict::Warning);
    assert_eq!(out.checks[0].key, "obstruction:EPT:PADDLE");
    assert!(out.checks[0].message.contains("box approximation"));
    assert!(out.checks.iter().all(|c| c.verdict != Verdict::Violation));
}

/// 何も入らなければ ok が 1 つ。担い手が 1 つも判定できなくても成功（ok）。
#[test]
fn clear_cones_and_no_carriers_are_ok() {
    let clear = run(&input(
        vec![cube("A", [-3.0, 0.0, 0.0], 1.0)],
        vec![carrier("EPT", ConeKind::Plume)],
    ));
    assert_eq!(clear.cones_obstructed, 0);
    assert_eq!(clear.checks.len(), 1);
    assert_eq!(clear.checks[0].verdict, Verdict::Ok);
    let empty = run(&input(Vec::new(), Vec::new()));
    assert_eq!(
        (empty.cones_judged, empty.checks[0].verdict),
        (0, Verdict::Ok)
    );
}

/// 担い手自身の箱は判定しない。箱を持つ担い手の頂点は、軸が自身の箱から出る点: 一辺 0.2 の箱が原点にあり軸が +x なら頂点は x = 0.1。
/// 距離 2.5 の立方体までの距離は、頂点から 2.5 − 0.1 = 2.4 になる（自身の箱が中心から 0.1 だけ張り出すため）。
#[test]
fn the_apex_is_where_the_axis_leaves_the_carriers_own_box() {
    let own = cube("EPT", [0.0, 0.0, 0.0], 0.2);
    let out = run(&input(
        vec![own, cube("PADDLE", [3.0, 0.0, 0.0], 1.0)],
        vec![carrier("EPT", ConeKind::Plume)],
    ));
    let c = &out.cones[0];
    close(c.apex.x, 0.1);
    assert_eq!(
        c.obstructions.len(),
        1,
        "the own box is never an obstruction"
    );
    close(c.obstructions[0].min_distance.value(), 2.4);
    assert_eq!(c.parts_judged, 1);
    // 軸 (1,1,0)/√2 は一辺 0.2 の箱の x = 0.1 と y = 0.1 の面を同時に通る
    let mut diagonal = carrier("EPT", ConeKind::Plume);
    diagonal.axis = Some(Vec3::new(1.0, 1.0, 0.0));
    let out = run(&input(vec![cube("EPT", [0.0; 3], 0.2)], vec![diagonal]));
    close(out.cones[0].apex.x, 0.1);
    close(out.cones[0].apex.y, 0.1);
}

/// 取付の連鎖: 担い手の取付先の祖先（フレームの箱は担い手を含む）と、担い手を取付先とする子孫は判定せず、数える。
/// 兄弟（同じ取付先の別の部品）は判定する。
#[test]
fn mount_ancestors_and_descendants_are_not_judged_but_siblings_are() {
    let mut frame = cube("FRAME", [1.0, 0.0, 0.0], 4.0); // 担い手の頂点を含む大きな箱
    frame.mount_ancestors = Vec::new();
    let mut sibling = cube("SIBLING", [3.0, 0.0, 0.0], 1.0);
    sibling.mount_ancestors = vec!["FRAME".to_owned()];
    let mut child = cube("CHILD", [2.0, 0.0, 0.0], 0.5);
    child.mount_ancestors = vec!["EPT".to_owned(), "FRAME".to_owned()];
    let mut c = carrier("EPT", ConeKind::Plume);
    c.mount_ancestors = vec!["FRAME".to_owned()];
    let out = run(&input(vec![frame, sibling, child], vec![c]));
    let cone = &out.cones[0];
    let hit: Vec<&str> = cone.obstructions.iter().map(|o| o.part.as_str()).collect();
    assert_eq!(hit, ["SIBLING"]);
    assert_eq!((cone.parts_judged, cone.parts_in_mount_chain), (1, 2));
}

/// 書かれた頂点が祖先の箱（一辺 2 m、x ∈ [−1, 1]）の外にあれば、祖先も判定する: 頂点 (2, 0, 0) から −x へ開く円錐は、距離 1 m で箱に当たる。
/// 頂点が箱の中か面の上にあるとき、頂点を書いていないとき、また担い手に取り付けた部品は、これまでどおり除く。
#[test]
fn a_mount_ancestor_is_judged_when_the_written_apex_is_outside_its_box() {
    let frame = cube("FRAME", [0.0; 3], 2.0);
    let mut child = cube("CHILD", [1.5, 0.0, 0.0], 0.1);
    child.mount_ancestors = vec!["EPT".to_owned(), "FRAME".to_owned()];
    let judge = |apex: Option<f64>| {
        let mut c = carrier("EPT", ConeKind::Plume);
        c.mount_ancestors = vec!["FRAME".to_owned()];
        c.axis = Some(Vec3::new(-1.0, 0.0, 0.0));
        c.apex = apex.map(|x| Vec3::new(x, 0.0, 0.0));
        run(&input(vec![frame.clone(), child.clone()], vec![c]))
            .cones
            .remove(0)
    };
    let outside = judge(Some(2.0));
    assert_eq!(outside.obstructions.len(), 1);
    assert_eq!(outside.obstructions[0].part, "FRAME");
    close(outside.obstructions[0].min_angle.value(), 0.0);
    close(outside.obstructions[0].min_distance.value(), 1.0);
    assert_eq!((outside.parts_judged, outside.parts_in_mount_chain), (1, 1));
    for apex in [Some(0.5), Some(1.0), None] {
        let c = judge(apex);
        assert!(c.obstructions.is_empty(), "{apex:?}");
        assert_eq!((c.parts_judged, c.parts_in_mount_chain), (0, 2));
    }
}

/// 半頂角が無い担い手は、判定せず理由つきで一覧に残す（既定を仮定しない）。軸が無い・値が不正なものも同じ。他の担い手の判定は続く。
#[test]
fn carriers_without_a_usable_cone_are_listed_not_assumed() {
    let mut no_half = carrier("A", ConeKind::Plume);
    no_half.half_angle = None;
    let mut no_axis = carrier("B", ConeKind::FieldOfView);
    no_axis.axis = None;
    let mut zero_axis = carrier("C", ConeKind::FieldOfView);
    zero_axis.axis = Some(Vec3::ZERO);
    let mut wide = carrier("D", ConeKind::Plume);
    wide.half_angle = Some(Qty::from_raw(90.0 * DEG));
    let mut flat = carrier("E", ConeKind::Plume);
    flat.half_angle = Some(Qty::from_raw(0.0));
    let out = run(&input(
        vec![cube("X", [3.0, 0.0, 0.0], 1.0)],
        vec![
            no_half,
            no_axis,
            zero_axis,
            wide,
            flat,
            carrier("OK", ConeKind::Plume),
        ],
    ));
    let reasons: Vec<(&str, ConeSkipReason)> = out
        .skipped_carriers
        .iter()
        .map(|s| (s.id.as_str(), s.reason))
        .collect();
    assert_eq!(
        reasons,
        [
            ("A", ConeSkipReason::NoHalfAngle),
            ("B", ConeSkipReason::NoAxis),
            ("C", ConeSkipReason::InvalidAxis),
            ("D", ConeSkipReason::InvalidHalfAngle),
            ("E", ConeSkipReason::InvalidHalfAngle),
        ]
    );
    assert_eq!((out.cones_judged, out.cones_obstructed), (1, 1));
}

/// 距離の上限: 既定は全部品の箱と担い手の位置を含む軸平行な箱の対角線。
/// 担い手 (0,0,0) と立方体 (3,0,0)（x ∈ [2.5, 3.5]、y・z ∈ [−0.5, 0.5]）なら、範囲は x ∈ [0, 3.5]・y,z ∈ [−0.5, 0.5] で、対角線は √(3.5² + 1 + 1)。
/// 上限を 2.4 に指定すれば、最短距離 2.5 の部品は入らない。
#[test]
fn range_defaults_to_the_bounding_diagonal_and_can_be_set() {
    let mut i = input(
        vec![cube("PADDLE", [3.0, 0.0, 0.0], 1.0)],
        vec![carrier("EPT", ConeKind::Plume)],
    );
    let out = run(&i);
    assert!(out.range_is_default);
    close(out.range.value(), (3.5_f64 * 3.5 + 2.0).sqrt());
    i.range = Some(Qty::from_raw(2.4));
    let short = run(&i);
    assert!(!short.range_is_default);
    assert_eq!(short.cones_obstructed, 0);
    i.range = Some(Qty::from_raw(-1.0));
    assert!(ConeClearance::run(&i).is_err());
}

/// 寸法が無い部品は一覧に残る（干渉の確認と同じ理由の型）。判定は箱を持つ部品だけ。
#[test]
fn parts_without_a_size_are_listed() {
    let mut i = input(
        vec![cube("A", [3.0, 0.0, 0.0], 1.0)],
        vec![carrier("EPT", ConeKind::Plume)],
    );
    i.unsized_parts = vec!["Z".to_owned()];
    let out = run(&i);
    assert_eq!(out.skipped.len(), 1);
    assert_eq!(out.skipped[0].id, "Z");
    assert_eq!(out.parts_with_box, 1);
}

/// 噴流と視野は同じ判定: 種類だけが違い、同じ配置なら同じ角度・距離になる。
#[test]
fn plume_and_field_of_view_share_one_judgement() {
    let boxes = || vec![cube("P", [3.0, 2.5, 0.0], 1.0)];
    let a = run(&input(boxes(), vec![carrier("X", ConeKind::Plume)]));
    let b = run(&input(boxes(), vec![carrier("X", ConeKind::FieldOfView)]));
    let (x, y) = (&a.cones[0].obstructions[0], &b.cones[0].obstructions[0]);
    close(x.min_angle.value(), y.min_angle.value());
    close(x.min_distance.value(), y.min_distance.value());
    assert_eq!(a.cones[0].kind, ConeKind::Plume);
    assert_eq!(b.cones[0].kind, ConeKind::FieldOfView);
}

/// 承知済みの（担い手, 部品）は、円錐に入る部品として残り（フラグと理由つき）、判定は ok。承知していない部品は警告のまま。
/// 順のある組なので、担い手と部品を取り違えた承知は効かない。
#[test]
fn an_acknowledged_obstruction_is_listed_and_does_not_warn() {
    let mut i = input(
        vec![
            cube("PADDLE", [3.0, 0.0, 0.0], 1.0),
            cube("BOOM", [6.0, 0.0, 0.0], 1.0),
        ],
        vec![carrier("EPT", ConeKind::Plume)],
    );
    i.acknowledged = vec![Acknowledgement {
        first: "EPT".to_owned(),
        second: "PADDLE".to_owned(),
        reason: "paddle box".to_owned(),
        configuration: None,
    }];
    let out = run(&i);
    let obs = &out.cones[0].obstructions;
    assert_eq!(obs.len(), 2);
    assert!(obs[0].acknowledged && obs[0].reason.as_deref() == Some("paddle box"));
    assert!(!obs[1].acknowledged && obs[1].reason.is_none());
    let check = |key: &str| out.checks.iter().find(|c| c.key == key).unwrap();
    assert_eq!(check("obstruction:EPT:PADDLE").verdict, Verdict::Ok);
    assert!(
        check("obstruction:EPT:PADDLE")
            .message
            .starts_with("Acknowledged: paddle box. ")
    );
    assert_eq!(check("obstruction:EPT:BOOM").verdict, Verdict::Warning);
    // 取り違えた並び（部品, 担い手）は効かない
    i.acknowledged = vec![Acknowledgement {
        first: "PADDLE".to_owned(),
        second: "EPT".to_owned(),
        reason: "wrong way".to_owned(),
        configuration: None,
    }];
    assert!(
        run(&i).cones[0]
            .obstructions
            .iter()
            .all(|o| !o.acknowledged)
    );
}

/// 半幅 (1, 3, 1) と軸 (0.6, 0.8, 0) では、x = 1 が y = 3 より先なので頂点は (1, 4/3, 0)。
#[test]
fn an_oblique_axis_starts_at_the_first_face_it_crosses() {
    let mut own = cube("SENSOR", [0.0; 3], 2.0);
    own.size.y = 6.0;
    let mut c = carrier("SENSOR", ConeKind::FieldOfView);
    c.axis = Some(Vec3::new(0.6, 0.8, 0.0));
    let out = run(&input(vec![own, cube("B", [1.2, 1.6, 0.0], 0.1)], vec![c]));
    let cone = &out.cones[0];
    close(cone.apex.x, 1.0);
    close(cone.apex.y, 4.0 / 3.0);
    assert_eq!(cone.obstructions[0].part, "B");
    close(cone.obstructions[0].min_angle.value(), 0.0);
    close(
        cone.obstructions[0].min_distance.value(),
        0.15_f64.hypot(1.55 - 4.0 / 3.0),
    );
}

/// 担い手がすべて飛ばされて 1 つも判定できなかったときは、`ok` ではなく警告（「問題なし」と読ませない）。
/// 担い手が無い（判定する対象がもともと無い）ときは `ok` のまま。
#[test]
fn nothing_judged_because_every_carrier_was_skipped_is_a_warning() {
    let mut no_half = carrier("A", ConeKind::FieldOfView);
    no_half.half_angle = None;
    let out = run(&input(vec![cube("X", [3.0, 0.0, 0.0], 1.0)], vec![no_half]));
    assert_eq!(out.cones_judged, 0);
    assert_eq!(out.checks[0].verdict, Verdict::Warning);
    let none = run(&input(vec![cube("X", [3.0, 0.0, 0.0], 1.0)], vec![]));
    assert_eq!(none.checks[0].verdict, Verdict::Ok);
}

/// 書かれた頂点を使う。箱の外の頂点も含めて、既定の距離の上限は何も除かない。
#[test]
fn a_written_apex_replaces_the_box_exit() {
    let mut c = carrier("EPT", ConeKind::Plume);
    c.apex = Some(Vec3::new(-3.0, 0.0, 0.0));
    let out = run(&input(
        vec![
            cube("EPT", [0.0, 0.0, 0.0], 0.2),
            cube("X", [2.0, 0.0, 0.0], 0.2),
        ],
        vec![c],
    ));
    close(out.cones[0].apex.x, -3.0);
    close(out.cones[0].obstructions[0].min_distance.value(), 4.9);
}

/// 2 本のノズルが同じ部品に当たれば、円錐は 2 つのまま、検査は（担い手, 部品）で 1 件にまとまり、文に両方の名前が出る。
/// 承知は組に効くので、1 件の承知で両方が `ok` になる。
#[test]
fn two_nozzles_hitting_one_part_make_one_check() {
    let nozzle = |name: &str, y: f64| {
        let mut c = carrier("RCS", ConeKind::Plume);
        c.nozzle = Some(name.to_owned());
        c.apex = Some(Vec3::new(0.0, y, 0.0));
        c
    };
    let mut i = input(
        vec![cube("X", [2.0, 0.0, 0.0], 0.2)],
        vec![nozzle("a", 0.0), nozzle("b", 0.1)],
    );
    let out = run(&i);
    assert_eq!((out.cones.len(), out.cones_obstructed), (2, 2));
    assert_eq!(out.checks.len(), 1);
    assert_eq!(out.checks[0].key, "obstruction:RCS:X");
    assert!(
        out.checks[0].message.contains("nozzle `a`")
            && out.checks[0].message.contains("nozzle `b`")
    );
    i.acknowledged = vec![Acknowledgement {
        first: "RCS".into(),
        second: "X".into(),
        reason: "known".into(),
        configuration: None,
    }];
    assert_eq!(run(&i).checks[0].verdict, Verdict::Ok);
}
