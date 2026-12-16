//! 地球以外の中心天体（月）の伝播・時系列・地上軌跡・パスのテスト。

use super::*;
use crate::attitude::{AttitudeLaw, SecondaryReference};
use crate::constants::{
    J2_EARTH, MU_EARTH, R_EARTH, R_MARS, R_MOON, SECONDS_PER_DAY, SUN_MEAN_MOTION,
};
use crate::ephem::orientation::pole_eci;
use crate::force::{ForceConfig, ForceTerm, GravityModel, acceleration_breakdown_about};
use crate::shadow::ShadowModel;
use crate::timeline::{TimelineSpec, build, mean_sunlit};
use core::f64::consts::TAU;

fn epoch() -> Epoch {
    Epoch::parse("2027-04-01T00:00:00Z").expect("epoch")
}

fn lunar(inclination_deg: f64, propagator: Propagator) -> OrbitSpec {
    let mut o = OrbitSpec::circular_about(
        CentralBody::Moon,
        epoch(),
        Qty::from_raw(100e3),
        Qty::from_raw(inclination_deg.to_radians()),
        Qty::from_raw(0.4),
    );
    o.propagator = propagator;
    o
}

/// 月 100 km の円軌道の周期は ≈ 117.8 分（LRO の運用軌道と同じ）。
#[test]
fn lunar_period() {
    let p = lunar(90.0, Propagator::Kepler).period_s() / 60.0;
    assert!((p - 117.8).abs() < 0.2, "{p}");
    let s = lunar(90.0, Propagator::Kepler)
        .state_at(1234.0)
        .expect("state");
    assert!((s.r_eci.norm() - (R_MOON + 100e3)).abs() < 1e-6);
}

/// 月の J2 は月の自転軸まわりに軌道面を回す: 軌道面法線と月の極のなす角は一定で、ECI の z とのなす角は変わる。
#[test]
fn lunar_j2_precesses_about_the_lunar_pole() {
    let o = lunar(50.0, Propagator::J2);
    let pole = pole_eci(CentralBody::Moon, o.epoch);
    let n0 = o.state_at(0.0).expect("state").orbit_normal();
    let n1 = o.state_at(60.0 * 86_400.0).expect("state").orbit_normal();
    let (a0, a1) = (n0.angle_to(pole), n1.angle_to(pole));
    assert!((a0 - a1).abs() < 1e-9, "{a0} vs {a1}");
    assert!((n0.angle_to(Vec3::Z) - n1.angle_to(Vec3::Z)).abs() > 1e-3);
    // Kepler なら面は動かない
    let k = lunar(50.0, Propagator::Kepler);
    let m0 = k.state_at(0.0).expect("state").orbit_normal();
    let m1 = k.state_at(60.0 * 86_400.0).expect("state").orbit_normal();
    assert!(m0.angle_to(m1) < 1e-12);
}

/// 月の周回軌道では地球が第三体として自動で入り、その潮汐加速度は ~2μ_E r / d³。
#[test]
fn earth_is_a_third_body_around_the_moon() {
    let o = lunar(90.0, Propagator::Kepler);
    let s = o.state_at(0.0).expect("state");
    let parts = acceleration_breakdown_about(
        CentralBody::Moon,
        &ForceConfig::gravity_only(GravityModel::J2),
        epoch(),
        &s,
    );
    let earth = parts
        .iter()
        .find(|(t, _)| *t == ForceTerm::EarthThirdBody)
        .map(|(_, a)| a.norm())
        .expect("Earth term");
    let d = CentralBody::Moon.position_eci_m(epoch()).norm();
    let scale = 2.0 * MU_EARTH * s.r_eci.norm() / d.powi(3);
    assert!(
        earth > 0.3 * scale && earth < 1.5 * scale,
        "{earth} vs {scale}"
    );
    let central = parts[0].1.norm();
    assert!((central - CentralBody::Moon.gm() / s.r_eci.norm_squared()).abs() < 1e-12);
    // EGM96・抗力は地球だけ
    let bad = ForceConfig::gravity_only(GravityModel::Harmonics {
        degree: 4,
        order: 4,
    });
    assert!(crate::force::validate_about(CentralBody::Moon, &bad).is_err());
}

