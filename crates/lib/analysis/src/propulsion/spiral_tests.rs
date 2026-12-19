//! 天体間の低推力（渦巻きの見積もり）の解析を、手計算（円軌道の速さ・Edelbaum・ロケット方程式）と比べる。
//! 太陽を回る区間の数値伝播との比較は `sat_astro` の `orbit::powered` のテスト（`heliocentric_spiral_matches_edelbaum_about_the_sun`）、
//! 1 つの天体のまわりの渦巻きとの比較は `propagated_tests`（`propagated_raise_matches_low_thrust_within_one_percent`）。

use super::tests::{DRY, input, maneuver};
use super::*;
use crate::spec::Analysis;
use sat_astro::constants::{AU, GM_MARS, GM_SUN, MU_EARTH, R_EARTH, R_MARS};
use sat_astro::ephem::CentralBody;
use sat_astro::rocket::exhaust_velocity;
use sat_units::typed::Qty;

fn close(a: f64, b: f64, tol: f64) {
    assert!(
        (a - b).abs() <= tol,
        "difference between {a} and {b} exceeds {tol}"
    );
}

/// 高度 400 km の地球の円軌道から、火星の高度 300 km の円軌道への低推力（電気推進 10 mN・1500 s、乾燥 10 kg）。
fn earth_to_mars(method: TransferMethod) -> ManeuverInput {
    let mut m = maneuver("MARS", DvCategory::Insertion, method, 0.0);
    m.thruster = Some("EP".to_owned());
    m.target = OrbitTarget {
        body: Some(CentralBody::Mars),
        altitude: Some(Qty::from_raw(300e3)),
        ..OrbitTarget::default()
    };
    m
}

/// 脱出 `√(μ_地球/a)`・太陽のまわり（面の角 1.85° 込みの Edelbaum）・捕獲 `√(μ_火星/a)` の 3 区間。手計算は円軌道の速さ
/// （Standish の長半径 1.0000026・1.5237104 AU、地球 400 km・火星 300 km）から。推薬は `m_dry (e^(ΣΔv/v_e) − 1)`、
/// 時間は `m₀ v_e / F · (1 − e^(−ΔV/v_e))`（`m₀ = m_dry e^(ΔV/v_e)`）。
#[test]
fn earth_to_mars_spiral_matches_hand_calculation() {
    let out = Maneuvers::run(&input(vec![earth_to_mars(TransferMethod::LowThrust)])).unwrap();
    let m = &out.maneuvers[0];
    let (a0, a1) = (R_EARTH + 400e3, R_MARS + 300e3);
    let (r_e, r_m) = (1.000_002_6 * AU, 1.523_710_4 * AU);
    let (v_e, v_m) = ((GM_SUN / r_e).sqrt(), (GM_SUN / r_m).sqrt());
    let escape = (MU_EARTH / a0).sqrt();
    let capture = (GM_MARS / a1).sqrt();
    // 面の角はこの暦の J2000 の軌道面から約 1.85°（`CentralBody::orbit_plane_angle_rad` を別の式で確かめるのは astro のテスト）
    let di = 1.85_f64.to_radians();
    let cruise = ((v_e - v_m).powi(2)
        + 4.0 * v_e * v_m * (0.25 * core::f64::consts::PI * di).sin().powi(2))
    .sqrt();
    assert_eq!(m.burns.len(), 3);
    let tol = 0.5; // 面の角 1.85°（±0.01°）の読みの違いが、太陽のまわりの ΔV に 0.4 m/s ほど
    close(m.burns[0].delta_v.value(), escape, 1e-6);
    close(m.burns[1].delta_v.value(), cruise, tol);
    close(m.burns[2].delta_v.value(), capture, 1e-6);
    let total = escape + cruise + capture;
    close(m.delta_v.value(), total, tol);
    close(m.ideal_delta_v.value(), m.delta_v.value(), 1e-9);
    // 値の目安（手計算）: 脱出 7 668.6 m/s・太陽 5 816.6 m/s・捕獲 3 404.0 m/s
    close(escape, 7_668.6, 0.1);
    close(capture, 3_404.0, 0.1);
    close(cruise, 5_816.6, 0.1);
    // 噴射する天体の順と、噴射の位置（高度は噴射する天体の半径から）
    let central = |i: usize| m.burns[i].central;
    assert_eq!(central(0), None); // 地球は書かない
    assert_eq!(central(1), Some(CentralBody::Sun));
    assert_eq!(central(2), Some(CentralBody::Mars));
    assert!(m.burns.iter().all(|b| b.v_inf.is_none()));
    // 推薬・時間
    let ve = exhaust_velocity(1500.0);
    let mp = DRY * ((m.delta_v.value() / ve).exp() - 1.0);
    close(m.propellant.unwrap().value(), mp, 1e-9);
    let m0 = DRY * (m.delta_v.value() / ve).exp();
    let t = m0 * ve / 0.01 * (1.0 - (-m.delta_v.value() / ve).exp());
    close(m.transfer_time.unwrap().value(), t, 1e-3);
    close(m.burn_time.unwrap().value(), t, 1e-3);
    close(m.mass_before.value(), m0, 1e-9);
    close(m.mass_after.value(), DRY, 1e-9);
    // 区間ごとの噴射時間は、その区間の推薬 × v_e / F の和
    let times: f64 = m.burns.iter().map(|b| b.burn_time.unwrap().value()).sum();
    close(times, t, 1e-3);
    // 軌道: 前は地球、後は火星の高度 300 km の円軌道
    assert_eq!(m.before.central, None);
    assert_eq!(m.after.central, Some(CentralBody::Mars));
    close(m.after.perigee_altitude.value(), 300e3, 1e-6);
    close(m.after.apogee_altitude.value(), 300e3, 1e-6);
    assert_eq!(out.final_orbit.central, Some(CentralBody::Mars));
    assert!(m.notes.contains(&ManeuverNote::LowThrustSpiral));
    assert!(
        !m.notes
            .contains(&ManeuverNote::LowThrustCircularApproximation)
    );
}

