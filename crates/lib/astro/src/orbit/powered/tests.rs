//! 推力を入れた伝播を、推力の小さい極限の解析式（Edelbaum・ロケット方程式）と比べる。

use super::*;
use crate::constants::{MU_EARTH, R_EARTH};
use crate::orbit::{KeplerElements, elements_to_state};
use crate::rocket::{exhaust_velocity, propellant_for};
use crate::transfer::edelbaum;

const A0: f64 = R_EARTH + 550e3;
const A1: f64 = R_EARTH + 600e3;

fn start(i_deg: f64) -> OrbitState {
    elements_to_state(
        &KeplerElements {
            a_m: A0,
            e: 0.0,
            i_rad: i_deg.to_radians(),
            raan_rad: 0.0,
            argp_rad: 0.0,
            mean_anomaly_rad: 0.0,
        },
        MU_EARTH,
    )
}

/// 推力 10 mN・質量 10 kg（1e-3 m/s²。局所の重力の 1e-4 倍）・比推力 1200 s。
fn arc(sunlit: bool) -> ThrustArc {
    ThrustArc {
        thrust_n: 0.01,
        exhaust_velocity_m_s: exhaust_velocity(1200.0),
        steering: ThrustSteering::Tangential,
        min_sunlit_factor: sunlit.then_some(0.5),
        duty: 1.0,
        control_step_s: 60.0,
        max_duration_s: 10.0 * 86_400.0,
    }
}

fn fly(
    gravity: GravityModel,
    x0: OrbitState,
    arc: &ThrustArc,
    target: PoweredTarget,
) -> PoweredArc {
    let forces = ForceConfig::gravity_only(gravity);
    propagate_powered(
        CentralBody::Earth,
        &forces,
        Epoch { j2000_s: 0.0 },
        x0,
        10.0,
        arc,
        &target,
    )
    .unwrap()
}

/// 共面の上昇: ΔV は Edelbaum（= |v₀ − v₁|）と 0.5 % 以内、推薬はその ΔV のロケット方程式と 1e-6 以内。
#[test]
fn coplanar_spiral_matches_edelbaum_in_the_small_thrust_limit() {
    let target = PoweredTarget {
        semi_major_axis_m: A1,
        inclination_rad: 0.0,
    };
    let out = fly(GravityModel::PointMass, start(0.0), &arc(false), target);
    let analytic = edelbaum(MU_EARTH, A0, A1, 0.0).unwrap();
    assert!(out.reached);
    let rel = (out.delta_v_m_s - analytic).abs() / analytic;
    assert!(rel < 5e-3, "{} vs {analytic} ({rel})", out.delta_v_m_s);
    let mp = propellant_for(exhaust_velocity(1200.0), 10.0, out.delta_v_m_s).unwrap();
    assert!(
        (out.propellant_kg - mp).abs() < 1e-6 * mp,
        "{} vs {mp}",
        out.propellant_kg
    );
    // 噴き続けるので噴射時間 = 時間、質量の減りは流量 × 時間
    assert!((out.firing_time_s - out.duration_s).abs() < 1e-6);
    assert!((out.propellant_kg - 0.01 / exhaust_velocity(1200.0) * out.duration_s).abs() < 1e-9);
    let end = out.samples.last().unwrap();
    assert!((end.mean_semi_major_axis_m - A1).abs() < 1.0);
    assert!(end.eccentricity < 1e-3, "{}", end.eccentricity);
}

/// 高度と傾斜角（1°）を同時に変える: Edelbaum の偏揺れ角で、ΔV は Edelbaum と 2 % 以内、傾斜角は 0.05° 以内。
#[test]
fn combined_raise_and_plane_change_matches_edelbaum() {
    let di = 1.0_f64.to_radians();
    let i0 = 30.0_f64.to_radians();
    let target = PoweredTarget {
        semi_major_axis_m: A1,
        inclination_rad: i0 + di,
    };
    let out = fly(GravityModel::PointMass, start(30.0), &arc(false), target);
    let analytic = edelbaum(MU_EARTH, A0, A1, di).unwrap();
    let rel = (out.delta_v_m_s - analytic).abs() / analytic;
    assert!(rel < 2e-2, "{} vs {analytic} ({rel})", out.delta_v_m_s);
    let end = out.samples.last().unwrap();
    assert!(
        (end.inclination_rad - (i0 + di)).abs() < 0.05_f64.to_radians(),
        "{}",
        end.inclination_rad.to_degrees()
    );
}