/// 数値伝播（月の点質量＋J2＋地球）は 1 周で解析解から数 km 以内。
#[test]
fn lunar_numerical_stays_close_to_kepler() {
    let mut o = lunar(90.0, Propagator::Kepler);
    let t = o.period_s();
    let kepler = o.state_at(t).expect("Kepler");
    o.propagator = Propagator::Numerical {
        forces: ForceConfig::gravity_only(GravityModel::J2),
    };
    let num = o.state_at(t).expect("numerical propagation");
    let d = (num.r_eci - kepler.r_eci).norm();
    assert!(d > 1.0 && d < 20e3, "{d} m");
}

/// 月 100 km・β = 0 の日陰率は (1/π)·acos(√(h²+2Rh)/r) ≈ 0.394（円柱影）。
#[test]
fn lunar_eclipse_fraction_at_beta_zero() {
    let o = lunar(90.0, Propagator::Kepler);
    let span = o.period_s();
    let mut spec = TimelineSpec::new(
        o,
        AttitudeLaw::Inertial {
            q_body_to_eci: crate::math::Quat::IDENTITY,
        },
        Qty::from_raw(span),
        Qty::from_raw(5.0),
    );
    spec.shadow = ShadowModel::Cylindrical;
    spec.sampling.beta = Some(Qty::from_raw(0.0));
    let eclipse = 1.0 - mean_sunlit(&build(&spec).expect("timeline"));
    let (h, r) = (100e3, R_MOON + 100e3);
    let expected = ((h * h + 2.0 * R_MOON * h).sqrt() / r).acos() / core::f64::consts::PI;
    assert!(
        (eclipse - expected).abs() < 0.003,
        "{eclipse} vs {expected}"
    );
}

#[test]
fn lunar_ground_track_and_earth_passes() {
    use crate::ground::{GroundStation, find_passes, ground_track, look_angles};
    let o = lunar(90.0, Propagator::Kepler);
    let track = ground_track(&Trajectory::from(o.clone()), epoch(), o.period_s(), 60.0)
        .expect("lunar ground track");
    let max_lat = track
        .iter()
        .fold(0.0_f64, |m, p| m.max(p.lat_rad.abs()))
        .to_degrees();
    assert!(max_lat > 60.0, "{max_lat}");
    assert!(track.iter().all(|p| (p.alt_m - 100e3).abs() < 1.0));
    let mars = OrbitSpec::circular_about(
        CentralBody::Mars,
        epoch(),
        Qty::from_raw(300e3),
        Qty::from_raw(1.0),
        Qty::from_raw(0.0),
    );
    assert!(ground_track(&Trajectory::from(mars), epoch(), 600.0, 60.0).is_err());
    // 地上局からは、月を回る衛星は月とほぼ同じ方向に見える（月が出ていて、月の陰に入っていない間がパス。
    // 周回ごとに月の陰に入るので、1 つのパスは周期より短い）
    let gs = GroundStation {
        id: String::from("GS"),
        latitude: Qty::from_raw(35f64.to_radians()),
        longitude: Qty::from_raw(139f64.to_radians()),
        altitude: Qty::from_raw(0.0),
        min_elevation: Qty::from_raw(5f64.to_radians()),
    };
    let passes = find_passes(
        &gs,
        &Trajectory::from(o.clone()),
        epoch(),
        2.0 * 86_400.0,
        300.0,
    )
    .expect("passes");
    assert!(!passes.is_empty());
    let end = epoch().plus_seconds(2.0 * 86_400.0);
    for p in &passes {
        let inside = p.aos.j2000_s > epoch().j2000_s && p.los.j2000_s < end.j2000_s;
        assert!(
            !inside || p.duration.value() < o.period_s(),
            "{}",
            p.duration.value()
        );
        let moon_el =
            look_angles(&gs, p.tca, CentralBody::Moon.position_eci_m(p.tca)).elevation_rad;
        assert!((moon_el - p.max_elevation.value()).abs().to_degrees() < 1.0);
    }
}

