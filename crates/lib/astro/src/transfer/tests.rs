//! 遷移の式の手計算・文献値との比較。

use super::*;
use crate::constants::{MU_EARTH, R_EARTH};

fn close(a: f64, b: f64, tol: f64) {
    assert!(
        (a - b).abs() <= tol,
        "difference between {a} and {b} exceeds {tol}"
    );
}

/// LEO 400 → 550 km のホーマン遷移。手計算:
/// `Δv₁ = √(μ/r₁)(√(2r₂/(r₁+r₂)) − 1)`、`Δv₂ = √(μ/r₂)(1 − √(2r₁/(r₁+r₂)))`。合計 ≈ 83.5 m/s。
#[test]
fn hohmann_leo_400_to_550_km() {
    let (r1, r2) = (R_EARTH + 400e3, R_EARTH + 550e3);
    let t = hohmann(MU_EARTH, r1, r2).unwrap();
    let dv1 = (MU_EARTH / r1).sqrt() * ((2.0 * r2 / (r1 + r2)).sqrt() - 1.0);
    let dv2 = (MU_EARTH / r2).sqrt() * (1.0 - (2.0 * r1 / (r1 + r2)).sqrt());
    assert_eq!(t.burns.len(), 2);
    close(t.burns[0].delta_v_m_s, dv1, 1e-9);
    close(t.burns[1].delta_v_m_s, dv2, 1e-9);
    close(t.total_m_s(), 83.5, 0.1);
    // 遷移楕円の半周 π√(a³/μ)、a = (r₁ + r₂)/2 ≈ 47 分
    let a = 0.5 * (r1 + r2);
    close(t.coast_s, PI * (a * a * a / MU_EARTH).sqrt(), 1e-6);
    close(t.coast_s / 60.0, 47.1, 0.1);
    // 下げる向きも同じ ΔV（噴射の順が逆）
    let down = hohmann(MU_EARTH, r2, r1).unwrap();
    close(down.total_m_s(), t.total_m_s(), 1e-9);
}

/// Curtis, *Orbital Mechanics for Engineering Students* Example 6.3 と同じ条件（μ = 398 600 km³/s²、7 000 km → 105 000 km の
/// 円軌道、中間の遠点 210 000 km）の手計算: ホーマン 2.787 + 1.260 = 4.047 km/s、バイエリプティック
/// 2.952 + 0.775 + 0.301 = 4.029 km/s（比が 11.94 を超えるのでバイエリプティックが安い）。
#[test]
fn bi_elliptic_beats_hohmann_for_a_large_ratio() {
    let mu = 398_600e9;
    let (ra, rc, rb) = (7_000e3, 105_000e3, 210_000e3);
    let h = hohmann(mu, ra, rc).unwrap();
    let b = bi_elliptic(mu, Apsides::circular(ra), Apsides::circular(rc), rb, 0.0).unwrap();
    close(h.total_m_s() / 1e3, 4.0467, 5e-4);
    close(b.total_m_s() / 1e3, 4.0287, 5e-4);
    assert_eq!(b.burns.len(), 3);
    // 中間の遠点が目標と同じならホーマンと同じ
    let same = bi_elliptic(mu, Apsides::circular(ra), Apsides::circular(rc), rc, 0.0).unwrap();
    close(same.total_m_s(), h.total_m_s(), 1e-6);
    assert!(bi_elliptic(mu, Apsides::circular(ra), Apsides::circular(rc), ra, 0.0).is_err());
}

/// 平面変更 `2 v sin(θ/2)`。LEO（約 7.6 km/s）で 1° ≈ 133 m/s。
#[test]
fn plane_change_by_hand() {
    let r = R_EARTH + 550e3;
    let v = (MU_EARTH / r).sqrt();
    let dv = plane_change_m_s(v, 1f64.to_radians());
    close(dv, 2.0 * v * 0.5f64.to_radians().sin(), 1e-9);
    close(dv, 132.4, 0.2);
    // 同じ半径の円軌道どうしの遷移は平面変更の 1 回だけ
    let t = apse_transfer(
        MU_EARTH,
        Apsides::circular(r),
        Apsides::circular(r),
        1f64.to_radians(),
    )
    .unwrap();
    assert_eq!(t.burns.len(), 1);
    close(t.total_m_s(), dv, 1e-9);
    assert_eq!(t.coast_s, 0.0);
}