/// 渦巻きの見積もりは軌道を伝播しないので、移動の間の軌道の推移は仮置きの区間になる（移動中の問い合わせが、
/// 出発した天体の軌道を伝播した状態として読まれない）。到着の区間は仮置きでない。
#[test]
fn the_spiral_interval_is_a_provisional_segment_in_the_orbit_history() {
    use crate::propulsion::orbit_history::OrbitHistoryAnalysis;
    let input = input(vec![earth_to_mars(TransferMethod::LowThrust)]);
    let out = OrbitHistoryAnalysis::run(&input).unwrap();
    let segs = &out.history.segments;
    let end = out.maneuvers_end.value();
    let estimated: Vec<_> = segs.iter().filter(|s| s.estimated).collect();
    assert_eq!(estimated.len(), 1, "{}", segs.len());
    assert_eq!(estimated[0].start.value(), 0.0);
    assert_eq!(estimated[0].orbit.central, CentralBody::Earth);
    assert!(end > 0.0);
    let (mid, _) = out.history.locate(end / 2.0).unwrap();
    assert!(mid.estimated);
    let (arrival, _) = out.history.locate(end).unwrap();
    assert!(!arrival.estimated);
    assert_eq!(arrival.orbit.central, CentralBody::Mars);
}

/// 同じ遷移でも、推力が一定なので推力を 2 倍にすれば時間は半分（ΔV・推薬は同じ）。
#[test]
fn spiral_time_scales_with_thrust() {
    let slow = Maneuvers::run(&input(vec![earth_to_mars(TransferMethod::LowThrust)])).unwrap();
    let mut fast_input = input(vec![earth_to_mars(TransferMethod::LowThrust)]);
    fast_input.thrusters[1].thrust = Qty::from_raw(0.02);
    let fast = Maneuvers::run(&fast_input).unwrap();
    let (s, f) = (&slow.maneuvers[0], &fast.maneuvers[0]);
    close(s.delta_v.value(), f.delta_v.value(), 1e-9);
    close(
        s.propellant.unwrap().value(),
        f.propellant.unwrap().value(),
        1e-9,
    );
    close(
        s.transfer_time.unwrap().value(),
        2.0 * f.transfer_time.unwrap().value(),
        1e-3,
    );
}

