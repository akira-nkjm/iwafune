use super::*;
use crate::ephem::CentralBody;
use crate::force::{CraftValues, ELEMENT_ORBIT_ZONAL_DEGREE, ForceConfig};
use crate::orbit::{OrbitElements, mean_to_osculating_state};
use crate::time::Epoch;
use sat_units::typed::Qty;

fn epoch() -> Epoch {
    Epoch::parse("2030-03-20T00:00:00Z").expect("epoch")
}

/// 機体の値の無い、要素の軌道の既定の力（重力と第三体だけ）。
fn defaults() -> ForceConfig {
    ForceConfig::element_orbit_defaults(CentralBody::Earth, ELEMENT_ORBIT_ZONAL_DEGREE)
        .expect("forces")
}

/// 高度 550 km・傾斜角 `inc_deg`・離心率 `e` の、J2 の平均要素で書いた地球の軌道。
fn leo(inc_deg: f64, e: f64) -> OrbitSpec {
    OrbitSpec::new(
        epoch(),
        OrbitElements::with_defaults(
            Qty::from_raw(CentralBody::Earth.radius_m() + 550e3),
            Qty::from_raw(inc_deg.to_radians()),
            Some(e),
            Some(Qty::from_raw(0.7)),
            Some(Qty::from_raw(0.3)),
            Some(Qty::from_raw(1.1)),
        ),
        Propagator::J2,
    )
}

/// 平均要素の数値伝播の元期の状態は、平均 → 接触の換算（`mean_to_osculating_state`）の状態そのもの（積分前なので厳密に一致）。
#[test]
fn the_epoch_state_is_the_converted_osculating_state() {
    let spec = leo(97.6, 0.001)
        .with_numerical_mean(defaults())
        .expect("accepted");
    let x = spec.state_at(0.0).expect("state");
    let want = mean_to_osculating_state(
        CentralBody::Earth,
        epoch(),
        &spec.kepler_elements().expect("elements"),
    )
    .expect("conversion");
    assert!((x.r_eci - want.r_eci).norm() < 1e-6);
    assert!((x.v_eci - want.v_eci).norm() < 1e-9);
}

/// 1 日にわたって、数値の軌道は J2 の平均要素の解析解から短周期項の大きさ ほどしかずれない。
/// 短周期項の大きさは J2 (Re/a)² a（550 km で ~6.3 km）の数倍（Brouwer の 1 次の振幅は係数 3/2 から数 ×1）で、
/// 長半径が同じ平均要素（換算が保つ）なので周期はそろい、along-track に周回ごとのずれは溜まらない。
/// 上限は係数 5（3/2 の振幅が位置・along-track の両方に出る分と、第三体・2 次の J2 の小さな項の余裕）。
#[test]
fn one_day_stays_within_a_few_short_period_amplitudes_of_the_analytic_j2() {
    let analytic = leo(97.6, 0.001);
    let numerical = analytic.with_numerical_mean(defaults()).expect("accepted");
    let times: Vec<f64> = (0..=288).map(|k| f64::from(k) * 300.0).collect();
    let a = analytic.states_at(&times).expect("analytic");
    let n = numerical.states_at(&times).expect("numerical");
    let amplitude = CentralBody::Earth.j2()
        * (CentralBody::Earth.radius_m() / analytic.elements.semi_major_axis.value()).powi(2)
        * analytic.elements.semi_major_axis.value();
    let worst = a
        .iter()
        .zip(&n)
        .map(|(x, y)| (x.r_eci - y.r_eci).norm())
        .fold(0.0, f64::max);
    assert!(worst > 0.1 * amplitude, "the paths must differ: {worst}");
    assert!(worst < 5.0 * amplitude, "{worst} m vs {amplitude} m");
}

/// 解析的に読む量は書かれた平均要素のまま（周期・高度・平均要素の永年変化は J2 と同じ）。
#[test]
fn elements_read_analytically_are_unchanged() {
    let j2 = leo(97.6, 0.001);
    let numerical = j2.with_numerical_mean(defaults()).expect("accepted");
    assert_eq!(numerical.period_s(), j2.period_s());
    assert_eq!(numerical.altitude_m(), j2.altitude_m());
    let (a, b) = (
        numerical.mean_elements_at(86_400.0).expect("mean"),
        j2.mean_elements_at(86_400.0).expect("mean"),
    );
    assert_eq!(a, b);
}