/// 高度を上げながらの平面変更は遠い方の噴射に合わせる（合わせた方が分けるより安い）。
#[test]
fn plane_change_is_combined_with_the_outer_burn() {
    let (r1, r2) = (R_EARTH + 400e3, R_EARTH + 550e3);
    let angle = 0.5f64.to_radians();
    let t = apse_transfer(
        MU_EARTH,
        Apsides::circular(r1),
        Apsides::circular(r2),
        angle,
    )
    .unwrap();
    let h = hohmann(MU_EARTH, r1, r2).unwrap();
    let separate = h.total_m_s() + plane_change_m_s((MU_EARTH / r2).sqrt(), angle);
    assert!(t.total_m_s() < separate);
    close(t.burns[0].delta_v_m_s, h.burns[0].delta_v_m_s, 1e-9);
}

/// 円軌道 600 km から近地点 250 km への離脱は 1 回噴射（遠地点で減速）。手計算 `v_c − v_apo`。
#[test]
fn deorbit_lowers_perigee_with_one_burn() {
    let (r, rp) = (R_EARTH + 600e3, R_EARTH + 250e3);
    let t = apse_transfer(MU_EARTH, Apsides::circular(r), Apsides::new(rp, r), 0.0).unwrap();
    assert_eq!(t.burns.len(), 1);
    let vc = (MU_EARTH / r).sqrt();
    let va = (MU_EARTH * (2.0 / r - 2.0 / (r + rp))).sqrt();
    close(t.total_m_s(), vc - va, 1e-9);
    close(t.total_m_s(), 97.84, 0.01);
    assert_eq!(t.coast_s, 0.0);
}

/// Edelbaum: 傾斜角を変えなければ円軌道の速さの差。LEO 300 km（28.5°）→ GEO（0°）は約 5.9 km/s
/// （手計算 √(v₀² + v₁² − 2v₀v₁cos(π/2 · 28.5°))、v₀ = 7.726 km/s、v₁ = 3.075 km/s）。
#[test]
fn edelbaum_by_hand() {
    let (a0, a1) = (R_EARTH + 400e3, R_EARTH + 550e3);
    let coplanar = edelbaum(MU_EARTH, a0, a1, 0.0).unwrap();
    close(
        coplanar,
        (MU_EARTH / a0).sqrt() - (MU_EARTH / a1).sqrt(),
        1e-9,
    );
    // 低推力の螺旋はホーマンより少しだけ高い（同じ 2 円の間では |v₀ − v₁| ≥ ホーマン）
    assert!(coplanar >= hohmann(MU_EARTH, a0, a1).unwrap().total_m_s());
    let geo = 42_164e3;
    let leo = R_EARTH + 300e3;
    let dv = edelbaum(MU_EARTH, leo, geo, 28.5f64.to_radians()).unwrap();
    let (v0, v1) = ((MU_EARTH / leo).sqrt(), (MU_EARTH / geo).sqrt());
    let hand = (v0 * v0 + v1 * v1 - 2.0 * v0 * v1 * (0.5 * PI * 28.5f64.to_radians()).cos()).sqrt();
    close(dv, hand, 1e-9);
    close(dv / 1e3, 5.95, 0.05);
}

/// Robbins の倍率: 小さい弧で 1 + Φ²/24、Φ = 90° で (π/4)/sin(π/4) = 1.1107。
#[test]
fn finite_burn_factor_by_hand() {
    close(finite_burn_factor(0.0), 1.0, 1e-15);
    close(finite_burn_factor(0.1), 1.0 + 0.01 / 24.0, 1e-6);
    close(finite_burn_factor(0.5 * PI), 1.110_720_7, 1e-6);
}