/// 日照中だけ噴くと、時間は長く（噴いた時間の割合が日照の割合 ~0.6）、ΔV はほぼ同じ（2 % 以内）。
#[test]
fn sunlit_only_takes_longer_for_the_same_delta_v() {
    let target = PoweredTarget {
        semi_major_axis_m: A1,
        inclination_rad: 0.0,
    };
    let all = fly(GravityModel::PointMass, start(0.0), &arc(false), target);
    let lit = fly(GravityModel::PointMass, start(0.0), &arc(true), target);
    assert!(lit.reached);
    assert!(
        lit.duration_s > 1.4 * all.duration_s,
        "{} vs {}",
        lit.duration_s,
        all.duration_s
    );
    let fraction = lit.firing_time_s / lit.duration_s;
    assert!((0.55..0.75).contains(&fraction), "{fraction}");
    assert!((lit.delta_v_m_s - all.delta_v_m_s).abs() < 0.02 * all.delta_v_m_s);
}

/// J2 があっても、平均の長半径で判定するので目標に着く（接触の長半径の振れ ±9 km に引きずられない）。
#[test]
fn j2_raise_stops_on_the_mean_semi_major_axis() {
    let target = PoweredTarget {
        semi_major_axis_m: A1,
        inclination_rad: 97.6_f64.to_radians(),
    };
    let x0 = start(97.6);
    let out = fly(GravityModel::J2, x0, &arc(false), target);
    // 元期の接触の長半径 A0（昇交点）の平均は ~9 km 低いので、平均どうしで比べる
    let a0 = mean_semi_major_axis_m(CentralBody::Earth, Epoch { j2000_s: 0.0 }, &x0, true).unwrap();
    assert!((A0 - a0 - 9.4e3).abs() < 0.5e3, "{}", A0 - a0);
    let analytic = edelbaum(MU_EARTH, a0, A1, 0.0).unwrap();
    assert!(
        (out.delta_v_m_s - analytic).abs() < 1e-2 * analytic,
        "{} vs {analytic}",
        out.delta_v_m_s
    );
}

/// デューティ 0.5 なら噴く時間は半分、時間は ~2 倍。上限の時間までに届かなければ reached = false。
#[test]
fn duty_halves_the_firing_and_the_cap_stops_early() {
    let target = PoweredTarget {
        semi_major_axis_m: A1,
        inclination_rad: 0.0,
    };
    let half = ThrustArc {
        duty: 0.5,
        ..arc(false)
    };
    let out = fly(GravityModel::PointMass, start(0.0), &half, target);
    assert!((out.firing_time_s / out.duration_s - 0.5).abs() < 0.01);
    let short = ThrustArc {
        max_duration_s: 3600.0,
        ..arc(false)
    };
    let out = fly(GravityModel::PointMass, start(0.0), &short, target);
    assert!(!out.reached);
    assert!((out.duration_s - 3600.0).abs() < 1e-9);
}

/// 月を回る軌道（高度 100 → 150 km、点質量）でも、ΔV は月の μ の Edelbaum と 0.5 % 以内。
#[test]
fn lunar_spiral_matches_edelbaum_about_the_moon() {
    let moon = CentralBody::Moon;
    let (a0, a1) = (moon.radius_m() + 100e3, moon.radius_m() + 150e3);
    let el = KeplerElements {
        a_m: a0,
        e: 0.0,
        i_rad: 0.3,
        raan_rad: 0.0,
        argp_rad: 0.0,
        mean_anomaly_rad: 0.0,
    };
    let x0 = elements_to_state(&el, moon.gm());
    let forces = ForceConfig::gravity_only(GravityModel::PointMass);
    let target = PoweredTarget {
        semi_major_axis_m: a1,
        inclination_rad: 0.3,
    };
    let out = propagate_powered(
        moon,
        &forces,
        Epoch { j2000_s: 0.0 },
        x0,
        10.0,
        &arc(false),
        &target,
    )
    .unwrap();
    let analytic = edelbaum(moon.gm(), a0, a1, 0.0).unwrap();
    assert!(out.reached);
    assert!(
        (out.delta_v_m_s - analytic).abs() < 5e-3 * analytic,
        "{} vs {analytic}",
        out.delta_v_m_s
    );
}