#[test]
fn central_defaults_to_earth_in_json() {
    let o = OrbitSpec::circular(
        epoch(),
        Qty::from_raw(550e3),
        Qty::from_raw(1.0),
        Qty::from_raw(0.0),
    );
    let mut v = serde_json::to_value(&o).expect("JSON");
    assert_eq!(v["central"], "earth");
    v.as_object_mut().expect("object").remove("central");
    let back: OrbitSpec = serde_json::from_value(v).expect("without central");
    assert_eq!(back.central, CentralBody::Earth);
}

#[test]
fn altitude_accessors_use_the_central_radius() {
    let o = lunar(90.0, Propagator::Kepler);
    assert!((o.altitude_m() - 100e3).abs() < 1e-6);
    assert_eq!(
        semi_major_axis_from_altitude(CentralBody::Earth, 550e3),
        crate::constants::R_EARTH + 550e3
    );
    assert!((altitude_from_semi_major_axis(CentralBody::Moon, R_MOON + 5.0) - 5.0).abs() < 1e-9);
    assert!(
        (mean_motion_rad_s(MU_EARTH, 7e6) * o.period_s() / o.period_s()
            - (MU_EARTH / 7e6_f64.powi(3)).sqrt())
        .abs()
            < 1e-15
    );
}

#[test]
fn environment_models_are_zero_away_from_earth() {
    use crate::atmosphere::{AtmosphereModel, density_about_kg_m3};
    use crate::geomag::field_about_eci_t;
    let r = Vec3::new(R_MOON + 100e3, 0.0, 0.0);
    assert_eq!(field_about_eci_t(CentralBody::Moon, r, epoch()), Vec3::ZERO);
    assert_eq!(
        density_about_kg_m3(CentralBody::Moon, &AtmosphereModel::Exponential, r, epoch()),
        0.0
    );
    let leo = Vec3::new(crate::constants::R_EARTH + 400e3, 0.0, 0.0);
    assert!(field_about_eci_t(CentralBody::Earth, leo, epoch()).norm() > 1e-5);
    assert!(
        density_about_kg_m3(
            CentralBody::Earth,
            &AtmosphereModel::Exponential,
            leo,
            epoch()
        ) > 1e-13
    );
}

/// 地球の太陽同期傾斜角は従来の地球専用の式と同じ値（教科書: 500〜800 km で 97.4〜98.6°）。
#[test]
fn earth_sso_matches_the_earth_formula() {
    for alt in [500e3, 550e3, 800e3] {
        let a = R_EARTH + alt;
        let n = mean_motion_rad_s(MU_EARTH, a);
        let cos_i = -SUN_MEAN_MOTION / (1.5 * n * J2_EARTH * (R_EARTH / a).powi(2));
        let i = sso_inclination_about_rad(CentralBody::Earth, a, 0.0).expect("Earth");
        assert_eq!(i, cos_i.acos());
        assert_eq!(i, sso_inclination_rad(a, 0.0));
        assert!(
            (97.4..98.7).contains(&i.to_degrees()),
            "{alt}: {}",
            i.to_degrees()
        );
    }
}

/// 火星の太陽同期軌道（高度 400 km の円軌道）を手計算と比べる。
///
/// a = R + h = 3 396.19 + 400 = 3 796.19 km、μ = 4.282837e13 m³/s²、J2 = 1.96045e-3。
/// n = √(μ/a³) = 8.848e-4 rad/s、(R/a)² = 0.80034。
/// 火星の公転周期 686.98 日 → 太陽を回る平均運動 2π/(686.98·86400) = 1.0586e-7 rad/s。
/// cos i = −n☉ / (1.5 n J2 (R/a)²) = −1.0586e-7 / 2.0824e-6 = −0.05084 → i = 92.91°。
/// （公表されている火星の太陽同期軌道は 400 km 付近で約 93°。）
#[test]
fn mars_sso_inclination_by_hand_calculation() {
    let a = R_MARS + 400e3;
    let i = sso_inclination_about_rad(CentralBody::Mars, a, 0.0).expect("Mars");
    assert!((i.to_degrees() - 92.91).abs() < 0.05, "{}°", i.to_degrees());
    // 日心の平均運動は周期 686.98 日と 0.1 % 以内で合う
    let n_sun = CentralBody::Mars
        .sun_mean_motion_rad_s()
        .expect("Mars year");
    let by_period = TAU / (686.98 * SECONDS_PER_DAY);
    assert!((n_sun / by_period - 1.0).abs() < 1e-3);
}

