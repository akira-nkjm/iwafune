//! 厚い板を突き合わせた箱（issue #564）。パネルの端が相手の中央面から板厚の半分ずれる箱で、既定の許容差が板厚から決まること、
//! つながらないパネルの注意、レールの支持が最も近い節点を選ぶことを確かめる。

use super::*;
use std::f64::consts::PI;

/// 立方体の外寸（辺の長さ）[m]。
const L: f64 = 0.3;
/// 板厚 [m]（箱の辺の 2 %。薄板の理論の範囲で、板厚の半分 3 mm が従来の既定の許容差 1 mm を超える）。
const T: f64 = 0.006;

/// 突き合わせた 6 枚の箱。Z の板（上下）は外寸いっぱい、X の板はその間（z は L − 2T）、Y の板は X の板の間（x も z も L − 2T）。
/// どの端も、相手の中央面から板厚の半分だけ離れる（例: X の板の z の端は ±(L/2 − T)、Z の板の中央面は ±(L/2 − T/2)）。
fn butted_box() -> Vec<ModalFemPanel> {
    use ModalFemAxis::*;
    let mid = L / 2.0 - T / 2.0;
    let inner = L - 2.0 * T;
    let mut v = Vec::new();
    for (name, s) in [("P", 1.0), ("N", -1.0)] {
        v.push(panel(
            &format!("{name}Z"),
            Z,
            [0.0, 0.0, s * mid],
            [L, L],
            T,
            0.33,
        ));
        v.push(panel(
            &format!("{name}X"),
            X,
            [s * mid, 0.0, 0.0],
            [L, inner],
            T,
            0.33,
        ));
        v.push(panel(
            &format!("{name}Y"),
            Y,
            [0.0, s * mid, 0.0],
            [inner, inner],
            T,
            0.33,
        ));
    }
    v
}

/// 角が噛み合わない箱: X と Y の板が互いの手前（板厚だけ内側）で終わり、外接の箱の縦の辺の上には節点が無い
/// （X の板の端は Y の板の中央面から板厚の半分だけ手前）。z の端は X・Y の板が決め、Z の板はその内側に入る。
fn staggered_box() -> Vec<ModalFemPanel> {
    use ModalFemAxis::*;
    let mid = L / 2.0 - T / 2.0;
    let inner = L - 2.0 * T;
    let mut v = Vec::new();
    for (name, s) in [("P", 1.0), ("N", -1.0)] {
        v.push(panel(
            &format!("{name}Z"),
            Z,
            [0.0, 0.0, s * mid],
            [inner, inner],
            T,
            0.33,
        ));
        v.push(panel(
            &format!("{name}X"),
            X,
            [s * mid, 0.0, 0.0],
            [inner, L],
            T,
            0.33,
        ));
        v.push(panel(
            &format!("{name}Y"),
            Y,
            [0.0, s * mid, 0.0],
            [inner, L],
            T,
            0.33,
        ));
    }
    v
}

fn written(mm: f64) -> Option<Qty<Length>> {
    Some(len(mm * 1.0e-3))
}

fn check<'a>(o: &'a ModalFemOutput, key: &str) -> Option<&'a crate::spec::Check> {
    o.checks.iter().find(|c| c.key == key)
}

/// 従来の既定（1 mm）では、板厚の半分（3 mm）のずれがあるので何もつながらず、剛体のモードだけが出て振動数が出ない。
/// 注意が、つながらない 6 枚すべてを名指しする。
#[test]
fn the_old_tolerance_joins_nothing_and_cautions() {
    let mut i = input(butted_box(), ModalFemSupport::Free);
    i.merge_tolerance = written(1.0);
    let o = solve(&i);
    assert!(o.joints.is_empty());
    assert!(o.modes.iter().all(|m| m.class == ModalFemModeClass::Rigid));
    assert!(o.lowest_axial.is_none() && o.lowest_lateral.is_none());
    let c = check(&o, cautions::UNCONNECTED_KEY).expect("a caution");
    assert_eq!(c.verdict, crate::spec::Verdict::Warning);
    for id in ["PX", "NX", "PY", "NY", "PZ", "NZ"] {
        assert!(c.message.contains(id), "{id} is named: {}", c.message);
    }
    assert!(
        c.message
            .contains("analysis.structure.modal.joint_tolerance")
    );
}

/// 設定が無ければ、許容差は「1 mm と、最も厚い板厚の半分 + 余裕の大きいほう」。書かれた値はそのまま。
#[test]
fn the_default_tolerance_follows_the_thickness() {
    let thin = input(box_panels(0.1, 0.2, 0.3, 0.0005), ModalFemSupport::Free);
    assert_eq!(merge_tolerance(&thin), DEFAULT_MERGE_TOLERANCE);
    let thick = input(butted_box(), ModalFemSupport::Free);
    let expected = T / 2.0 + MERGE_TOLERANCE_ALLOWANCE;
    assert!((merge_tolerance(&thick) - expected).abs() < 1e-15);
    assert!(merge_tolerance(&thick) > T / 2.0, "covers the offset");
    let mut set = thick;
    set.merge_tolerance = written(0.2);
    assert_eq!(merge_tolerance(&set), 0.2e-3);
}

