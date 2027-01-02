use super::*;
use crate::power::testkit::{leo_timeline, nadir_pointing_z, sun_pointing_z};
use crate::spec::is_sunlit;
use sat_astro::constants::R_EARTH;
use sat_astro::timeline::time_mean;
use sat_units::typed::Fraction;

use geometry::Bright;

const EARTH_ORBIT_TARGETS: [SensorFovTarget; 3] = [
    SensorFovTarget::Sun,
    SensorFovTarget::EarthLimb,
    SensorFovTarget::Moon,
];

/// 点として扱う月（地球周回）の見え方。
fn moon(dir_body: Vec3, visible: bool) -> Bright {
    Bright {
        target: SensorFovTarget::Moon,
        dir_body,
        radius_rad: 0.0,
        visible,
    }
}

#[test]
fn earth_limb_angle_by_hand() {
    // 高度 500 km: 地球の見込み半角 = asin(6378.137 / 6878.137) = 68.0°
    // 視線を天頂（地心と逆）に向けると、縁までは 180° − 68.0° = 112.0°
    let r = R_EARTH + 500e3;
    let g = Geometry {
        sun_body: Vec3::X,
        targets: Vec3::X.into(),
        sun_visible: true,
        nadir_body: -Vec3::Z,
        central_radius_rad: (R_EARTH / r).asin(),
        bright: vec![moon(Vec3::Y, false)],
    };
    let (a, _) = g.angle(SensorFovTarget::EarthLimb, Vec3::Z);
    let expect = std::f64::consts::PI - (R_EARTH / r).asin();
    assert!((a - expect).abs() < 1e-12);
    assert!((a.to_degrees() - 111.97).abs() < 0.05);
    let (_, visible) = g.angle(SensorFovTarget::Moon, Vec3::Y);
    assert!(!visible);
}

#[test]
fn verdict_rules() {
    let sensor = SensorFovSensor {
        id: "STT".to_owned(),
        boresight: Vec3::Z,
        fov_half_angle: None,
        exclusion_sun: Some(Qty::from_raw(0.5)),
        exclusion_earth: None,
        exclusion_moon: None,
        max_intrusion_fraction: Some(Fraction::new(0.1)),
        max_intrusion_by_target: Vec::new(),
    };
    let mut r = SensorFovResult {
        id: "STT".to_owned(),
        fov_half_angle: None,
        targets: Vec::new(),
        intrusion_fraction: Fraction::new(0.05),
        intrusions: Vec::new(),
    };
    assert_eq!(verdict(&sensor, &r).verdict, Verdict::Ok);
    r.intrusion_fraction = Fraction::new(0.2);
    assert_eq!(verdict(&sensor, &r).verdict, Verdict::Violation);
}

#[test]
fn isolated_intrusions_match_trapezoidal_sample_weights() {
    let t = [0.0, 10.0, 20.0, 30.0, 36.0];
    let geometry = [true, false, true, false, true].map(|sun_visible| Geometry {
        sun_body: Vec3::Z,
        targets: Vec3::Z.into(),
        sun_visible,
        nadir_body: Vec3::X,
        central_radius_rad: 0.5,
        bright: vec![moon(Vec3::Y, false)],
    });
    let s = sensor("STT", Vec3::Z);
    let mut series = Series {
        t: t.to_vec(),
        channels: Vec::new(),
        shadows: Vec::new(),
    };
    let result = evaluate_sensor(
        &s,
        &EARTH_ORBIT_TARGETS,
        &t,
        (&geometry, &[Vec3::Z; 5]),
        &mut series,
    );
    let sun = &result.targets[0];
    let edges: Vec<_> = sun
        .windows
        .iter()
        .map(|w| (w.start.value(), w.end.value(), w.duration.value()))
        .collect();
    // 内側の 1 サンプルは 10 s、観測期間の端のサンプルは隣の間隔の半分。
    assert_eq!(
        edges,
        [(0.0, 5.0, 5.0), (15.0, 25.0, 10.0), (33.0, 36.0, 3.0)]
    );
    assert_eq!(sun.longest_intrusion.value(), 10.0);
    assert_eq!(sun.intrusion_fraction.value() * 36.0, 18.0);
    assert_eq!(result.intrusion_fraction, sun.intrusion_fraction);
    assert_eq!(result.intrusions, sun.windows);
}

fn sensor(id: &str, boresight: Vec3) -> SensorFovSensor {
    SensorFovSensor {
        id: id.to_owned(),
        boresight,
        fov_half_angle: Some(Qty::from_raw(10f64.to_radians())),
        exclusion_sun: Some(Qty::from_raw(30f64.to_radians())),
        exclusion_earth: Some(Qty::from_raw(20f64.to_radians())),
        exclusion_moon: None,
        max_intrusion_fraction: None,
        max_intrusion_by_target: Vec::new(),
    }
}