/// 太陽と月は太陽同期軌道を定義できない。長半径が大きすぎるときも誤差でなく Err。
#[test]
fn sso_rejects_unsupported_bodies_and_unreachable_orbits() {
    for body in [CentralBody::Sun, CentralBody::Moon] {
        assert!(sso_inclination_about_rad(body, body.radius_m() + 100e3, 0.0).is_err());
    }
    assert!(sso_inclination_about_rad(CentralBody::Mars, R_MARS * 30.0, 0.0).is_err());
}

/// 地方時 → RAAN は地球だけ。地球は従来の関数と同じ値、ほかは Err。
#[test]
fn local_time_raan_is_earth_only() {
    let e = epoch();
    assert_eq!(
        raan_from_ltdn_about(CentralBody::Earth, e, 10.5).expect("Earth"),
        raan_from_ltdn(e, 10.5).expect("Earth")
    );
    assert_eq!(
        raan_from_ltan_about(CentralBody::Earth, e, 22.5).expect("Earth"),
        raan_from_ltan(e, 22.5).expect("Earth")
    );
    for body in [CentralBody::Moon, CentralBody::Mars, CentralBody::Sun] {
        assert!(raan_from_ltan_about(body, e, 10.5).is_err());
        assert!(raan_from_ltdn_about(body, e, 10.5).is_err());
    }
}

/// 状態から始める数値伝播（`propagate_states`）は、要素から始める既存の入口（`OrbitSpec::states_at`）と同じ結果を返す
/// （前者を一般化した入口で、後者はその呼び出し）。中心天体は太陽。
#[test]
fn propagate_states_matches_the_orbit_spec_entry_about_the_sun() {
    let mut spec = OrbitSpec::circular_about(
        CentralBody::Sun,
        epoch(),
        Qty::from_raw(1.0e11),
        Qty::from_raw(0.1),
        Qty::from_raw(0.3),
    );
    spec.propagator = Propagator::Numerical {
        forces: ForceConfig::gravity_only(GravityModel::PointMass),
    };
    let times = [0.0, 1.0e6, 5.0e6];
    let via_spec = spec.states_at(&times).expect("spec");
    let x0 = elements_to_state(
        &spec.kepler_elements().expect("elements"),
        CentralBody::Sun.gm(),
    );
    let forces = ForceConfig::gravity_only(GravityModel::PointMass);
    let direct = propagate_states(
        CentralBody::Sun,
        &forces,
        epoch(),
        x0,
        &times,
        &NUMERICAL_INTEGRATOR,
    )
    .expect("direct");
    assert_eq!(via_spec, direct);
}

/// 太陽中心の円軌道（半径 1.5e11 m）は、手計算の周期 `2π √(r³/GM☉)` の後に出発点へ戻る
/// （地球を第三体に自動で加えるのを `omit_earth` で外した点質量の二体）。許容は位置 1e-9 × 半径（積分の許容 1e-11 × ステップ数）。
#[test]
fn heliocentric_circular_orbit_returns_after_one_period() {
    let r = 1.5e11;
    let mu = CentralBody::Sun.gm();
    let period = TAU * (r * r * r / mu).sqrt();
    let x0 = OrbitState {
        r_eci: Vec3::new(r, 0.0, 0.0),
        v_eci: Vec3::new(0.0, (mu / r).sqrt(), 0.0),
    };
    let forces = ForceConfig {
        omit_earth: true,
        ..ForceConfig::gravity_only(GravityModel::PointMass)
    };
    let end = propagate_states(
        CentralBody::Sun,
        &forces,
        epoch(),
        x0,
        &[period],
        &NUMERICAL_INTEGRATOR,
    )
    .expect("propagation");
    assert!((end[0].r_eci - x0.r_eci).norm() < 1e-9 * r);
}