/// 太陽のまわりの渦巻き（地球と火星の軌道の長半径 1.000 → 1.524 AU、点質量）でも、ΔV は太陽の μ の Edelbaum と 0.1 % 以内（実測 0.01 %）
/// （惑星間の低推力の渦巻きの見積もり `transfer::interplanetary_spiral` の中の区間と同じ式。推力は太陽の重力の 2e-3 倍と小さい）。
#[test]
fn heliocentric_spiral_matches_edelbaum_about_the_sun() {
    let sun = CentralBody::Sun;
    let a0 = CentralBody::Earth.orbit_radius_m().unwrap();
    let a1 = CentralBody::Mars.orbit_radius_m().unwrap();
    let el = KeplerElements {
        a_m: a0,
        e: 0.0,
        i_rad: 0.0,
        raan_rad: 0.0,
        argp_rad: 0.0,
        mean_anomaly_rad: 0.0,
    };
    let x0 = elements_to_state(&el, sun.gm());
    let forces = ForceConfig::gravity_only(GravityModel::PointMass);
    // 1000 kg・10 mN（1e-5 m/s²）: 約 14 年かかるので、上限と制御の刻みを惑星間に合わせる
    let thrust = ThrustArc {
        max_duration_s: 40.0 * 365.25 * 86_400.0,
        control_step_s: 86_400.0,
        ..arc(false)
    };
    let target = PoweredTarget {
        semi_major_axis_m: a1,
        inclination_rad: 0.0,
    };
    let out = propagate_powered(
        sun,
        &forces,
        Epoch { j2000_s: 0.0 },
        x0,
        1000.0,
        &thrust,
        &target,
    )
    .unwrap();
    let analytic = edelbaum(sun.gm(), a0, a1, 0.0).unwrap();
    assert!(out.reached);
    assert!(
        (out.delta_v_m_s - analytic).abs() < 1e-3 * analytic,
        "{} vs {analytic}",
        out.delta_v_m_s
    );
}

#[test]
fn plane_change_over_edelbaum_domain_is_rejected() {
    let target = PoweredTarget {
        semi_major_axis_m: A0,
        inclination_rad: 160.0_f64.to_radians(),
    };
    let result = propagate_powered(
        CentralBody::Earth,
        &ForceConfig::gravity_only(GravityModel::PointMass),
        Epoch { j2000_s: 0.0 },
        start(10.0),
        10.0,
        &ThrustArc {
            max_duration_s: 60.0,
            ..arc(false)
        },
        &target,
    );
    assert!(result.is_err(), "{result:?}");
}

#[test]
fn plane_change_reaches_the_equator() {
    let arc = ThrustArc {
        thrust_n: 0.05,
        max_duration_s: 5.0 * 86_400.0,
        ..arc(false)
    };
    let target = PoweredTarget {
        semi_major_axis_m: A0,
        inclination_rad: 0.0,
    };
    let out = fly(GravityModel::PointMass, start(2.0), &arc, target);
    // 同じ速さで回す Edelbaum の速度三角形: ΔV = 2v sin(π Δi / 4) ≈ 416 m/s。
    let expected =
        2.0 * (MU_EARTH / A0).sqrt() * (std::f64::consts::PI / 4.0 * 2.0_f64.to_radians()).sin();
    assert!(
        out.reached,
        "duration={} s, delta-v={} m/s",
        out.duration_s, out.delta_v_m_s
    );
    assert!(
        (out.delta_v_m_s / expected - 1.0).abs() < 0.02,
        "dv={}, expected={expected}, i={}",
        out.delta_v_m_s,
        out.samples.last().unwrap().inclination_rad
    );
    // 刻みの最大面変化は a_N Δt / v。質量は終端の値で上から見積もる。
    let angular_step = arc.thrust_n / out.end_mass_kg * arc.control_step_s / (MU_EARTH / A0).sqrt();
    let residual = out.samples.last().unwrap().inclination_rad;
    assert!(
        residual < angular_step,
        "residual={residual}, angular step={angular_step}"
    );
}

