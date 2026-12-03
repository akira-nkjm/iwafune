use super::*;
use crate::ephem::CentralBody;
use crate::orbit::{OrbitElements, mean_to_osculating_state};
use crate::time::Epoch;
use sat_units::typed::Qty;

fn epoch() -> Epoch {
    Epoch::parse("2030-03-20T00:00:00Z").expect("epoch")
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
    let spec = leo(97.6, 0.001).with_numerical_mean().expect("accepted");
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
    let numerical = analytic.with_numerical_mean().expect("accepted");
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
    let numerical = j2.with_numerical_mean().expect("accepted");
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
        let err = leo(inc, e).with_numerical_mean().expect_err("rejected");
        assert!(!err.to_string().is_empty(), "{inc} {e}");
    }
}