/// 楕円の出発の軌道は長半径の円で近似して注記する。スラスタが無ければ ΔV だけ。
#[test]
fn eccentric_departure_and_no_thruster() {
    let mut m = earth_to_mars(TransferMethod::LowThrust);
    m.thruster = None;
    m.via_altitude = Some(Qty::from_raw(1_000e3));
    m.target.altitude = None;
    m.target.perigee_altitude = Some(Qty::from_raw(300e3));
    m.target.apogee_altitude = Some(Qty::from_raw(20_000e3));
    let r = &Maneuvers::run(&input(vec![m])).unwrap().maneuvers[0];
    for n in [
        ManeuverNote::LowThrustSpiral,
        ManeuverNote::ViaAltitudeIgnored,
        ManeuverNote::LowThrustCircularApproximation,
        ManeuverNote::NoThruster,
    ] {
        assert!(r.notes.contains(&n), "{n:?}");
    }
    assert!(r.propellant.is_none() && r.transfer_time.is_none());
    // 捕獲は長半径 `(R + 300 km + R + 20 000 km) / 2` の円の速さ
    let a = R_MARS + 0.5 * (300e3 + 20_000e3);
    close(r.burns[2].delta_v.value(), (GM_MARS / a).sqrt(), 1e-6);
}

/// 数値伝播・日付つきの低推力・親子の組（地球 → 月）は誤り（検査と同じ組を解析も拒む）。
#[test]
fn unsupported_combinations_are_errors() {
    let run = |m| Maneuvers::run(&input(vec![m]));
    let err = |m| run(m).unwrap_err().to_string();
    assert!(err(earth_to_mars(TransferMethod::Propagated)).contains("propagated is not supported"));
    let mut moon = earth_to_mars(TransferMethod::LowThrust);
    moon.target.body = Some(CentralBody::Moon);
    assert!(err(moon).contains("orbiting the same parent"));
    let mut dated = earth_to_mars(TransferMethod::LowThrust);
    dated.transfer = super::dated_tests::mars_input(97.0, "1996-11-07T00:00:00Z").maneuvers[0]
        .transfer
        .clone();
    assert!(err(dated).contains("dated low-thrust transfer"));
    // 近地点の高度が天体の中心より下（遠地点との平均は正の長半径になる）
    let mut below = earth_to_mars(TransferMethod::LowThrust);
    below.target.altitude = None;
    below.target.perigee_altitude = Some(Qty::from_raw(-4_000e3));
    below.target.apogee_altitude = Some(Qty::from_raw(20_000e3));
    assert!(err(below).contains("must be positive"));
    // 目標の軌道が無い
    let mut none = earth_to_mars(TransferMethod::LowThrust);
    none.target.altitude = None;
    assert!(err(none).contains("Specify an orbit"));
    // 火星に着いたあとの火星 → 地球は兄弟で通る（出発の天体は前のマヌーバの結果）
    let mut back = earth_to_mars(TransferMethod::LowThrust);
    back.target.body = Some(CentralBody::Earth);
    back.target.altitude = Some(Qty::from_raw(400e3));
    let both = Maneuvers::run(&input(vec![earth_to_mars(TransferMethod::LowThrust), back]));
    let b = &both.unwrap().maneuvers[1];
    assert_eq!(b.burns[0].central, Some(CentralBody::Mars));
    assert_eq!(b.after.central, None);
}