/// 換算が受けない軌道（臨界傾斜角・赤道面に近い・離心率 0.5 以上）は理由つきの誤りで、J2 のまま残せる。
#[test]
fn orbits_the_conversion_rejects_are_refused_with_a_reason() {
    for (inc, e) in [(63.4349, 0.001), (0.0, 0.0), (97.6, 0.6)] {
        let err = leo(inc, e)
            .with_numerical_mean(defaults())
            .expect_err("rejected");
        assert!(!err.to_string().is_empty(), "{inc} {e}");
    }
}

/// 抗力を足した 1 日後の along-track のずれは、手計算の見積もりの範囲に入る。
///
/// 手計算（円軌道・接線方向の一定の減速 `a_d`）: 長半径の変化 `da/dt = −2 a_d / n`、平均運動の変化 `dn/dt = −(3/2)(n/a) da/dt = 3 a_d / a`、
/// 位相のずれ `Δθ = (3/2)(a_d / a) t²`、along-track のずれ `Δs = a Δθ = (3/2) a_d t²`（直接の変位 `½ a_d t²` の 3 倍。
/// 抗力が軌道エネルギーを奪い、周期が縮んで位相が先へ進むため）。
/// `a_d = ½ ρ Cd (A/m) v²`。密度は指数大気（Vallado, 4th ed., Table 8-4）の 500 km 層 ρ0 = 6.967e-13 kg/m³・H = 63.822 km から、
/// 550 km で `ρ = 6.967e-13 · exp(−50/63.822) = 3.189e-13`。Cd = 2.2、A/m = 0.01 m²/kg、v = √(μ/a) = 7.59 km/s で `a_d = 2.0e-7 m/s²`、
/// 1 日で `(3/2) a_d t² = 2.3 km`（直接の変位だけなら ½ a_d t² = 0.75 km。同じ桁）。
/// 許す幅（調整した値ではなく、見積もりに入れていない効きの上下限）:
/// - 密度: 円軌道の高度は赤道上で 550 km、極の近くで扁平の分（f R ≈ 21.4 km）だけ高い。密度は最大でも赤道上の値、
///   最小でも 571.4 km の値 `exp(−21.4/63.822) = 0.715` 倍。周回で平均すると 0.85 倍ほどで、範囲の中に入る。
/// - 風の相対速度: 地球の自転 ωr ≈ 0.5 km/s が `v_rel²` を傾斜角 97.6° で ≈ +2 % 動かす。余裕として ±3 %。
#[test]
fn drag_shifts_the_along_track_position_by_the_hand_estimate_after_one_day() {
    let orbit = leo(97.6, 0.0);
    let craft = CraftValues {
        mass_kg: Some(100.0),
        drag_area_m2: Some(1.0),
        drag_coefficient: Some(2.2),
        srp_area_m2: None,
        reflectivity: Some(1.3),
    };
    let with = ForceConfig::element_orbit_with_craft(CentralBody::Earth, 2, &craft)
        .expect("forces")
        .forces;
    assert!(with.drag.is_some() && with.srp.is_none());
    let t = 86_400.0;
    let a = orbit.elements.semi_major_axis.value();
    let v = (CentralBody::Earth.gm() / a).sqrt();
    let rho = 6.967e-13 * (-50.0_f64 / 63.822).exp();
    let a_d = 0.5 * rho * 2.2 * 0.01 * v * v;
    let hand = 1.5 * a_d * t * t;
    let plain = orbit.with_numerical_mean(defaults()).expect("plain");
    let dragged = orbit.with_numerical_mean(with).expect("dragged");
    let (p, d) = (
        plain.state_at(t).expect("plain state"),
        dragged.state_at(t).expect("dragged state"),
    );
    let shift = (p.r_eci - d.r_eci).norm();
    let (low, high) = (0.715 * 0.97 * hand, 1.03 * hand);
    assert!(
        shift > low && shift < high,
        "{shift} m outside [{low}, {high}] (hand {hand} m, direct displacement {} m)",
        0.5 * a_d * t * t
    );
}
