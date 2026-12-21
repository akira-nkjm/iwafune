//! 数値伝播（`propagated`）のマヌーバを、低推力の解析式（Edelbaum）の結果と比べる（推力の小さい極限）。

use super::tests::{input, maneuver, thruster};
use super::*;
use crate::orbit::{EclipseSeason, EclipseSeasonInput};
use crate::spec::Analysis;
use sat_astro::constants::{G0, MU_EARTH, R_EARTH};
use sat_astro::force::thrust::ThrustSteering;
use sat_astro::orbit::{OrbitSpec, Propagator};
use sat_units::typed::{Fraction, Qty};

/// 電気推進 10 mN・1500 s で 400 → 450 km（乾燥 10 kg、1e-3 m/s²）。
fn raise(method: TransferMethod, sunlit_only: bool) -> ManeuverInput {
    let mut m = maneuver("RAISE", DvCategory::Insertion, method, 450.0);
    m.thruster = Some("EP".to_owned());
    m.thrust.sunlit_only = Some(sunlit_only);
    m
}

/// ΔV は Edelbaum と 1 % 以内、推薬はその ΔV のロケット方程式、時間は噴射時間（噴き続けるので）。
#[test]
fn propagated_raise_matches_low_thrust_within_one_percent() {
    let low = Maneuvers::run(&input(vec![raise(TransferMethod::LowThrust, false)])).unwrap();
    let prop = Maneuvers::run(&input(vec![raise(TransferMethod::Propagated, false)])).unwrap();
    let (l, p) = (&low.maneuvers[0], &prop.maneuvers[0]);
    let rel = (p.delta_v.value() - l.delta_v.value()).abs() / l.delta_v.value();
    assert!(
        rel < 0.01,
        "{} vs {} ({rel})",
        p.delta_v.value(),
        l.delta_v.value()
    );
    let detail = p.propagation.as_ref().unwrap();
    assert!(detail.reached);
    assert!((detail.final_altitude.value() - 450e3).abs() < 100.0);
    // 推薬: 伝播の質量と列の質量は同じ（乾燥質量 + 推薬）なので、伝播の推薬と列の推薬は一致する
    let mp = p.propellant.unwrap().value();
    assert!(
        (detail.propellant.value() - mp).abs() < 1e-4 * mp,
        "{} vs {mp}",
        detail.propellant.value()
    );
    assert!((p.transfer_time.unwrap().value() - detail.duration.value()).abs() < 1e-9);
    assert!((detail.firing_fraction.value() - 1.0).abs() < 1e-9);
    assert!(p.ignored_constraints.is_empty());
    // 終わりの軌道は周回平均の要素: 平均の高度は目標、離心率は J2 の強制の分（~5e-4）だけ
    let f = &prop.final_orbit;
    let mid = 0.5 * (f.apogee_altitude.value() + f.perigee_altitude.value());
    assert!((mid - 450e3).abs() < 100.0, "{mid}");
    assert!(
        f.apogee_altitude.value() - f.perigee_altitude.value() < 2.0 * 1e-3 * (R_EARTH + 450e3)
    );
    assert!(low.maneuvers[0].propagation.is_none());
}

/// 日照中だけ噴くと時間が延び（噴く割合 ~0.6）、ΔV はほぼ同じ。
#[test]
fn sunlit_only_propagation_takes_longer() {
    let all = Maneuvers::run(&input(vec![raise(TransferMethod::Propagated, false)])).unwrap();
    let lit = Maneuvers::run(&input(vec![raise(TransferMethod::Propagated, true)])).unwrap();
    let (a, s) = (
        all.maneuvers[0].propagation.as_ref().unwrap(),
        lit.maneuvers[0].propagation.as_ref().unwrap(),
    );
    assert!(
        s.duration.value() > 1.3 * a.duration.value(),
        "{} vs {}",
        s.duration.value(),
        a.duration.value()
    );
    assert!(
        (0.5..0.8).contains(&s.firing_fraction.value()),
        "{}",
        s.firing_fraction.value()
    );
    let dv = |o: &ManeuversOutput| o.maneuvers[0].delta_v.value();
    assert!((dv(&lit) - dv(&all)).abs() < 0.02 * dv(&all));
}

