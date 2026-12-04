//! 惑星間の低推力の渦巻きの、手計算との比較。

use super::*;
use crate::constants::{AU, GM_MARS, GM_SUN, MU_EARTH, R_EARTH, R_MARS};
use crate::ephem::CentralBody;

fn close(a: f64, b: f64, tol: f64) {
    assert!(
        (a - b).abs() <= tol,
        "difference between {a} and {b} exceeds {tol}"
    );
}

/// 脱出の渦巻きの ΔV は円軌道の速さ。高度 300 km の地球周回: `√(μ_地球 / 6 678 137) = 7 725.8 m/s`
/// （Edelbaum の式の `a₁ → ∞` の極限なので、`a₁` を大きくした `edelbaum` が収束する）。
#[test]
fn escape_spiral_is_the_circular_speed() {
    let a = R_EARTH + 300e3;
    let dv = escape_spiral_m_s(MU_EARTH, a).unwrap();
    close(dv, 7_725.8, 0.1);
    close(dv, (MU_EARTH / a).sqrt(), 1e-9);
    // `a₁` を大きくしていくと、Edelbaum の式がこの極限に近づく（誤差は `v₁ = √(μ/a₁)` 程度）
    let mut last = f64::MAX;
    for a1 in [1e9, 1e11, 1e13, 1e15] {
        let err = (edelbaum(MU_EARTH, a, a1, 0.0).unwrap() - dv).abs();
        assert!(err < last);
        last = err;
    }
    // 誤差は `v₁ = √(μ/a₁)`（`a₁ = 1e15 m` で 0.63 m/s）を超えない
    let v1 = (MU_EARTH / 1e15_f64).sqrt();
    close(edelbaum(MU_EARTH, a, 1e15, 0.0).unwrap(), dv, v1);
}

#[test]
fn escape_spiral_rejects_bad_input() {
    assert!(escape_spiral_m_s(MU_EARTH, 0.0).is_err());
    assert!(escape_spiral_m_s(0.0, 7e6).is_err());
}

/// 地球 → 火星: 親のまわりの渦巻きは日心の円軌道の速さの差 `|v_E − v_M|` に、面の変更（約 1.85°）がわずかに加わる。
/// 手計算（Standish の長半径 1.00000260・1.52371040 AU）: `v_E = 29 784 m/s`、`v_M = 24 130 m/s`、差 5 654 m/s。
#[test]
fn earth_to_mars_spiral_matches_hand_calculation() {
    let (a_e, a_m) = (1.000_002_6 * AU, 1.523_710_4 * AU);
    let (v_e, v_m) = ((GM_SUN / a_e).sqrt(), (GM_SUN / a_m).sqrt());
    let leo = R_EARTH + 300e3;
    let lmo = R_MARS + 300e3;
    let s = interplanetary_spiral(CentralBody::Earth, leo, CentralBody::Mars, lmo).unwrap();
    close(s.escape_m_s, (MU_EARTH / leo).sqrt(), 1e-9);
    close(s.capture_m_s, (GM_MARS / lmo).sqrt(), 1e-9);
    // 面の変更 1.85° のぶん: √(v_E² + v_M² − 2 v_E v_M cos(π Δi / 2))
    let di = s.plane_change_rad;
    close(di.to_degrees(), 1.85, 0.02);
    let hand = (v_e * v_e + v_m * v_m - 2.0 * v_e * v_m * (0.5 * PI * di).cos()).sqrt();
    close(s.cruise_m_s, hand, 1e-6);
    // 同じ式の別の形 `√((v_E − v_M)² + 4 v_E v_M sin²(π Δi / 4))`。面の変更は約 160 m/s を足す
    let alt = ((v_e - v_m).powi(2) + 4.0 * v_e * v_m * (0.25 * PI * di).sin().powi(2)).sqrt();
    close(s.cruise_m_s, alt, 1e-6);
    close(s.cruise_m_s - (v_e - v_m).abs(), 161.0, 2.0);
    close(
        s.total_m_s(),
        s.escape_m_s + s.cruise_m_s + s.capture_m_s,
        1e-9,
    );
}

#[test]
fn plane_angle_is_symmetric_and_zero_for_the_same_body() {
    let e = CentralBody::Earth;
    let m = CentralBody::Mars;
    // `acos` は 1 の近くで鋭敏（丸め誤差 1e-16 が 1e-8 rad になる）
    close(e.orbit_plane_angle_rad(e).unwrap(), 0.0, 1e-6);
    close(
        e.orbit_plane_angle_rad(m).unwrap(),
        m.orbit_plane_angle_rad(e).unwrap(),
        1e-12,
    );
    assert!(e.orbit_plane_angle_rad(CentralBody::Moon).is_none());
    assert!(CentralBody::Sun.orbit_plane_angle_rad(m).is_none());
}

#[test]
fn only_sibling_bodies_are_accepted() {
    let a = R_EARTH + 300e3;
    for (from, to) in [
        (CentralBody::Earth, CentralBody::Moon),
        (CentralBody::Moon, CentralBody::Earth),
        (CentralBody::Earth, CentralBody::Earth),
        (CentralBody::Sun, CentralBody::Mars),
    ] {
        assert!(
            interplanetary_spiral(from, a, to, a).is_err(),
            "{from:?} {to:?}"
        );
    }
}