/// 有限噴射: 推力が大きければインパルスと同じ。噴射時間は使った推薬の m_p v_e / F。
#[test]
fn finite_burn_converges_and_matches_the_rocket_equation() {
    let r = R_EARTH + 550e3;
    let n = (MU_EARTH / (r * r * r)).sqrt();
    let ve = crate::rocket::exhaust_velocity(220.0);
    let quick = finite_burn(50.0, n, 1.0e4, ve, 10.0).unwrap();
    close(quick.delta_v_m_s, 50.0, 1e-6);
    // 0.5 N・10 kg・50 m/s → 噴射時間 ≈ 1000 s、弧 ≈ 63°。損失は約 5 %
    let slow = finite_burn(50.0, n, 0.5, ve, 10.0).unwrap();
    let mp = crate::rocket::propellant_for(ve, 10.0, slow.delta_v_m_s).unwrap();
    close(slow.burn_time_s, mp * ve / 0.5, 1e-6);
    close(
        slow.delta_v_m_s,
        50.0 * finite_burn_factor(n * slow.burn_time_s),
        1e-6,
    );
    assert!(slow.delta_v_m_s > 50.0 && slow.delta_v_m_s < 55.0);
    // 半周を超える噴射は使えない
    assert!(finite_burn(50.0, n, 0.01, ve, 10.0).is_err());
}

#[test]
fn invalid_orbits_are_rejected() {
    assert!(hohmann(MU_EARTH, -1.0, 7e6).is_err());
    assert!(hohmann(0.0, 7e6, 7e6).is_err());
    assert!(edelbaum(MU_EARTH, f64::NAN, 7e6, 0.0).is_err());
}

#[test]
fn bi_elliptic_coast_excludes_omitted_endpoint_burns() {
    let (low, high) = (7e6, 105e6);
    let mu = crate::constants::MU_EARTH;
    let half_period = std::f64::consts::PI * (((low + high) / 2.0_f64).powi(3) / mu).sqrt();
    for (from, to) in [(low, high), (high, low)] {
        let out = bi_elliptic(
            mu,
            Apsides::circular(from),
            Apsides::circular(to),
            high,
            0.0,
        )
        .unwrap();
        assert_eq!(out.burns.len(), 2);
        assert!(
            (out.coast_s - half_period).abs() < 1e-8,
            "{} vs {half_period} s",
            out.coast_s
        );
    }
}

/// 微小な角度の ΔV が余弦の丸めで 0 にならない（`2 v sin(θ/2)`）。
#[test]
fn a_tiny_plane_change_keeps_its_delta_v() {
    let v = 7500.0;
    let theta = 1e-9;
    close(plane_change_m_s(v, theta) / (v * theta), 1.0, 1e-9);
    close(combined_burn_m_s(7500.0, 7500.0 + 1e-6, 0.0), 1e-6, 1e-12);
}

/// 軌道の半径の組は、近点が正で遠点が近点以上でなければならない（フィールドを直接組んだ不正な値を通さない）。
#[test]
fn apsides_check_rejects_an_apoapsis_below_the_periapsis() {
    let bad = |periapsis_m, apoapsis_m| Apsides {
        periapsis_m,
        apoapsis_m,
    };
    assert!(bad(7e6, 8e6).check().is_ok());
    assert!(bad(7e6, 7e6).check().is_ok());
    assert!(bad(7e6, 6e6).check().is_err());
    assert!(bad(7e6, -1.0).check().is_err());
    assert!(bad(7e6, 0.0).check().is_err());
}

