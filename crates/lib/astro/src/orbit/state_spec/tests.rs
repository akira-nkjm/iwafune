use super::*;
use crate::constants::AU;
use crate::force::GravityModel;
use crate::math::Vec3;
use crate::orbit::{NUMERICAL_INTEGRATOR, OrbitSpec, Propagator};
use sat_units::typed::Qty;

fn epoch() -> Epoch {
    Epoch::parse("2030-01-01T00:00:00Z").expect("epoch")
}

/// 原点の天体の点質量だけの力（地球を第三体に自動で加えるのも外す）。
fn point_mass_only() -> ForceConfig {
    ForceConfig {
        omit_earth: true,
        ..ForceConfig::gravity_only(GravityModel::PointMass)
    }
}

/// 半径 `r` の円軌道の状態（x 軸上、y 向きに円速度）。
fn circular(central: CentralBody, r: f64) -> OrbitState {
    OrbitState {
        r_eci: Vec3::new(r, 0.0, 0.0),
        v_eci: Vec3::new(0.0, (central.gm() / r).sqrt(), 0.0),
    }
}

fn period_s(central: CentralBody, r: f64) -> f64 {
    TAU * (r.powi(3) / central.gm()).sqrt()
}

/// 状態が、原点の点質量だけの円軌道のケプラー要素の状態と同じなら、位置は 1 周期にわたって Kepler の解（手計算の
/// 二体問題）と一致する。許容は半径の 1e-8: 積分の相対許容 1e-11 × ステップ数（刻みの上限 600 s で 1 周期に ~12–20 ステップ）
/// が ~1e-10、密出力の補間の誤差と along-track への増幅（周期の誤差 × 1 周）を含めて 2 桁の余裕。
#[test]
fn circular_state_reproduces_the_kepler_positions_over_one_period() {
    let central = CentralBody::Mars;
    let a = central.radius_m() + 400e3;
    let mut kepler = OrbitSpec::circular_about(
        central,
        epoch(),
        Qty::from_raw(400e3),
        Qty::from_raw(0.0),
        Qty::from_raw(0.0),
    );
    kepler.propagator = Propagator::Kepler;
    let x0 = kepler.state_at(0.0).expect("state");
    assert!((x0.r_eci.norm() - a).abs() < 1e-6);
    let spec = StateSpec::with_defaults(
        epoch(),
        central,
        x0,
        period_s(central, a),
        Some(point_mass_only()),
    );
    let t_end = period_s(central, a);
    let times: Vec<f64> = (0..=16).map(|i| t_end * f64::from(i) / 16.0).collect();
    let numeric = spec.states_at(&times).expect("propagation");
    let exact = kepler.states_at(&times).expect("kepler");
    for ((t, n), k) in times.iter().zip(&numeric).zip(&exact) {
        let dr = (n.r_eci - k.r_eci).norm();
        assert!(dr < 1e-8 * a, "t = {t}: {dr} m");
    }
}

/// 1 au・円速度の日心の状態（太陽の点質量だけ）: 距離は 1 年のあいだ 1 au のまま、周期は `2π√(r³/GM☉)`（手計算）で、
/// それは 1 ユリウス年（365.25 日）の 2e-5 以内（太陽だけの 1 au の周期は 365.256 日）。許容は半径の 1e-8:
/// 刻みの上限 1 日で ~400 ステップ × 相対許容 1e-11 ≈ 4e-9 の積分の誤差に余裕を見たもの。
#[test]
fn heliocentric_circular_state_stays_at_one_au_and_closes_in_a_year() {
    let central = CentralBody::Sun;
    let t = period_s(central, AU);
    assert!((t / (365.25 * 86_400.0) - 1.0).abs() < 2e-5, "{t}");
    let spec = StateSpec::with_defaults(
        epoch(),
        central,
        circular(central, AU),
        t,
        Some(point_mass_only()),
    );
    let times: Vec<f64> = (0..=24).map(|i| t * f64::from(i) / 24.0).collect();
    let states = spec.states_at(&times).expect("propagation");
    for (time, s) in times.iter().zip(&states) {
        let d = (s.r_eci.norm() - AU).abs();
        assert!(d < 1e-8 * AU, "t = {time}: distance differs by {d} m");
    }
    let end = states.last().expect("end");
    assert!((end.r_eci - states[0].r_eci).norm() < 1e-8 * AU);
}