/// 上限の時間が制御の刻みの整数倍でないときも、積分は上限の時間で止まる（最後の刻みを短くする）。
#[test]
fn the_last_step_is_cut_at_the_time_limit() {
    let target = PoweredTarget {
        semi_major_axis_m: A1,
        inclination_rad: 0.0,
    };
    let odd = ThrustArc {
        max_duration_s: 3_630.0,
        ..arc(false)
    };
    let out = fly(GravityModel::PointMass, start(0.0), &odd, target);
    assert!(!out.reached);
    assert!(
        (out.duration_s - 3_630.0).abs() < 1e-9,
        "{}",
        out.duration_s
    );
}

/// デューティは累積の噴射時間の上限（半刻みの超過を許さない）: 噴いた時間 ≤ デューティ × 噴いてよい時間。
#[test]
fn fired_time_never_exceeds_the_duty_share() {
    let target = PoweredTarget {
        semi_major_axis_m: A1,
        inclination_rad: 0.0,
    };
    let third = ThrustArc {
        duty: 0.3,
        max_duration_s: 120.0,
        ..arc(false)
    };
    let out = fly(GravityModel::PointMass, start(0.0), &third, target);
    assert!(
        out.firing_time_s <= 0.3 * out.duration_s + 1e-9,
        "{} vs {}",
        out.firing_time_s,
        0.3 * out.duration_s
    );
}

/// 1 刻み（60 s）で脱出速度を超えるほどの推力（質量 10 kg に 1000 N、加速度 100 m/s²）でも、目標を越えた刻みの途中で止まり、
/// 非楕円の終端で「Not an elliptical orbit」のエラーにならない。
#[test]
fn a_step_that_escapes_still_stops_at_the_target() {
    let target = PoweredTarget {
        semi_major_axis_m: A1,
        inclination_rad: 0.0,
    };
    let strong = ThrustArc {
        thrust_n: 1000.0,
        exhaust_velocity_m_s: 1.0e5,
        ..arc(false)
    };
    let out = fly(GravityModel::PointMass, start(0.0), &strong, target);
    assert!(out.reached);
    let end = out.samples.last().unwrap();
    assert!(
        (end.mean_semi_major_axis_m - A1).abs() < 1.0e3,
        "{} m",
        end.mean_semi_major_axis_m - A1
    );
    assert!(out.duration_s < 60.0, "{}", out.duration_s);
}

/// 制御の刻み（1e12 s）が上限の時間（600 s）より遙かに長くても、上限の分は積分する。
/// 刻みとの比（600 / 1e12 < 1e-9）で捨てて、0 s で返してはならない。目標には届かないので `reached` は偽。
#[test]
fn a_max_duration_far_shorter_than_the_control_step_is_still_integrated() {
    let target = PoweredTarget {
        semi_major_axis_m: A1,
        inclination_rad: 0.0,
    };
    let long_step = ThrustArc {
        control_step_s: 1.0e12,
        max_duration_s: 600.0,
        ..arc(false)
    };
    let out = fly(GravityModel::PointMass, start(0.0), &long_step, target);
    assert!(!out.reached);
    assert!((out.duration_s - 600.0).abs() < 1e-9, "{}", out.duration_s);
    assert!(out.delta_v_m_s > 0.0);
}

/// 二分法が非楕円の境界へ収束しただけの状態（値が目標から遠い・値が定まらない）は、目標に着いたとみなさない。
#[test]
fn a_state_far_from_the_goal_after_the_escape_bisection_is_not_reached() {
    assert!(at_goal(Ok(7.0e6), 7.0e6));
    assert!(at_goal(Ok(7.0e6 * (1.0 + 1e-9)), 7.0e6));
    assert!(!at_goal(Ok(9.0e6), 7.0e6));
    assert!(!at_goal(
        Err(AstroError::InvalidInput("non-elliptic".into())),
        7.0e6
    ));
}

/// 制御の刻み 0.3 s・上限 2.7 s: 9 刻み後の経過時刻は 2.6999999999999997 で、上限との差は丸め残差（約 4.4e-16 s）。
/// この残差を積分器へ渡すと「刻みが小さすぎる」で正常な伝播が誤りになる。残差は捨てて、上限まで伝播した結果を返す。
#[test]
fn a_rounding_residual_of_the_elapsed_time_is_not_integrated() {
    let target = PoweredTarget {
        semi_major_axis_m: A1,
        inclination_rad: 0.0,
    };
    let odd = ThrustArc {
        control_step_s: 0.3,
        max_duration_s: 2.7,
        ..arc(false)
    };
    let out = fly(GravityModel::PointMass, start(0.0), &odd, target);
    assert!(!out.reached);
    assert!((out.duration_s - 2.7).abs() < 1e-9, "{}", out.duration_s);
}