/// 設計の余裕込みのロケット方程式とは異なる、日照中の積分値で定格を判定する。
#[test]
fn thruster_usage_uses_integrated_firing_time_and_propellant() {
    let inp = input(vec![raise(TransferMethod::Propagated, true)]);
    let nominal = Maneuvers::run(&inp).unwrap();
    let detail = nominal.maneuvers[0].propagation.as_ref().unwrap();
    let design =
        super::sequence::run(&inp, super::sequence::Options::design(&inp).unwrap()).unwrap();
    let estimated_time = design.legs[0].burn_time_s.unwrap();
    assert!(estimated_time > 1.05 * detail.firing_time.value());

    let out = ThrusterUsage::run(&inp).unwrap();
    let usage = out.thrusters.iter().find(|t| t.id == "EP").unwrap();
    assert_eq!(usage.firing_time, detail.firing_time);
    let impulse = detail.propellant.value() * 1500.0 * sat_astro::constants::G0;
    assert!((usage.total_impulse.value() - impulse).abs() < 1e-9);
    assert!((impulse - 0.01 * usage.firing_time.value()).abs() < 1e-6);
}

/// 軌道の推移: 伝播の間は ~1 周ごとの区間、終わりは 450 km。季節解析はマヌーバのあとのサンプル日をその軌道で求める。
#[test]
fn orbit_history_follows_the_propagated_raise() {
    let inp = input(vec![raise(TransferMethod::Propagated, false)]);
    let out = OrbitHistoryAnalysis::run(&inp).unwrap();
    let segs = &out.history.segments;
    assert!(segs.len() > 4, "{}", segs.len());
    assert!(segs[1..segs.len() - 1].iter().all(|s| s.thrusting));
    let last = segs.last().unwrap();
    assert!(!last.thrusting);
    assert!(
        (last.orbit.altitude_m() - 450e3).abs() < 100.0,
        "{}",
        last.orbit.altitude_m()
    );
    assert!((out.maneuvers_end.value() - last.start.value()).abs() < 1e-6);
    assert_eq!(out.propagated, ["RAISE"]);
    let alt = &out.series.channels[0].values;
    assert!(
        alt.windows(2).all(|w| w[1] >= w[0] - 50.0),
        "altitude keeps rising"
    );
    // 3 日の季節: 2 日目以降のサンプル日は 450 km の軌道（周期が長い）
    let season = |maneuvers| {
        EclipseSeason::run(&EclipseSeasonInput {
            orbit: inp.initial_orbit.clone(),
            duration: Qty::from_raw(3.0 * 86_400.0),
            step: None,
            maneuvers,
        })
        .unwrap()
    };
    let with = season(Some(inp.clone()));
    let without = season(None);
    assert_eq!(with.maneuvers, ["RAISE"]);
    assert!(without.maneuvers.is_empty());
    assert_eq!(with.points.len(), without.points.len());
    // 1 日目（元期）は同じ、高い軌道では本影が短い（地球の見かけの大きさが小さい）
    assert!((with.points[0].umbra.value() - without.points[0].umbra.value()).abs() < 1e-9);
    assert!(with.points[2].umbra.value() < without.points[2].umbra.value());
}

#[test]
fn plane_change_inherits_the_altitude_reached_by_the_previous_leg() {
    let mut first = raise(TransferMethod::Propagated, false);
    first.target.altitude = Some(Qty::from_raw(700e3));
    // 慣性固定では、何周も噴射しても接線方向の上昇目標には届かない。
    first.thrust.steering = ThrustSteering::Inertial;
    let mut second = raise(TransferMethod::Propagated, false);
    second.id = "PLANE".into();
    let inclination = 97.1_f64.to_radians();
    second.target = OrbitTarget {
        inclination: Some(Qty::from_raw(inclination)),
        ..OrbitTarget::default()
    };
    let result = Maneuvers::run(&input(vec![first, second])).unwrap();
    let a = result.maneuvers[0].propagation.as_ref().unwrap();
    let b = result.maneuvers[1].propagation.as_ref().unwrap();
    assert!(!a.reached);
    let altitude = a.final_altitude.value();
    assert!((altitude - 700e3).abs() > 100e3, "{altitude}");
    assert!(
        (b.final_altitude.value() - altitude).abs() < 1e3,
        "plane change ended at {} m after starting at {altitude} m",
        b.final_altitude.value()
    );
    assert!(b.reached);
    assert!((b.final_inclination.value() - inclination).abs() < 1e-5);
    // 円軌道の微小な面変更の Edelbaum 見積もりは v × π/2 × Δi。
    let speed = (MU_EARTH / (R_EARTH + altitude)).sqrt();
    let hand_dv =
        speed * std::f64::consts::FRAC_PI_2 * (inclination - a.final_inclination.value()).abs();
    let dv = result.maneuvers[1].delta_v.value();
    assert!((dv - hand_dv).abs() < 0.05 * hand_dv, "{dv} vs {hand_dv}");
}