/// 表の格子の刻みは、円軌道では周期の 1/100（`TABLE_STEPS_PER_ORBIT`）。表（エルミート補間）の位置は、直接の積分と
/// 半径の 4.2e-8 以内で一致する: 円軌道の補間の誤差の上限は `(ωh)⁴/384 · r`（`h` = 周期/100 で `(2π/100)⁴/384 = 4.06e-8`）に、
/// 積分の誤差（~1e-9）を足したもの。
#[test]
fn the_table_step_is_a_hundredth_of_the_circular_period_and_interpolates_within_its_bound() {
    let central = CentralBody::Sun;
    let t = period_s(central, AU);
    let spec = StateSpec::with_defaults(
        epoch(),
        central,
        circular(central, AU),
        t,
        Some(point_mass_only()),
    );
    assert!((spec.table_step_s() / (t / 100.0) - 1.0).abs() < 1e-12);
    let traj = crate::orbit::Trajectory::State(spec.clone());
    let track = traj.track(t, f64::INFINITY).expect("track");
    let times = [0.37 * t, 0.5 * t + 12_345.0, 0.91 * t];
    let direct = spec.states_at(&times).expect("direct");
    for (time, d) in times.iter().zip(&direct) {
        let dr = (track.state_at(*time).r_eci - d.r_eci).norm();
        assert!(dr < 4.2e-8 * AU, "t = {time}: {dr} m");
    }
}

/// 近点を持つ楕円では、格子は近点での 1 周の時間（`2π q²/h`）から決まる: 離心率 0.5 の楕円は円軌道（同じ近点距離）より細かい。
#[test]
fn an_eccentric_state_has_a_finer_table_than_the_circle_at_its_periapsis() {
    let central = CentralBody::Sun;
    let q = AU;
    let mu = central.gm();
    // 近点（x 軸）に位置し、速度は近点速度 √(μ(1+e)/q)
    let e = 0.5;
    let state = OrbitState {
        r_eci: Vec3::new(q, 0.0, 0.0),
        v_eci: Vec3::new(0.0, (mu * (1.0 + e) / q).sqrt(), 0.0),
    };
    let ecc = StateSpec::with_defaults(epoch(), central, state, 1e7, None);
    let circ = StateSpec::with_defaults(epoch(), central, circular(central, q), 1e7, None);
    // 2π q²/h、h = √(μ q (1+e))
    let expected = TAU * q * q / (mu * q * (1.0 + e)).sqrt() / TABLE_STEPS_PER_ORBIT;
    assert!((ecc.table_step_s() / expected - 1.0).abs() < 1e-9);
    assert!(ecc.table_step_s() < circ.table_step_s());
}

/// 力の設定を書かなければ、原点の天体で決まる既定（`ForceConfig::deep_space_defaults`）。書けばそれを使う。
#[test]
fn forces_default_by_the_origin_and_an_explicit_setting_wins() {
    let state = circular(CentralBody::Sun, AU);
    let sun = StateSpec::with_defaults(epoch(), CentralBody::Sun, state, 1.0, None);
    assert_eq!(sun.forces, ForceConfig::heliocentric_point_masses(&[]));
    let explicit = StateSpec::with_defaults(
        epoch(),
        CentralBody::Sun,
        state,
        1.0,
        Some(point_mass_only()),
    );
    assert_eq!(explicit.forces, point_mass_only());
    assert_eq!(sun.integrator().max_step, 86_400.0);
    let earth = StateSpec::with_defaults(epoch(), CentralBody::Earth, state, 1.0, None);
    assert_eq!(earth.integrator().max_step, 600.0);
}

/// 値の検査: 期間・位置・速度・力の設定。
#[test]
fn invalid_values_are_rejected() {
    let ok = StateSpec::with_defaults(
        epoch(),
        CentralBody::Sun,
        circular(CentralBody::Sun, AU),
        1.0e6,
        None,
    );
    assert!(ok.validate().is_ok());
    for span in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let mut s = ok.clone();
        s.span_s = span;
        assert!(s.validate().is_err(), "span {span}");
    }
    let mut zero = ok.clone();
    zero.state.r_eci = Vec3::ZERO;
    assert!(zero.validate().is_err());
    let mut nan = ok.clone();
    nan.state.v_eci = Vec3::new(f64::NAN, 0.0, 0.0);
    assert!(nan.validate().is_err());
    // EGM96 は地球が原点のときだけ
    let mut egm = ok;
    egm.forces.gravity = GravityModel::Harmonics {
        degree: 4,
        order: 4,
    };
    assert!(egm.validate().is_err());
}

fn leo_mean_orbit(e: f64) -> OrbitSpec {
    use crate::orbit::OrbitElements;
    OrbitSpec::new(
        Epoch::parse("2027-04-01T00:00:00Z").expect("epoch"),
        OrbitElements::with_defaults(
            Qty::from_raw(crate::constants::R_EARTH + 550e3),
            Qty::from_raw(97.6_f64.to_radians()),
            Some(e),
            Some(Qty::from_raw(0.3)),
            Some(Qty::from_raw(1.0)),
            Some(Qty::from_raw(0.5)),
        ),
        Propagator::J2,
    )
}

