//! 関節の走査に共通の部分のテスト（格子・区間・見落としの上限・固定の関節）。

use super::*;

const DEG: f64 = std::f64::consts::PI / 180.0;

fn joint(range: Option<[f64; 2]>, fixed: Option<f64>) -> SweptJoint {
    SweptJoint {
        id: "J".to_owned(),
        axis: Vec3::Z,
        pivot: Vec3::ZERO,
        range: range.map(|r| r.map(Qty::from_raw)),
        fixed_angle: fixed.map(Qty::from_raw),
        moves: vec!["P".to_owned()],
    }
}

/// 全周は 5° 刻みで 73 サンプル、範囲の両端を含む。質量特性の走査と同じ格子（`MAX_STEP`）。
#[test]
fn a_range_less_joint_is_a_full_turn_on_the_mass_properties_grid() {
    let s = joint(None, None).samples().unwrap().unwrap();
    assert_eq!(s.angles.len(), 73);
    assert!((s.step - MAX_STEP).abs() < 1e-12);
    assert!((s.angles[0] + std::f64::consts::PI).abs() < 1e-12);
    assert!((s.angles[72] - std::f64::consts::PI).abs() < 1e-12);
}

/// 範囲 0〜12° は 5° 以下の等間隔 3 つ割り（4 サンプル、刻み 4°）で、両端を含む。
#[test]
fn a_short_range_is_split_evenly_with_both_ends() {
    let s = joint(Some([0.0, 12.0 * DEG]), None)
        .samples()
        .unwrap()
        .unwrap();
    assert_eq!(s.angles.len(), 4);
    assert!((s.step - 4.0 * DEG).abs() < 1e-12);
    assert!((s.angles[3] - 12.0 * DEG).abs() < 1e-12);
}

/// 固定の関節は書かれた角度の 1 つだけ。角度 0 は書かれた姿勢と同じなので走査しない。
#[test]
fn a_fixed_joint_is_one_sample_and_angle_zero_is_not_swept() {
    let s = joint(None, Some(30.0 * DEG)).samples().unwrap().unwrap();
    assert_eq!(s.angles, vec![30.0 * DEG]);
    assert_eq!(s.step, 0.0);
    assert!(joint(None, Some(0.0)).samples().unwrap().is_none());
}

#[test]
fn an_inverted_range_is_an_input_error() {
    assert!(joint(Some([1.0, 1.0]), None).samples().is_err());
}

/// 軸から 1 m の点は、刻み 5° の格子で最も近いサンプルまで高々 `2·1·sin(5°/4)` = 弦 1 つ分しか動かない。
#[test]
fn the_miss_margin_is_the_chord_of_a_quarter_step() {
    let h = 5.0 * DEG;
    let expect = 2.0 * (h / 4.0).sin();
    assert!((miss_margin(1.0, h) - expect).abs() < 1e-15);
    // 隣り合うサンプルの間の弦は 2·sin(h/2)（見落としの上限の 2 倍に近い）
    assert!(2.0 * (h / 2.0).sin() > miss_margin(1.0, h));
}

/// 連続する真の区間から区間を作る。端のサンプルを含み、途切れれば別の区間。
#[test]
fn intervals_group_consecutive_hits() {
    let angles = [0.0, 1.0, 2.0, 3.0, 4.0];
    let got = intervals(&angles, &[false, true, true, false, true]);
    assert_eq!(got.len(), 2);
    assert_eq!(
        (got[0].from_angle.value(), got[0].to_angle.value()),
        (1.0, 2.0)
    );
    assert_eq!(
        (got[1].from_angle.value(), got[1].to_angle.value()),
        (4.0, 4.0)
    );
    assert!(intervals(&angles, &[false; 5]).is_empty());
}

/// 軸から測る距離は、軸に沿った成分を除く。軸（z）の上にある球は半径だけ。
#[test]
fn the_reach_is_measured_from_the_axis() {
    let j = joint(None, None);
    assert!((j.reach(&[(Vec3::new(0.0, 0.0, 5.0), 0.1)]) - 0.1).abs() < 1e-12);
    assert!((j.reach(&[(Vec3::new(3.0, 4.0, 5.0), 0.5)]) - 5.5).abs() < 1e-12);
}

/// 動く球が支点のまわりに回って通る領域と離れている組は、どの角度でも交わらない。
#[test]
fn orbit_disjoint_is_conservative() {
    // 支点が原点。動く球は半径 1 の円の上（中心 1、半径 0.1 → 通る領域は 1.1 まで）、動かない球は 3 の位置
    assert!(orbit_disjoint(
        (Vec3::X, 0.1),
        Vec3::ZERO,
        (Vec3::new(3.0, 0.0, 0.0), 0.5)
    ));
    assert!(!orbit_disjoint(
        (Vec3::X, 0.1),
        Vec3::ZERO,
        (Vec3::new(1.5, 0.0, 0.0), 0.5)
    ));
}

/// 幅が数周を超える範囲（`0 .. 1e8 rad` は約 10 億の角度になる）は、配列を確保する前に入力の誤りにする。
/// 4 周ちょうどは通り、刻み 5° で 288 区間になる。
#[test]
fn a_range_wider_than_four_turns_is_refused_before_allocating() {
    let wide = joint(Some([0.0, 1.0e8]), None);
    assert!(matches!(
        wide.samples(),
        Err(AnalysisError::InvalidInput(m)) if m.contains("four turns")
    ));
    let four_turns = joint(Some([0.0, MAX_TRAVEL]), None)
        .samples()
        .unwrap()
        .unwrap();
    assert_eq!(four_turns.angles.len(), 289);
    assert!(four_turns.step <= MAX_STEP);
    // 幅の検査を通らない呼び出しでも、確保の前に区間の数で止まる（切り詰めない）
    assert!(matches!(
        grid("J", 0.0, 1.0e8, MAX_STEP),
        Err(AnalysisError::InvalidInput(m)) if m.contains("sample intervals")
    ));
    assert!(grid("J", 0.0, 1.0e8, MAX_STEP).is_err());
    assert!(grid("J", 0.0, std::f64::consts::TAU, MAX_STEP).is_ok());
}