#[test]
fn powered_history_starts_at_the_end_of_the_preceding_burn() {
    let mut first = raise(TransferMethod::LowThrust, false);
    first.target = OrbitTarget::default();
    first.delta_v = Some(Qty::from_raw(20.0));
    let mut second = raise(TransferMethod::Propagated, false);
    second.id = "POWERED".into();
    let mut inp = input(vec![first, second]);
    inp.tanks[0].loaded = Some(Qty::from_raw(1.0));
    inp.dv_margin = Some(Fraction::new(0.25));
    let opts = sequence::Options::design(&inp).unwrap();
    let seq = sequence::run(&inp, opts).unwrap();
    // 11 kg、25 m/s、Isp 1500 s、推力 10 mN: 質量差を質量流量で割る。
    let ve = 1500.0 * G0;
    let expected_start = 11.0 * (1.0 - (-25.0 / ve).exp()) * ve / 0.01;
    let first_powered = seq.history.segments.iter().find(|s| s.thrusting).unwrap();
    let flight = seq.flights[1].as_ref().unwrap();
    assert!(
        (first_powered.start.value() - expected_start).abs() < 1e-8,
        "powered start {} s, preceding burn ends at {expected_start} s",
        first_powered.start.value()
    );
    assert!((flight.start_s - expected_start).abs() < 1e-8);
    let expected_end = expected_start + flight.arc.duration_s;
    assert!((seq.history.segments.last().unwrap().start.value() - expected_end).abs() < 1e-8);
}

/// 搭載量を書かず、届かない目標で 1 日噴き続けると推薬 10.02 kg を使う（0.0116 N ÷ 100 m/s × 86400 s）。
/// 乾燥質量 10 kg だけの仮の質量から伝播すると推薬が尽きるので、解析の見積もりの質量から始める。
#[test]
fn unreached_target_does_not_run_out_at_the_trial_mass() {
    let mut i = input(vec![raise(TransferMethod::Propagated, false)]);
    i.initial_orbit = OrbitSpec::circular(
        i.initial_orbit.epoch,
        Qty::from_raw(400e3),
        Qty::ZERO,
        Qty::ZERO,
    );
    i.initial_orbit.propagator = Propagator::Kepler;
    i.thrusters.push(thruster("WEAK", 0.0116, 100.0 / G0));
    let m = &mut i.maneuvers[0];
    m.thruster = Some("WEAK".to_owned());
    m.thrust.steering = ThrustSteering::Inertial;
    m.target = OrbitTarget {
        inclination: Some(Qty::from_raw(1e-4)),
        ..OrbitTarget::default()
    };
    let result = Maneuvers::run(&i).unwrap();
    let detail = result.maneuvers[0].propagation.as_ref().unwrap();
    assert!(!detail.reached);
    let hand = 0.0116 / 100.0 * 86_400.0;
    assert!(
        (detail.propellant.value() - hand).abs() < 1e-3 * hand,
        "{} vs {hand}",
        detail.propellant.value()
    );
}

/// 同じ配置（届かない目標で 1 日噴き続けると推薬 10.02 kg）で、反復を乾燥質量 10 kg の仮の質量から始めると推薬が尽きる。
/// 尽きるのは質量が低いからなので、解析全体の失敗にせず質量を増やして試し直し、初期質量が 乾燥 + 10.02 kg
/// （残る推薬 0）に収束する。入力の誤りは別（試し直さない）。
#[test]
fn exhaustion_at_a_trial_mass_retries_with_more_mass() {
    let mut i = input(vec![raise(TransferMethod::Propagated, false)]);
    i.initial_orbit = OrbitSpec::circular(
        i.initial_orbit.epoch,
        Qty::from_raw(400e3),
        Qty::ZERO,
        Qty::ZERO,
    );
    i.initial_orbit.propagator = Propagator::Kepler;
    i.thrusters.push(thruster("WEAK", 0.0116, 100.0 / G0));
    let m = &mut i.maneuvers[0];
    m.thruster = Some("WEAK".to_owned());
    m.thrust.steering = ThrustSteering::Inertial;
    m.target = OrbitTarget {
        inclination: Some(Qty::from_raw(1e-4)),
        ..OrbitTarget::default()
    };
    let dry = i.dry_mass.value();
    let seq = super::sequence::converge(&i, super::sequence::Options::NOMINAL, dry, true)
        .expect("a low trial mass is retried, not a failure");
    let hand = dry + 0.0116 / 100.0 * 86_400.0;
    assert!(
        (seq.initial_mass_kg - hand).abs() < 1e-3 * hand,
        "{} vs {hand}",
        seq.initial_mass_kg
    );
}

#[test]
fn extremely_low_duty_is_rejected_as_an_excessive_control_step_count() {
    let mut m = raise(TransferMethod::Propagated, false);
    m.thrust.duty = Some(Fraction::new(f64::MIN_POSITIVE));
    assert!(matches!(Maneuvers::run(&input(vec![m])),
        Err(crate::spec::AnalysisError::InvalidInput(message)) if message.contains("control steps")));
}