/// 要素の軌道を数値の軌道にする: 点質量だけの力なら、数周期にわたって Kepler の解と一致する。
/// 許容は積分器の許容から導く: 1 ステップの局所誤差は位置で `σr = atol + rtol·r`、速度で `σv = atol + rtol·v`。
/// 速度の誤差 σv は along-track に `3 σv Δt`（接線方向の速度誤差による周期のずれ）で増えるので、
/// ステップ数 K（刻みは 100 s 以上と見込む。上限 600 s なので実際はもっと少ない）にわたる和は `K σr + 3 σv K T/2`。
/// 表の格子の間は 3 次のエルミート補間（`(2π/100)⁴/384 · a`、[`StateSpec::table_step_s`] の導出）を足す。
#[test]
fn element_orbit_with_two_body_forces_reproduces_kepler() {
    let orbit = leo_mean_orbit(0.05);
    let (a, v) = (
        orbit.elements.semi_major_axis.value(),
        (CentralBody::Earth.gm() / orbit.elements.semi_major_axis.value()).sqrt(),
    );
    let span = 5.0 * orbit.period_s();
    let forces = ForceConfig::gravity_only(GravityModel::PointMass);
    let traj = crate::orbit::Trajectory::State(
        StateSpec::from_mean_elements(&orbit, Some(forces), span).unwrap(),
    );
    let integ = NUMERICAL_INTEGRATOR;
    let steps = (span / 100.0).ceil();
    let sigma_r = integ.atol + integ.rtol * a * (1.0 + 0.05);
    let sigma_v = integ.atol + integ.rtol * v * 1.1;
    let hermite = (TAU / 100.0).powi(4) / 384.0 * a * 1.1;
    let bound = steps * sigma_r + 3.0 * sigma_v * steps * span / 2.0 + hermite;
    let track = traj.track(span, 60.0).unwrap();
    // 参照は二体の解析解（J2 の永年項を入れない）
    let kepler = OrbitSpec {
        propagator: Propagator::Kepler,
        ..orbit.clone()
    };
    let mut worst: f64 = 0.0;
    for k in 0..=400 {
        let t = span * k as f64 / 400.0 + 0.37;
        let t = t.min(span);
        let d = (track.state_at(t).r_eci - kepler.state_at(t).unwrap().r_eci).norm();
        worst = worst.max(d);
    }
    println!("kepler reproduction: worst {worst:e} m, bound {bound:e} m");
    assert!(worst < bound, "{worst} >= {bound}");
}

/// 既定の力（J2 + 太陽・月）の要素の軌道の元期の状態は、平均 → 接触の換算の状態で、
/// 周期的でない（1 回限りの期間を持つ）軌道になる。
#[test]
fn element_orbit_starts_from_the_converted_state_and_is_one_off() {
    let orbit = leo_mean_orbit(0.001);
    let spec = StateSpec::from_mean_elements(&orbit, None, 6000.0).unwrap();
    let mean = orbit.kepler_elements().unwrap();
    let osc =
        crate::orbit::mean_to_osculating_state(CentralBody::Earth, orbit.epoch, &mean).unwrap();
    assert_eq!(spec.state, osc);
    assert_ne!(
        spec.state,
        crate::orbit::elements_to_state(&mean, CentralBody::Earth.gm())
    );
    assert_eq!(
        spec.forces,
        ForceConfig::element_orbit_defaults(
            CentralBody::Earth,
            crate::force::ELEMENT_ORBIT_ZONAL_DEGREE
        )
        .unwrap()
    );
    let traj = crate::orbit::Trajectory::State(spec);
    assert_eq!(traj.cycle().period_s(), None);
    assert!(traj.elements().is_none());
    // 一度作った表を使い回す: 表の点は直接の積分と一致し、格子の間は補間で 1 m 以内
    let track = traj.track(6000.0, 60.0).unwrap();
    let direct = traj.states_at(&[0.0, 1234.5, 3000.0]).unwrap();
    for (t, d) in [0.0, 1234.5, 3000.0].iter().zip(&direct) {
        let s = track.state_at(*t);
        assert!((s.r_eci - d.r_eci).norm() < 1.0, "t={t}");
    }
    // 値の検査は作るときに働く
    assert!(StateSpec::from_mean_elements(&orbit, None, -1.0).is_err());
}

#[test]
fn almost_radial_state_refuses_an_oversized_track() {
    let spec = StateSpec::with_defaults(
        epoch(),
        CentralBody::Earth,
        OrbitState {
            r_eci: Vec3::X * 1e8,
            v_eci: Vec3::Y,
        },
        3600.0,
        Some(point_mass_only()),
    );
    assert!(spec.validate().is_ok());
    let orbit = crate::orbit::Trajectory::State(spec);
    let err = orbit.track(3600.0, 60.0).err().expect("oversized track");
    assert!(
        err.to_string().contains("track requires too many samples"),
        "{err}"
    );
}
