//! 太陽電池へのアルベドの入射のテスト。手計算は `S·a·F`（`F` は形態係数）。オフの結果は従来の値と厳密に等しい。

use super::*;
use crate::power::OrbitGeneration;
use crate::power::orbit_generation::OrbitGenerationInput;
use crate::power::testkit::{leo_timeline, nadir_pointing_z, sun_pointing_z};
use crate::spec::Analysis;
use sat_astro::constants::{EARTH_ALBEDO, R_EARTH};
use sat_astro::ephem::CentralBody;
use sat_astro::math::{Quat, Vec3};
use sat_astro::time::Epoch;
use sat_astro::timeline::TimelineSample;

fn panel(id: &str, normal: Vec3) -> SolarPanel {
    SolarPanel {
        id: id.to_owned(),
        area: Qty::from_raw(1.0),
        cell_efficiency: Fraction::new(0.3),
        packing_factor: Some(Fraction::new(0.9)),
        eol_factor: Some(Fraction::new(0.8)),
        normal,
    }
}

fn array(panels: Vec<SolarPanel>, albedo: Option<SolarAlbedo>) -> SolarArray {
    SolarArray {
        panels,
        solar_flux: Some(Qty::from_raw(1361.0)),
        conversion_efficiency: Some(Fraction::new(0.9)),
        shadowing: None,
        joints: Vec::new(),
        albedo,
    }
}

/// 太陽がちょうど衛星の真上（直下点が真昼）にある時刻のサンプル。機体座標系 = ECI。
fn subsolar_sample(altitude_m: f64) -> TimelineSample {
    TimelineSample {
        central: sat_astro::ephem::CentralBody::Earth,
        t_s: 0.0,
        epoch: Epoch::parse("2027-04-01T00:00:00Z").unwrap(),
        r_eci: Vec3::new(R_EARTH + altitude_m, 0.0, 0.0),
        v_eci: Vec3::new(0.0, 7.5e3, 0.0),
        sun_dir_eci: Vec3::X,
        sun_distance_m: sat_astro::constants::AU,
        sunlit: 1.0,
        shadow: sat_astro::shadow::ShadowFactors::central_only(1.0),
        q_body_to_eci: Quat::IDENTITY,
    }
}

/// 高度 550 km、地球を向く平板（法線 = ナディア = −X）、直下点が真昼、アルベド 0.30、感度 1:
/// 入射 `E = S·a·F`、`F = (R/(R+h))²`（R = `R_EARTH`）`= 0.847498`、`E = 1361 × 0.30 × 0.847498 = 346.04 W/m²`。
/// 発電（BOL）= `E × 面積 1 m² × セル効率 0.3 × 実装率 0.9 × 変換効率 0.9` = 84.09 W。
#[test]
fn nadir_plate_at_the_subsolar_point_by_hand() {
    let a = array(vec![panel("N", -Vec3::X)], Some(SolarAlbedo::default()));
    let model = a.albedo_model(CentralBody::Earth).unwrap().unwrap();
    assert_eq!(model.albedo, EARTH_ALBEDO);
    assert_eq!(model.source, AlbedoSource::BodyDefault);
    assert_eq!(model.response, 1.0);
    let normals = a.panel_normals(&a.joint_state());
    let p = a.sample_albedo_powers(&model, &normals, &subsolar_sample(550.0e3), SolarLife::Bol);
    let f = (R_EARTH / (R_EARTH + 550.0e3)).powi(2);
    let e = 1361.0 * 0.30 * f;
    assert!((e - 346.04).abs() < 0.01, "{e}");
    let expect = e * 0.3 * 0.9 * 0.9;
    assert!((p[0].value() - expect).abs() < 1e-9, "{}", p[0].value());
    assert!((p[0].value() - 84.09).abs() < 0.01);
    // 感度 0.5 は線形に効き、EOL は EOL 係数 0.8 を掛ける
    let half = SolarAlbedo {
        value: None,
        response: Some(Fraction::new(0.5)),
    };
    let m = half.resolve(CentralBody::Earth).unwrap();
    let h = a.sample_albedo_powers(&m, &normals, &subsolar_sample(550.0e3), SolarLife::Eol);
    assert!((h[0].value() - expect * 0.5 * 0.8).abs() < 1e-9);
    // 天頂側の面（+X）は天体を見ないので 0
    let up = array(vec![panel("U", Vec3::X)], Some(SolarAlbedo::default()));
    let normals = up.panel_normals(&up.joint_state());
    let z = up.sample_albedo_powers(&model, &normals, &subsolar_sample(550.0e3), SolarLife::Bol);
    assert_eq!(z[0].value(), 0.0);
}

