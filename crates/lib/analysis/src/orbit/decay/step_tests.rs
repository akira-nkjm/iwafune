//! 積分の刻みの上限を変えても、高度と寿命が（導いた範囲で）変わらないことの検査。

use super::rates;
use super::simulate::{self, Model};
use super::tests::epoch;
use super::*;
use sat_astro::atmosphere::AtmosphereModel;
use sat_astro::constants::{R_EARTH, SECONDS_PER_DAY};
use sat_astro::orbit::{OrbitSpec, sso_inclination_rad};

/// デモと同じ 550 km の太陽同期円軌道（RAAN は元期 2027-04-01 の 10:30 降交点）と `Cd·A/m`。
fn demo_orbit() -> OrbitSpec {
    let incl = sso_inclination_rad(R_EARTH + 550e3, 0.0);
    OrbitSpec::circular(
        epoch(),
        Qty::from_raw(550e3),
        Qty::from_raw(incl),
        Qty::from_raw(2.9199616612848334),
    )
}

const CD_A_OVER_M: f64 = 2.2 * 0.108_341_992_414_752_9 / 5.548;

/// 刻みの上限を `cap_days` 日にしたときの結果。
fn run(activity: (f64, f64, f64), cap_days: f64, span_s: f64) -> simulate::DecayTrack {
    let orbit = demo_orbit();
    let (f107, f107a, ap) = activity;
    let model = Model {
        base: &orbit,
        cd_a_over_m: CD_A_OVER_M,
        weather: Weather::Constant(AtmosphereModel::Nrlmsise00 { f107, f107a, ap }),
        max_step: cap_days * SECONDS_PER_DAY,
    };
    simulate::decay(&model, R_EARTH + 550e3, span_s, 120e3, 0.0).unwrap()
}

const YEAR_S: f64 = 365.25 * SECONDS_PER_DAY;
const LOW: (f64, f64, f64) = (65.0, 65.0, 0.0);
const MODERATE: (f64, f64, f64) = (140.0, 140.0, 15.0);

/// 1 日（96 点）の `a_dot` の、1 次の傾き（季節・太陽の動き）を両端で引いた残りの幅の半分（平均に対する比）。
/// `average` なら地球の自転の位相を平均した値、でなければ位相 1 点の周回平均。
fn day_phase_amplitude(average: bool) -> f64 {
    let orbit = demo_orbit();
    let atm = AtmosphereModel::Nrlmsise00 {
        f107: LOW.0,
        f107a: LOW.1,
        ap: LOW.2,
    };
    let (a, raan) = (R_EARTH + 550e3, 2.9199616612848334);
    let f = |i: usize| {
        let t = i as f64 / 96.0 * SECONDS_PER_DAY;
        let m = if average {
            rates::mean_drag(&orbit, t, a, raan, CD_A_OVER_M, &atm)
        } else {
            rates::mean_drag_at(&orbit, t, a, raan, CD_A_OVER_M, &atm)
        };
        m.unwrap().a_dot
    };
    let (first, last) = (f(0), f(96));
    let detrended: Vec<f64> = (0..=96)
        .map(|i| f(i) - first - (last - first) * i as f64 / 96.0)
        .collect();
    let range = detrended.iter().copied().fold(f64::MIN, f64::max)
        - detrended.iter().copied().fold(f64::MAX, f64::min);
    0.5 * range / first.abs()
}

/// 原因: 1 周の平均は地球の自転の位相で 1 日周期に揺れる（NRLMSISE-00 の経度の項）。位相 1 点の周回平均の
/// 揺れ（実測で 0.40 %）は、位相を平均すると 0.09 % に縮む。この残りの大きさが、この
/// 解析の刻みへの依存の上限を決める（[`step_cap_does_not_change_the_result`]）。
#[test]
fn averaging_earth_phases_removes_most_of_the_daily_swing() {
    let (single, averaged) = (day_phase_amplitude(false), day_phase_amplitude(true));
    assert!(single > 3e-3, "one phase {single}");
    assert!(averaged < single / 4.0, "{averaged} vs {single}");
}

/// 刻みの上限を半分にしても、最後の高度と寿命は、位相の揺れの残り `ε` が全期間ずっと同じ向きに効いた
/// と仮定した大きさ（高度は `ε × 高度の低下`、寿命は `ε ×` 寿命。`ε` は上の揺れの残りの実測）より変わらない。
/// 修正前の 10 日と 5 日の差は高度で 1.1 km（`ε × 低下 ≈ 60 m` の 18 倍）あった。
#[test]
fn step_cap_does_not_change_the_result() {
    let eps = day_phase_amplitude(true);
    let span = 25.0 * YEAR_S;
    let (coarse, fine) = (run(LOW, 10.0, span), run(LOW, 5.0, span));
    let fall = coarse.points[0].1 - coarse.final_altitude;
    let dh = (coarse.final_altitude - fine.final_altitude).abs();
    assert!(
        dh < eps * fall,
        "final altitude moved {dh} m (bound {})",
        eps * fall
    );
    let (coarse, fine) = (run(MODERATE, 10.0, span), run(MODERATE, 5.0, span));
    let (lc, lf) = (coarse.reentry.unwrap(), fine.reentry.unwrap());
    assert!((lc - lf).abs() < eps * lf, "lifetime {lc} vs {lf}");
}