/// 短い飛行時間の高エネルギー（双曲線）の Lambert 解を、探索の下限で打ち切らずに解く。
#[test]
fn lambert_solves_a_very_short_hyperbolic_arc() {
    use crate::math::Vec3;
    let (r1, r2) = (Vec3::new(7.0e6, 0.0, 0.0), Vec3::new(0.0, 1.4e7, 0.0));
    for tof in [
        2.0, 5.0, 10.0, 30.0, 60.0, 100.0, 200.0, 300.0, 500.0, 800.0,
    ] {
        let sol = lambert(MU_EARTH, r1, r2, tof, true);
        let sol = sol.unwrap_or_else(|e| panic!("tof {tof}: {e}"));
        // 二体の保存量: 角運動量と比エネルギーが両端で一致する。
        let (h1, h2) = (r1.cross(sol.v1_m_s), r2.cross(sol.v2_m_s));
        assert!((h1 - h2).norm() < 1e-6 * h1.norm(), "tof {tof}: h");
        let e1 = 0.5 * sol.v1_m_s.norm_squared() - MU_EARTH / r1.norm();
        let e2 = 0.5 * sol.v2_m_s.norm_squared() - MU_EARTH / r2.norm();
        assert!(
            (e1 - e2).abs() < 1e-6 * e1.abs().max(1.0),
            "tof {tof}: energy"
        );
        // 双曲線なら、双曲線アノマリーから求めた飛行時間が与えた時間に一致する（保存量だけでは時間が合う保証にならない）。
        if e1 > 0.0 {
            let a = -MU_EARTH / (2.0 * e1);
            let p = h1.norm_squared() / MU_EARTH;
            let ecc = (1.0 - p / a).sqrt();
            let mean = |r: Vec3, v: Vec3| {
                let nu_abs = ((p / r.norm() - 1.0) / ecc).clamp(-1.0, 1.0).acos();
                let nu = if r.dot(v) >= 0.0 { nu_abs } else { -nu_abs };
                let f = 2.0 * (((ecc - 1.0) / (ecc + 1.0)).sqrt() * (0.5 * nu).tan()).atanh();
                ecc * f.sinh() - f
            };
            let n = (MU_EARTH / (-a).powi(3)).sqrt();
            let t = (mean(r2, sol.v2_m_s) - mean(r1, sol.v1_m_s)) / n;
            assert!(
                (t - tof).abs() < 1e-4 * tof,
                "tof {tof}: solved arc takes {t}"
            );
        }
    }
}

/// 日心の弧で、逆行の 270° の遷移を、速さが約 100 km/s を超える短い飛行時間でも解く（解は初めの探索の下限 `z = −4π²` の外にある双曲線）。
/// 両端の位置は 1 AU で直交。二体の保存量（角運動量・比エネルギー）が両端で一致し、解いた弧の飛行時間（双曲線アノマリー）が与えた時間に合う。
#[test]
fn lambert_solves_a_fast_retrograde_heliocentric_arc() {
    use crate::constants::{AU, GM_SUN};
    use crate::math::Vec3;
    let (r1, r2) = (Vec3::new(AU, 0.0, 0.0), Vec3::new(0.0, AU, 0.0));
    for tof in [5.0e5, 1.0e6, 1.52e6, 2.0e6] {
        let sol = lambert(GM_SUN, r1, r2, tof, false).unwrap_or_else(|e| panic!("tof {tof}: {e}"));
        let (h1, h2) = (r1.cross(sol.v1_m_s), r2.cross(sol.v2_m_s));
        assert!((h1 - h2).norm() < 1e-6 * h1.norm(), "tof {tof}: h");
        let e1 = 0.5 * sol.v1_m_s.norm_squared() - GM_SUN / r1.norm();
        let e2 = 0.5 * sol.v2_m_s.norm_squared() - GM_SUN / r2.norm();
        assert!((e1 - e2).abs() < 1e-6 * e1.abs(), "tof {tof}: energy");
        assert!(e1 > 0.0, "tof {tof}: hyperbolic");
        let a = -GM_SUN / (2.0 * e1);
        let p = h1.norm_squared() / GM_SUN;
        let ecc = (1.0 - p / a).sqrt();
        let mean = |r: Vec3, v: Vec3| {
            let nu_abs = ((p / r.norm() - 1.0) / ecc).clamp(-1.0, 1.0).acos();
            let nu = if r.dot(v) >= 0.0 { nu_abs } else { -nu_abs };
            let f = 2.0 * (((ecc - 1.0) / (ecc + 1.0)).sqrt() * (0.5 * nu).tan()).atanh();
            ecc * f.sinh() - f
        };
        let n = (GM_SUN / (-a).powi(3)).sqrt();
        let t = (mean(r2, sol.v2_m_s) - mean(r1, sol.v1_m_s)) / n;
        // 逆行の 270° の弧は近点を通る（双曲線アノマリーの符号が変わる）。時間は符号つきで比べる
        // （両端の速度を反転した誤った解は t = −tof になり、絶対値の比較では通ってしまう）
        assert!(
            (t - tof).abs() < 1e-4 * tof,
            "tof {tof}: solved arc takes {t}"
        );
    }
}