/// 直下点が夜側（太陽が天体の向こう）では 0。
#[test]
fn no_reflection_on_the_night_side() {
    let a = array(vec![panel("N", -Vec3::X)], Some(SolarAlbedo::default()));
    let model = a.albedo_model(CentralBody::Earth).unwrap().unwrap();
    let mut night = subsolar_sample(550.0e3);
    night.sun_dir_eci = -Vec3::X;
    let normals = a.panel_normals(&a.joint_state());
    let p = a.sample_albedo_powers(&model, &normals, &night, SolarLife::Bol);
    assert_eq!(p[0].value(), 0.0);
}

#[test]
fn value_defaults_and_ranges() {
    let on = SolarAlbedo::default();
    assert_eq!(on.resolve(CentralBody::Moon).unwrap().albedo, 0.12);
    // 太陽は反射が無いので、書かれた値を使わない
    let written = SolarAlbedo {
        value: Some(Fraction::new(0.4)),
        response: None,
    };
    let sun = written.resolve(CentralBody::Sun).unwrap();
    assert_eq!((sun.albedo, sun.source), (0.0, AlbedoSource::NoReflection));
    let earth = written.resolve(CentralBody::Earth).unwrap();
    assert_eq!((earth.albedo, earth.source), (0.4, AlbedoSource::Written));
    // 既定値の無い天体は、値が無ければ入力を求める
    assert!(on.resolve(CentralBody::Mars).is_err());
    assert_eq!(written.resolve(CentralBody::Mars).unwrap().albedo, 0.4);
    for bad in [
        SolarAlbedo {
            value: Some(Fraction::new(1.2)),
            response: None,
        },
        SolarAlbedo {
            value: None,
            response: Some(Fraction::new(-0.1)),
        },
    ] {
        assert!(
            array(vec![panel("P", Vec3::Z)], Some(bad))
                .validate()
                .is_err()
        );
    }
}

fn generation(
    albedo: Option<SolarAlbedo>,
    attitude: sat_astro::attitude::AttitudeLaw,
) -> OrbitGenerationInput {
    OrbitGenerationInput {
        joint_limits: Vec::new(),
        timeline: leo_timeline(attitude, 2.0, 10.0),
        array: array(vec![panel("PZ", Vec3::Z)], albedo),
        life: Some(SolarLife::Bol),
    }
}

/// オフのとき、結果にアルベドの欄も注意も無く、JSON にも出ない。感度 0 でオンにしても合計は同じ（0 を足すだけ）。
#[test]
fn off_adds_nothing() {
    let off = OrbitGeneration::run(&generation(None, sun_pointing_z())).unwrap();
    assert!(off.albedo.is_none());
    assert!(off.checks.iter().all(|c| c.key != "albedo"));
    let json = serde_json::to_string(&off).unwrap();
    assert!(!json.contains("albedo"), "{json}");
    let zero = SolarAlbedo {
        value: None,
        response: Some(Fraction::new(0.0)),
    };
    let on = OrbitGeneration::run(&generation(Some(zero), sun_pointing_z())).unwrap();
    assert_eq!(on.orbit_average, off.orbit_average);
    assert_eq!(on.peak, off.peak);
    assert_eq!(on.albedo.as_ref().unwrap().orbit_average.value(), 0.0);
    assert!(on.checks.iter().any(|c| c.key == "albedo"));
}

/// 太陽を追うパドル（+Z を太陽へ）では、アルベドの増加は軌道平均で直達の 1 % 未満（面が太陽側を向き、地球をほとんど見ない）。
#[test]
fn sun_tracking_paddle_gains_less_than_one_percent() {
    let on =
        OrbitGeneration::run(&generation(Some(SolarAlbedo::default()), sun_pointing_z())).unwrap();
    let al = on.albedo.as_ref().unwrap();
    assert!(al.orbit_average.value() > 0.0);
    let gain = al.orbit_average.value() / al.direct_orbit_average.value();
    assert!(gain < 0.01, "{gain}");
    assert!(
        (al.orbit_average.value() + al.direct_orbit_average.value() - on.orbit_average.value())
            .abs()
            < 1e-9
    );
    assert!(
        (al.energy_per_orbit.value() - al.orbit_average.value() * on.period.value()).abs() < 1e-6
    );
}

/// 地球を向く機体固定の面（ナディア指向の +Z）は、アルベドで発電が増える（太陽を追わない面ほど大きい）。
#[test]
fn nadir_facing_panel_gains_more() {
    let sun =
        OrbitGeneration::run(&generation(Some(SolarAlbedo::default()), sun_pointing_z())).unwrap();
    let nadir = OrbitGeneration::run(&generation(
        Some(SolarAlbedo::default()),
        nadir_pointing_z(),
    ))
    .unwrap();
    let ratio = |o: &crate::power::orbit_generation::OrbitGenerationOutput| {
        let a = o.albedo.as_ref().unwrap();
        a.orbit_average.value() / a.direct_orbit_average.value().max(1e-12)
    };
    // +Z が地球を向くので、直達はほとんど無く（太陽に背を向ける）、アルベドが直達を上回る
    assert!(ratio(&nadir) > 10.0 * ratio(&sun));
    let a = nadir.albedo.as_ref().unwrap();
    assert!((a.panels[0].orbit_average.value() - a.orbit_average.value()).abs() < 1e-9);
}