/// 上限までの残りが長いのに通常の刻みを残差として捨て、短い経過時刻を正常な結果として返してはならない。
#[test]
fn a_full_control_step_is_never_a_rounding_residual() {
    let t = 16_777_216.0;
    assert!(!is_rounding_residual(1.0, 1.0, t, 0.0, 2.0 * t));
    // 上限の直前の端数（0.3 s 刻み・上限 2.7 s の 9 刻み後）は残差のまま。
    let t = (0..9).fold(0.0, |t, _| t + 0.3);
    assert!(is_rounding_residual(2.7 - t, 0.3, t, 0.0, 2.7));
}

/// 脱出のすぐ手前の目標（長半径 1e13 m。脱出までの残りが 1e-4 s 未満）: 二分法を時間割合の幅 1e-9 で止めると、
/// 返る終端の長半径が相対 1e-6 を外れ、到達できる目標を「非楕円になった」誤りにしていた。
#[test]
fn a_target_just_below_escape_is_reached_in_a_strong_step() {
    let target = PoweredTarget {
        semi_major_axis_m: 1.0e13,
        inclination_rad: 0.0,
    };
    let strong = ThrustArc {
        thrust_n: 1000.0,
        exhaust_velocity_m_s: 1.0e5,
        ..arc(false)
    };
    let out = fly(GravityModel::PointMass, start(0.0), &strong, target);
    assert!(out.reached);
    let end = out.samples.last().unwrap();
    assert!(
        (end.mean_semi_major_axis_m / 1.0e13 - 1.0).abs() < 1e-6,
        "{} m",
        end.mean_semi_major_axis_m
    );
}

/// 1 s 刻みで 16777216 刻みした後の経過時刻は正確（整数の和に丸めは無い）。上限 16777216.5 s までの残り 0.5 s は
/// 有効な最後の区間で、丸め残差として捨ててはならない。
#[test]
fn an_exact_last_fraction_is_not_a_rounding_residual() {
    let t = 16_777_216.0;
    assert!(!is_rounding_residual(0.5, 1.0, t, 0.0, t + 0.5));
}

/// 足し算の誤差 `t_err` が負（足した刻みの正確な和は `t` より小さい）なら、見かけの残り `h` より実際の残りは長い。
/// 100000 刻み（0.1 s）の後に上限 10000.00000003 s までの残り（約 3e-8 s）は有効な最後の区間で、`|t_err|` で捨ててはならない。
#[test]
fn a_negative_addition_error_does_not_hide_the_last_interval() {
    let (dt, limit) = (0.1, 10000.00000003);
    let (mut t, mut t_err) = (0.0_f64, 0.0_f64);
    for _ in 0..100_000 {
        let next = t + dt;
        let back = next - dt;
        t_err += (t - back) + (dt - (next - back));
        t = next;
    }
    assert!(t_err < 0.0);
    assert!(!is_rounding_residual(limit - t, dt, t, t_err, limit));
}

/// 制御の刻み 0.1 s・上限 30.00000000000016 s（目標に届かない）: 300 刻み後の残りは約 3.6e-15 s で、`h - t_err` の判定は
/// 通すが、積分器は経過時刻に対して小さすぎる刻み（`0.1 h <= |t| ε`）を拒む。表し方の誤差以下の残りは残差として捨てる。
#[test]
fn a_remainder_below_the_integrators_minimum_step_is_a_residual() {
    let target = PoweredTarget {
        semi_major_axis_m: A1,
        inclination_rad: 0.0,
    };
    let odd = ThrustArc {
        control_step_s: 0.1,
        max_duration_s: 30.00000000000016,
        ..arc(false)
    };
    let forces = ForceConfig::gravity_only(GravityModel::PointMass);
    let out = propagate_powered(
        CentralBody::Earth,
        &forces,
        Epoch { j2000_s: 0.0 },
        start(0.0),
        10.0,
        &odd,
        &target,
    )
    .expect("a remainder the integrator cannot resolve must not fail the propagation");
    assert!(!out.reached);
    assert!((out.duration_s - 30.0).abs() < 1e-9, "{}", out.duration_s);
}