#[test]
fn sun_pointing_sensor_sees_sun_only_when_lit() {
    // +Z を太陽指向: +Z のセンサは日照中ずっと太陽が視線上（角 0）→ 侵入の割合 = 日照の割合
    let timeline = leo_timeline(sun_pointing_z(), 1.0, 10.0);
    let samples = timeline::build(&timeline).unwrap();
    // 日照の割合（台形則の時間平均）
    let t: Vec<f64> = samples.iter().map(|s| s.t_s).collect();
    let flags: Vec<f64> = samples
        .iter()
        .map(|s| f64::from(u8::from(is_sunlit(s))))
        .collect();
    let lit = time_mean(&t, &flags);
    let input = SensorFovInput {
        timeline,
        sensors: vec![sensor("PZ", Vec3::Z), sensor("MZ", -Vec3::Z)],
        joints: Vec::new(),
    };
    let out = SensorFov::run(&input).unwrap();
    let sun = |i: usize| {
        out.sensors[i]
            .targets
            .iter()
            .find(|t| t.target == SensorFovTarget::Sun)
            .unwrap()
            .clone()
    };
    assert!((sun(0).intrusion_fraction.value() - lit).abs() < 1e-12);
    assert!(sun(0).min_angle.value() < 1e-6);
    assert_eq!(sun(1).intrusion_fraction.value(), 0.0);
    assert_eq!(out.series.channels.len(), 6);
    assert_eq!(out.checks[0].verdict, Verdict::Warning);
}

#[test]
fn nadir_pointing_sensor_sees_earth() {
    // +Z をナディア指向: +Z の視線は地球の円盤の中（縁までの角 = −asin(R/r)）、−Z は天頂（π − asin(R/r)）
    let input = SensorFovInput {
        timeline: leo_timeline(nadir_pointing_z(), 0.5, 30.0),
        sensors: vec![sensor("DOWN", Vec3::Z), sensor("UP", -Vec3::Z)],
        joints: Vec::new(),
    };
    let out = SensorFov::run(&input).unwrap();
    let earth = |i: usize| {
        out.sensors[i]
            .targets
            .iter()
            .find(|t| t.target == SensorFovTarget::EarthLimb)
            .unwrap()
            .clone()
    };
    assert_eq!(earth(0).intrusion_fraction.value(), 1.0);
    assert_eq!(earth(1).intrusion_fraction.value(), 0.0);
    let rho = (R_EARTH
        / input
            .timeline
            .orbit()
            .elements()
            .expect("elements")
            .elements
            .semi_major_axis
            .value())
    .asin();
    assert!((earth(0).min_angle.value() + rho).abs() < 1e-3);
    assert_eq!(earth(0).windows.len(), 1);
}

/// 太陽は侵入せず、地球の縁だけが侵入しているとき。太陽の上限は満たし、全天体を合わせた上限は破る。
#[test]
fn per_body_limit_judges_only_that_body() {
    let t = [0.0, 10.0, 20.0];
    let geometry = [0, 1, 2].map(|_| Geometry {
        sun_body: -Vec3::Z,
        targets: (-Vec3::Z).into(),
        sun_visible: true,
        nadir_body: Vec3::Z,
        central_radius_rad: 0.5,
        bright: vec![moon(-Vec3::Z, false)],
    });
    let mut s = sensor("STT", Vec3::Z);
    s.exclusion_earth = Some(Qty::from_raw(1.0));
    let mut series = Series {
        t: t.to_vec(),
        channels: Vec::new(),
        shadows: Vec::new(),
    };
    let r = evaluate_sensor(
        &s,
        &EARTH_ORBIT_TARGETS,
        &t,
        (&geometry, &[Vec3::Z; 3]),
        &mut series,
    );
    assert_eq!(r.intrusion_fraction.value(), 1.0);
    let zero = Fraction::new(0.0);
    let by_body =
        |checks: &[Check], key: &str| checks.iter().find(|c| c.key == key).map(|c| c.verdict);

    // 太陽だけに上限: 太陽は OK、地球の縁は上限が無いので警告、合わせた判定も上限が無いので警告
    s.max_intrusion_by_target = vec![SensorFovTargetLimit {
        target: SensorFovTarget::Sun,
        max_fraction: zero,
    }];
    let checks = checks_for(&s, &r);
    assert_eq!(by_body(&checks, "intrusion:STT:sun"), Some(Verdict::Ok));
    assert_eq!(
        by_body(&checks, "intrusion:STT:earth_limb"),
        Some(Verdict::Warning)
    );
    assert_eq!(by_body(&checks, "intrusion:STT"), Some(Verdict::Warning));

    // 合わせた判定に上限: 地球の縁の侵入で違反
    s.max_intrusion_by_target.clear();
    s.max_intrusion_fraction = Some(zero);
    let checks = checks_for(&s, &r);
    assert_eq!(by_body(&checks, "intrusion:STT"), Some(Verdict::Violation));
    assert_eq!(by_body(&checks, "intrusion:STT:sun"), Some(Verdict::Ok));
}