/// `power.solar_sunlit`: 時系列のケースは、直達 + アルベド = 合計になり、方向だけのケースにはアルベドを足さない。
#[test]
fn sunlit_cases_split_direct_and_albedo() {
    use crate::power::solar_sunlit::{
        SolarSunlit, SolarSunlitCase, SolarSunlitInput, SolarSunlitSun,
    };
    let cases = || {
        vec![
            SolarSunlitCase {
                id: "nadir".to_owned(),
                label: String::new(),
                sun: SolarSunlitSun::Timeline {
                    timeline: Box::new(leo_timeline(nadir_pointing_z(), 1.0, 20.0)),
                },
                joint_laws: Default::default(),
            },
            SolarSunlitCase {
                id: "fixed".to_owned(),
                label: String::new(),
                sun: SolarSunlitSun::Direction {
                    sun_dir_body: Vec3::Z,
                },
                joint_laws: Default::default(),
            },
        ]
    };
    let run = |albedo| {
        SolarSunlit::run(&SolarSunlitInput {
            array: array(vec![panel("PZ", Vec3::Z)], albedo),
            cases: cases(),
        })
        .unwrap()
    };
    let off = run(None);
    let on = run(Some(SolarAlbedo::default()));
    assert!(off.albedo.is_empty() && off.checks.is_empty());
    let (n_off, n_on) = (&off.cases[0], &on.cases[0]);
    let part = on.albedo[0].bol.value();
    assert_eq!(on.albedo.len(), 1);
    assert!(part > 0.0);
    assert!((n_on.bol.value() - n_off.bol.value() - part).abs() < 1e-9);
    assert!((on.albedo[0].panels[0].bol.value() - part).abs() < 1e-9);
    // 方向だけのケースは中心天体を持たないので、そのまま
    assert_eq!(on.cases[1].bol, off.cases[1].bol);
    assert!(
        on.checks
            .iter()
            .any(|c| c.key == "albedo" && c.message.contains("Sun direction"))
    );
}

/// 中心天体が違うケースは、それぞれの天体の既定値で計算し、注意もケースごとの値を言う（地球 0.30・月 0.12）。
#[test]
fn sunlit_check_follows_each_cases_central_body() {
    use crate::power::solar_sunlit::{
        SolarSunlit, SolarSunlitCase, SolarSunlitInput, SolarSunlitSun,
    };
    use sat_astro::orbit::Trajectory;
    let case = |id: &str, central: Option<CentralBody>| {
        let mut spec = leo_timeline(nadir_pointing_z(), 1.0, 60.0);
        if let (Some(c), Trajectory::Elements(o)) = (central, &mut spec.sampling.orbit) {
            o.central = c;
        }
        SolarSunlitCase {
            id: id.to_owned(),
            label: String::new(),
            sun: SolarSunlitSun::Timeline {
                timeline: Box::new(spec),
            },
            joint_laws: Default::default(),
        }
    };
    let out = SolarSunlit::run(&SolarSunlitInput {
        array: array(vec![panel("PZ", Vec3::Z)], Some(SolarAlbedo::default())),
        cases: vec![case("earth", None), case("moon", Some(CentralBody::Moon))],
    })
    .unwrap();
    let checks: Vec<_> = out.checks.iter().filter(|c| c.key == "albedo").collect();
    assert_eq!(checks.len(), 2);
    assert!(checks[0].message.contains("albedo 30.0 %") && checks[0].message.contains("earth"));
    assert!(checks[1].message.contains("albedo 12.0 %") && checks[1].message.contains("moon"));
    assert!(!checks[0].message.contains("moon") && !checks[1].message.contains("earth"));
}

/// 感度 0 でオンにしても、サンプルごとの反射の 0 を作って持たない（パネル × サンプルぶんのメモリ）。
/// 出すときは 0 の列で、合計・発電は感度 1 でないオフの値と同じ。
#[test]
fn zero_response_does_not_keep_a_per_sample_series() {
    let samples = [subsolar_sample(550.0e3), subsolar_sample(560.0e3)];
    let zero = SolarAlbedo {
        value: None,
        response: Some(Fraction::new(0.0)),
    };
    let on = array(vec![panel("N", -Vec3::X)], Some(zero));
    let model = on.albedo_model(CentralBody::Earth).unwrap();
    let with = SolarProfile::build(&on, &samples, model.as_ref());
    assert!(with.panel_albedo_bol.iter().all(Vec::is_empty));
    assert_eq!(with.panel_albedo(0, SolarLife::Bol), Some(vec![0.0, 0.0]));
    assert_eq!(with.total_albedo(SolarLife::Eol), Some(vec![0.0, 0.0]));
    let off = array(vec![panel("N", -Vec3::X)], None);
    let without = SolarProfile::build(&off, &samples, None);
    assert_eq!(with.panel_bol, without.panel_bol);
}