/// `omit_earth` は、地球以外が中心のときの地球の自動の第三体の項だけを外す。
#[test]
fn omit_earth_drops_only_the_automatic_earth_term() {
    let s = OrbitState {
        r_eci: Vec3::new(2.0e6, 0.0, 0.0),
        v_eci: Vec3::ZERO,
    };
    let has_earth = |f: &ForceConfig| {
        acceleration_breakdown_about(CentralBody::Moon, f, epoch(), &s)
            .iter()
            .any(|(t, _)| *t == ForceTerm::EarthThirdBody)
    };
    let mut f = ForceConfig::gravity_only(GravityModel::PointMass);
    assert!(has_earth(&f));
    f.omit_earth = true;
    assert!(!has_earth(&f));
}

/// 月 100 km の極軌道から、機体の +Z を地球へ、+X を太陽へ（副軸の基準）向ける。どのサンプルでも +Z·(地球の向き) = 1、
/// 機体座標の太陽は (sin φ, 0, cos φ)（φ = 太陽と地球のなす角。副軸の +X が太陽と地球の張る面内で太陽側）。
/// 同じ軌道のナディア指向では太陽の +Z 成分が −r̂·太陽 になるので、別の値になる。
#[test]
fn lunar_orbiter_pointing_at_the_earth() {
    let span = lunar(90.0, Propagator::Kepler).period_s();
    let build_with = |attitude: AttitudeLaw| {
        let mut spec = TimelineSpec::new(
            lunar(90.0, Propagator::Kepler),
            attitude,
            Qty::from_raw(span),
            Qty::from_raw(300.0),
        );
        spec.shadow = ShadowModel::Cylindrical;
        build(&spec).expect("timeline")
    };
    let earth_pointing = build_with(AttitudeLaw::BodyPointing {
        target: CentralBody::Earth,
        axis: crate::math::Vec3::Z,
        secondary: crate::math::Vec3::X,
        reference: Some(SecondaryReference::Body(CentralBody::Sun)),
    });
    let nadir = build_with(AttitudeLaw::NadirPointing {
        axis: crate::math::Vec3::Z,
        along_track: crate::math::Vec3::X,
        reference: None,
    });
    for (s, n) in earth_pointing.iter().zip(&nadir) {
        // 地球の向き（手計算: 地心から月 m、機体の月心の位置 r → (−m − r)/|−m − r|）
        let m = crate::ephem::position_eci_m(crate::body::Body::Moon, s.epoch);
        let d = (crate::math::Vec3::new(-m.x - s.r_eci.x, -m.y - s.r_eci.y, -m.z - s.r_eci.z))
            .normalized()
            .expect("nonzero");
        let z = s.to_eci(crate::math::Vec3::Z);
        assert!(
            (z.dot(d) - 1.0).abs() < 1e-12,
            "t = {}: {}",
            s.t_s,
            z.dot(d)
        );
        let sun = s.sun_dir_body();
        let cos_phi = s.sun_dir_eci.dot(d);
        assert!(sun.y.abs() < 1e-12, "{sun:?}");
        assert!((sun.z - cos_phi).abs() < 1e-12, "{sun:?} vs {cos_phi}");
        assert!((sun.x - (1.0 - cos_phi * cos_phi).sqrt()).abs() < 1e-9);
        // ナディア指向の太陽の +Z 成分は −r̂·太陽
        let nadir_z = n.sun_dir_body().z;
        let r_hat = n.r_eci.normalized().expect("nonzero");
        assert!((nadir_z + r_hat.dot(n.sun_dir_eci)).abs() < 1e-12);
    }
    // 少なくとも 1 点では、2 つの姿勢での太陽の +Z 成分が違う（地球の向きとナディアは別の向き）
    assert!(
        earth_pointing
            .iter()
            .zip(&nadir)
            .any(|(s, n)| (s.sun_dir_body().z - n.sun_dir_body().z).abs() > 1e-3)
    );
}

#[test]
fn radial_motion_has_no_elliptical_elements() {
    // r×v=0 では軌道面が無く、負の軌道エネルギーでも e=1 の退化軌道。
    for v in [Vec3::ZERO, Vec3::X * 1e3] {
        let state = OrbitState {
            r_eci: Vec3::X * 7e6,
            v_eci: v,
        };
        assert!(osculating_elements(&state, CentralBody::Earth.gm()).is_err());
    }
}