/// 既定の許容差で 6 枚がつながり、注意は出ず、最低の弾性モードは有限で正。
/// 独立な見積もり: レール支持の箱の最低の固有値は、1 枚の板（上の板）が四辺固定で単独に振動する形を試行関数にしたレイリー商以下
/// （その試行関数は支持と接合の条件を満たし、ほかの板は静止なので質量も剛性も板 1 枚分。レイリーの原理）。
/// 試行関数 w = sin²(πx/a) sin²(πy/a) のレイリー商は手で積分でき、λ² = π²√(128/9) = 37.2（a は向かい合う板の中央面の間隔 L − T）。
/// 下側の目安は四辺単純支持 λ² = 2π²（辺が回転できる最も柔らかい支え。箱では隣の板が回転を拘束するのでこれより高いはず）。
#[test]
fn butted_box_is_joined_and_bracketed_by_plate_estimates() {
    let i = input(butted_box(), ModalFemSupport::Rails);
    let o = solve(&i);
    assert_eq!(o.joints.len(), 12, "all twelve edges of the box are joined");
    assert!(check(&o, cautions::UNCONNECTED_KEY).is_none());
    assert_eq!(o.rigid_body_modes, 0, "the rails hold the box");
    let first = o.modes.iter().map(hz).fold(f64::INFINITY, f64::min);
    assert!(first.is_finite() && first > 0.0);
    let a = L - T;
    let scale = (E_AL * T.powi(3) / (12.0 * (1.0 - 0.33 * 0.33)) / (RHO_AL * T)).sqrt();
    let from = |lambda2: f64| lambda2 / (2.0 * PI * a * a) * scale;
    let upper = from(PI * PI * (128.0_f64 / 9.0).sqrt());
    let lower = from(2.0 * PI * PI);
    println!("first {first} Hz, bracket [{lower}, {upper}] Hz");
    assert!(first <= upper, "Rayleigh upper bound: {first} vs {upper}");
    assert!(first >= lower, "simply supported plate: {first} vs {lower}");
}

/// レールは、箱の外接の辺の上に節点が無くても、最も近い節点を選び、使った距離を結果の注記に残す。
/// 角が噛み合わない箱では、外接の縦の辺（x・y とも端）の上に節点が無く、最も近い節点は板厚の半分（3 mm）離れる。
/// 既定の許容差ならパネルの端が合うので辺の上に節点ができ、注記は要らない。
#[test]
fn rails_pick_the_nearest_nodes_and_say_so() {
    let mut i = input(staggered_box(), ModalFemSupport::Rails);
    i.merge_tolerance = written(1.0);
    let o = solve(&i);
    assert!(o.model.fixed_dofs > 0);
    let c = check(&o, supports::RAIL_REACH_KEY).expect("a note on the distance used");
    assert!(c.message.contains("nearest nodes"), "{}", c.message);
    assert!(
        c.message.contains("3.00 mm"),
        "the 3 mm distance is stated: {}",
        c.message
    );
    let default = solve(&input(staggered_box(), ModalFemSupport::Rails));
    assert!(check(&default, supports::RAIL_REACH_KEY).is_none());
    assert!(
        default.joints.len() >= 12,
        "joined with the default tolerance"
    );
}

/// 到達距離（箱の短い辺の 1 割）より遠ければ、黙って別の拘束にせず、原因と直し方を述べる誤りにする。
#[test]
fn rails_fail_with_a_helpful_message_when_nothing_is_near() {
    // 板 1 枚だけ: 外接の箱が板と同じで、辺の上に節点がある（これは通る）。離れた 2 枚で外接の箱の角から遠い場合を作る。
    let far = vec![
        panel("A", ModalFemAxis::Z, [0.0, 0.0, 0.0], [0.4, 0.4], T, 0.33),
        panel("B", ModalFemAxis::Z, [0.0, 0.0, 0.4], [0.1, 0.1], T, 0.33),
    ];
    let err = ModalFem::run(&input(far, ModalFemSupport::Rails)).expect_err("no rail node");
    let text = err.to_string();
    assert!(text.contains("rails"), "{text}");
    assert!(
        text.contains("joint_tolerance"),
        "says how to fix it: {text}"
    );
}

/// 離したままのパネル（隙間が許容差より大きい）を注意が名指しし、つながった残りの板は名指さない。
#[test]
fn a_panel_left_apart_is_named() {
    let mut panels = butted_box();
    // PY を y 方向に 20 mm 外へ（隙間 > 3.5 mm）。格子が別になるのでつながらない
    for p in &mut panels {
        if p.id == "PY" {
            p.center[1] = len(L / 2.0 - T / 2.0 + 0.02);
        }
    }
    let o = solve(&input(panels, ModalFemSupport::Free));
    let c = check(&o, cautions::UNCONNECTED_KEY).expect("a caution");
    assert!(c.message.starts_with("PY share no node"), "{}", c.message);
    for id in ["PX", "NX", "NY", "PZ", "NZ"] {
        assert!(!c.message.contains(id), "{id} is joined: {}", c.message);
    }
}
