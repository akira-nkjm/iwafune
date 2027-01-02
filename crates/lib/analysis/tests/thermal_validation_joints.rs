//! 関節を持つ外面の入熱を、円軌道と固定角の手計算で確かめる。

mod common;

use common::*;
use sat_analysis::power::solar::{JointLaws, SolarJointLaw};
use sat_analysis::spec::Analysis;
use sat_analysis::structure::external_geometry::ShadowingInput;
use sat_analysis::structure::interference::InterferenceBox;
use sat_analysis::thermal::steady::{ThermalSteady, ThermalSteadyCase, ThermalSteadyInput};
use sat_analysis::thermal::{ThermalExposure, ThermalJoint, ThermalNetwork};
use sat_astro::attitude::AttitudeLaw;
use sat_astro::constants::{AU, R_EARTH, SIGMA_SB};
use sat_astro::ephem::CentralBody;
use sat_astro::math::{Quat, Vec3};
use sat_astro::orbit::{OrbitElements, OrbitSpec, Propagator};
use sat_astro::time::Epoch;
use sat_astro::timeline::{TimelineSpec, build};
use sat_units::typed::{Fraction, Qty};
use std::f64::consts::{FRAC_PI_2, PI};

const ALPHA: f64 = 0.92;
const EPS: f64 = 0.86;
const AREA: f64 = 0.01;
const ABSORBED: f64 = ALPHA * SOLAR * AREA;

fn joint(axis: Vec3, law: SolarJointLaw, parts: &[&str]) -> ThermalJoint {
    ThermalJoint {
        id: "drive".into(),
        parent: None,
        pivot: Vec3::ZERO,
        axis,
        law,
        range: None,
        max_rate: None,
        parts: parts.iter().map(|id| (*id).into()).collect(),
    }
}

fn plate(normal: Vec3) -> ThermalNetwork {
    network(
        vec![al_node("n", 0.05)],
        vec![surface("front", "n", AREA, normal, ALPHA, EPS)],
    )
}

fn circular_sun_orbit() -> TimelineSpec {
    let mut orbit = OrbitSpec::new(
        Epoch::parse("2030-01-01T00:00:00Z").unwrap(),
        OrbitElements {
            semi_major_axis: Qty::from_raw(AU),
            eccentricity: 0.0,
            inclination: Qty::from_raw(0.0),
            raan: Qty::from_raw(0.0),
            arg_perigee: Qty::from_raw(0.0),
            mean_anomaly: Qty::from_raw(0.0),
        },
        Propagator::Kepler,
    );
    orbit.central = CentralBody::Sun;
    let period = orbit.cycle().length_s();
    TimelineSpec::new(
        orbit,
        AttitudeLaw::Inertial {
            q_body_to_eci: Quat::IDENTITY,
        },
        Qty::from_raw(period),
        Qty::from_raw(period / 1440.0),
    )
}

/// 太陽中心の円軌道で太陽方向は慣性固定の機体から見て等速に一周する。
/// 書かれた面は max(0, −cos u)、平均は ∫[π/2, 3π/2] −cos u du / (2π) = 1/π。
/// 追尾する面は常に 1 なので平均の比は π。刻み π/720 の台形則の比の誤差は π·(π/720)²/12。
#[test]
fn inertial_panel_tracks_the_sun_through_an_orbit() {
    let tl = circular_sun_orbit();
    let exposure = ThermalExposure::OrbitAverage {
        timeline: tl.clone(),
    };
    let mut net = plate(Vec3::X);
    let written = steady(net.clone(), env(SOLAR, 200.0), exposure.clone(), vec![]).nodes[0]
        .absorbed
        .value();
    net.nodes.push(al_node("back", 0.05));
    net.surfaces
        .push(surface("back", "back", AREA, -Vec3::X, ALPHA, EPS));
    net.joints.push(joint(
        Vec3::Z,
        SolarJointLaw::SunTracking { track: Vec3::X },
        &["front", "back"],
    ));
    let tracked = steady(net.clone(), env(SOLAR, 200.0), exposure, vec![]);
    assert!((tracked.nodes[0].absorbed.value() - ABSORBED).abs() < 1e-9);
    assert_eq!(tracked.nodes[1].absorbed.value(), 0.0);
    assert!((tracked.nodes[0].absorbed.value() / written - PI).abs() < 6e-6);
    // 円軌道の期間に合わせて容量を増やし、周期全体の出力時刻で入熱を確かめる。
    net.nodes[0].parts[0].mass = Qty::from_raw(10_000.0);
    let out = transient(net, tl, env(SOLAR, 200.0), vec![], uniform(200.0));
    assert!(
        values(&out.series, "absorbed")
            .iter()
            .all(|q| (*q - ABSORBED).abs() < 1e-9)
    );
    assert!(
        values(&out.series, "back")
            .iter()
            .all(|t| (*t - 200.0).abs() < 1e-9)
    );
    assert!(out.checks.iter().any(|c| c.key == "joint_pose"));
}

/// +X から 20° の面をさらに 30° 回すと、直達日射の余弦は cos(20° + 30°)。
#[test]
fn fixed_joint_adds_to_written_incidence() {
    let theta0 = 20_f64.to_radians();
    let theta = 30_f64.to_radians();
    let mut net = plate(Vec3::new(theta0.cos(), theta0.sin(), 0.0));
    net.joints.push(joint(
        Vec3::Z,
        SolarJointLaw::Fixed {
            angle: Qty::from_raw(theta),
        },
        &["front"],
    ));
    let q = steady(net, env(SOLAR, 3.0), fixed_sun(true), vec![]).nodes[0]
        .absorbed
        .value();
    assert!((q - ABSORBED * (theta0 + theta).cos()).abs() < 1e-9);
}

/// 対向する面を 90° 回してナディアへ向けると F = (R/(R+h))²。直達日射は裏から来る。
#[test]
fn moved_normal_receives_planet_ir_and_albedo() {
    let mut net = plate(Vec3::X);
    net.joints.push(joint(
        Vec3::Y,
        SolarJointLaw::Fixed {
            angle: Qty::from_raw(-FRAC_PI_2),
        },
        &["front"],
    ));
    let h = 500e3;
    let ir = 237.0;
    let rho = 0.3;
    let mut environment = env(SOLAR, 3.0);
    environment.albedo = Some(Fraction::new(rho));
    environment.planet_ir = Some(Qty::from_raw(ir));
    let exposure = ThermalExposure::Fixed {
        sun_dir_body: Some(-Vec3::Z),
        nadir_body: Some(Vec3::Z),
        altitude: Qty::from_raw(h),
        central: CentralBody::Earth,
    };
    let q = steady(net, environment, exposure, vec![]).nodes[0]
        .absorbed
        .value();
    let expected = (ABSORBED * rho + EPS * ir * AREA) * (R_EARTH / (R_EARTH + h)).powi(2);
    assert!((q - expected).abs() < 1e-9);
}

/// 既存の熱量保存の検証と同じ台形則・相対誤差で、蝕による不等間隔の出力を積分する。
#[test]
fn transient_conserves_energy_with_tracking_and_eclipse() {
    let mut tl = timeline(5700.0, 1.0, 0.0);
    tl.attitude = AttitudeLaw::NadirPointing {
        axis: Vec3::Z,
        along_track: Vec3::X,
        reference: None,
    };
    let mut net = plate(Vec3::X);
    net.joints.push(joint(
        Vec3::Y,
        SolarJointLaw::SunTracking { track: Vec3::X },
        &["front"],
    ));
    let q_int = 3.0;
    let samples = build(&tl).unwrap();
    let out = transient(
        net,
        tl,
        env(SOLAR, 0.0),
        constant_phase(vec![load("n", q_int)]),
        uniform(200.0),
    );
    let (times, temp) = (&out.series.t, values(&out.series, "n"));
    assert!(times.windows(2).any(|t| t[1] - t[0] < 0.5));
    let q = values(&out.series, "absorbed");
    assert!(samples.iter().any(|s| s.sunlit == 0.0));
    assert!(samples.iter().any(|s| s.sunlit == 1.0));
    for (s, q) in samples.iter().zip(q) {
        // β は元期で指定し、太陽の軌道面からのずれを射影の長さとして残す。
        let sun = s.sun_dir_body();
        assert!((*q - ABSORBED * s.sunlit * sun.x.hypot(sun.z)).abs() < 1e-9);
    }
    let input: Vec<_> = q.iter().map(|q| q + q_int).collect();
    let radiation: Vec<_> = temp
        .iter()
        .map(|t| EPS * SIGMA_SB * AREA * t.powi(4))
        .collect();
    let incoming = trapezoid(times, &input);
    let stored = 0.05 * CP_AL * (temp.last().unwrap() - temp[0]);
    let error = incoming - trapezoid(times, &radiation) - stored;
    assert!(error.abs() < 1e-6 * incoming, "{error} J");
}

fn box_at(id: &str, position: Vec3, size: Vec3) -> InterferenceBox {
    InterferenceBox {
        id: id.into(),
        count: 1,
        position,
        size,
        orientation: Quat::IDENTITY,
        mount_ancestors: vec![],
    }
}

/// +Z から照らす。支点 (1, 0, 1) を通る Y 軸で 90° 回すと、遮る立方体の中心 (1, 0, 0) は (0, 0, 1) へ移る。
/// 0.05 m 四方の影は 0.1 m 四方の面の 1/4。書かれた配置には覆いも向き合う面も無い。動かした姿勢では、立方体の下面（0.05 m 四方）が
/// 面の真上 d = 1 − 0.005 − 0.025 = 0.97 m に平行に向き合う。小さな面どうしの形態係数 F ≈ A₂/(π d²) = 0.0025/(π·0.97²) = 8.46e-4
/// （面の中心からの距離の cos² による補正は、平均で −2·(0.1²/6 + 0.05²/6)/d² ≈ −0.44 %。許容は 1 %）。覆いは無い。
#[test]
fn moving_box_casts_a_shadow_and_faces_the_plate_in_its_pose() {
    let mut net = plate(Vec3::Z);
    net.shadowing = Some(ShadowingInput {
        enabled: None,
        boxes: vec![
            box_at("front", Vec3::ZERO, Vec3::new(0.1, 0.1, 0.01)),
            box_at("blocker", Vec3::X, Vec3::new(0.05, 0.05, 0.05)),
        ],
    });
    let exposure = ThermalExposure::Fixed {
        sun_dir_body: Some(Vec3::Z),
        nadir_body: None,
        altitude: Qty::from_raw(500e3),
        central: CentralBody::Earth,
    };
    let written = steady(net.clone(), env(SOLAR, 3.0), exposure.clone(), vec![]);
    let mut drive = joint(
        Vec3::Y,
        SolarJointLaw::Fixed {
            angle: Qty::from_raw(FRAC_PI_2),
        },
        &["blocker"],
    );
    drive.pivot = Vec3::X + Vec3::Z;
    net.joints.push(drive);
    let moved = steady(net, env(SOLAR, 3.0), exposure, vec![]);
    assert!((written.nodes[0].absorbed.value() - ABSORBED).abs() < 1e-9);
    assert!((moved.nodes[0].absorbed.value() - 0.75 * ABSORBED).abs() < 1e-9);
    let report = moved.shadowing.unwrap();
    assert_eq!(report.casters, ["blocker"]);
    assert_eq!(report.parts[0].covered.unwrap().value(), 0.0);
    let facing = 0.0025 / (PI * 0.97 * 0.97);
    let measured = report.parts[0].facing.unwrap().value();
    assert!(
        (measured - facing).abs() < 0.01 * facing,
        "{measured} vs {facing}"
    );
    assert_eq!(report.parts[0].facing_by.as_deref().unwrap(), ["blocker"]);
    assert!((report.parts[0].mean.value() - 0.75).abs() < 1e-12);
}

/// 書かれた姿勢で外面の 1/4 を覆う箱（z ∈ [0.005, 0.055]、面の平面 z = 0.005 に接する 0.05 m 四方）を、X 軸のまわりに半回転させて
/// 面の裏（z ∈ [−0.055, −0.005]）へ動かす。動かした姿勢では面 +Z は覆われないので、直達日射は全部（ABSORBED）で、覆われた割合は 0。
/// 書かれた姿勢で覆っていた部品は、覆う部品の一覧に残る。
#[test]
fn moving_a_cover_uncovers_the_face_in_its_pose() {
    let mut net = plate(Vec3::Z);
    net.shadowing = Some(ShadowingInput {
        enabled: None,
        boxes: vec![
            box_at("front", Vec3::ZERO, Vec3::new(0.1, 0.1, 0.01)),
            box_at("cover", Vec3::Z * 0.03, Vec3::new(0.05, 0.05, 0.05)),
        ],
    });
    net.joints.push(joint(
        Vec3::X,
        SolarJointLaw::Fixed {
            angle: Qty::from_raw(PI),
        },
        &["cover"],
    ));
    let exposure = ThermalExposure::Fixed {
        sun_dir_body: Some(Vec3::Z),
        nadir_body: None,
        altitude: Qty::from_raw(500e3),
        central: CentralBody::Earth,
    };
    let moved = steady(net, env(SOLAR, 3.0), exposure, vec![]);
    assert!((moved.nodes[0].absorbed.value() - ABSORBED).abs() < 1e-9);
    let report = moved.shadowing.unwrap();
    assert!(report.casters.is_empty());
    assert_eq!(report.parts[0].covered.unwrap().value(), 0.0);
    assert_eq!(report.parts[0].covered_by.as_deref().unwrap(), ["cover"]);
}

/// 親が +Z まわりに 90° 回すと、子の追尾軸 +Y は −X になり、子は太陽 (Y+Z)/√2 に正対できる。
#[test]
fn child_joint_tracks_in_its_parents_rotated_frame() {
    let mut net = plate(Vec3::X);
    let mut parent = joint(
        Vec3::Z,
        SolarJointLaw::Fixed {
            angle: Qty::from_raw(FRAC_PI_2),
        },
        &[],
    );
    parent.id = "parent".into();
    let mut child = joint(
        Vec3::Y,
        SolarJointLaw::SunTracking { track: Vec3::X },
        &["front"],
    );
    child.parent = Some(parent.id.clone());
    net.joints = vec![child, parent];
    let exposure = ThermalExposure::Fixed {
        sun_dir_body: (Vec3::Y + Vec3::Z).normalized(),
        nadir_body: None,
        altitude: Qty::from_raw(500e3),
        central: CentralBody::Earth,
    };
    let moved = steady(net, env(SOLAR, 3.0), exposure, vec![]);
    assert!((moved.nodes[0].absorbed.value() - ABSORBED).abs() < 1e-9);
}

/// +X の面を持つ節点を Y 軸のまわりに 90° 回すと、面は (0, 0, 1) の近くへ移動して −Z を向く。
/// 原点の 0.05 m 四方の箱が 0.1 m 四方の面の 1/4 を遮る。
#[test]
fn moving_receiver_enters_a_stationary_shadow() {
    let mut net = plate(Vec3::X);
    net.shadowing = Some(ShadowingInput {
        enabled: None,
        boxes: vec![
            box_at("front", Vec3::X, Vec3::new(0.01, 0.1, 0.1)),
            box_at("blocker", Vec3::ZERO, Vec3::new(0.05, 0.05, 0.05)),
        ],
    });
    let mut drive = joint(
        Vec3::Y,
        SolarJointLaw::Fixed {
            angle: Qty::from_raw(FRAC_PI_2),
        },
        &["front"],
    );
    drive.pivot = Vec3::X + Vec3::Z;
    net.joints.push(drive);
    let exposure = ThermalExposure::Fixed {
        sun_dir_body: Some(-Vec3::Z),
        nadir_body: None,
        altitude: Qty::from_raw(500e3),
        central: CentralBody::Earth,
    };
    let moved = steady(net, env(SOLAR, 3.0), exposure, vec![]);
    assert!((moved.nodes[0].absorbed.value() - 0.75 * ABSORBED).abs() < 1e-9);
    assert_eq!(moved.shadowing.unwrap().casters, ["blocker"]);
}

fn tracked_shadow(law: SolarJointLaw, sun_deg: f64) -> f64 {
    let mut net = plate(Vec3::Z);
    net.shadowing = Some(ShadowingInput {
        enabled: None,
        boxes: vec![
            box_at("front", Vec3::ZERO, Vec3::new(0.1, 0.1, 0.01)),
            box_at(
                "blocker",
                Vec3::new(-0.06, 0.0, 0.1),
                Vec3::new(0.06, 0.1, 0.01),
            ),
        ],
    });
    net.joints.push(joint(Vec3::Y, law, &["blocker"]));
    let a = sun_deg.to_radians();
    let exposure = ThermalExposure::Fixed {
        sun_dir_body: Some(Vec3::new(a.sin(), 0.0, a.cos())),
        nadir_body: None,
        altitude: Qty::from_raw(500e3),
        central: CentralBody::Earth,
    };
    // 受光面は動かさないので、日照割合に依らない入射の余弦 cos a を割って日照割合を取り出す。
    steady(net, env(SOLAR, 3.0), exposure, vec![]).nodes[0]
        .absorbed
        .value()
        / (ABSORBED * a.cos())
}

/// 影の姿勢は電源と同じ 5° の格子に丸める。太陽が +Z から 1° なら丸めた角度は 0 で、箱は書かれた姿勢のまま
/// （固定角 0 と同じ日照割合）。10° は格子点なので、同じ角度の固定の関節と同じ日照割合になる。
#[test]
fn tracking_shadows_use_the_five_degree_grid() {
    let track = |deg: f64| tracked_shadow(SolarJointLaw::SunTracking { track: Vec3::Z }, deg);
    let fixed = |angle: f64, sun: f64| {
        tracked_shadow(
            SolarJointLaw::Fixed {
                angle: Qty::from_raw(angle.to_radians()),
            },
            sun,
        )
    };
    assert!((track(1.0) - fixed(0.0, 1.0)).abs() < 1e-12);
    assert!((track(10.0) - fixed(10.0, 10.0)).abs() < 1e-9);
    assert!((track(10.0) - fixed(0.0, 10.0)).abs() > 1e-3);
}

/// ケースの関節の則は、その則を書いた網で解いた温度と同じで、ほかのケースには効かない。知らない関節の則は誤り。
#[test]
fn a_case_can_replace_the_joint_law() {
    let law = |degrees: f64| SolarJointLaw::Fixed {
        angle: Qty::from_raw(degrees.to_radians()),
    };
    let net = |degrees| {
        let mut net = plate(Vec3::X);
        net.joints.push(joint(Vec3::Z, law(degrees), &["front"]));
        net
    };
    let case = |id: &str, joint_laws| ThermalSteadyCase {
        id: id.into(),
        label: String::new(),
        environment: env(SOLAR, 3.0),
        exposure: fixed_sun(true),
        loads: vec![],
        heaters: vec![],
        mode_loads: None,
        joint_laws,
    };
    let laws = |id: &str| JointLaws::from([(id.to_owned(), law(60.0))]);
    let run = |network, cases| {
        ThermalSteady::run(&ThermalSteadyInput {
            network,
            cases,
            margin: Default::default(),
        })
    };
    let both = vec![
        case("written", JointLaws::new()),
        case("held", laws("drive")),
    ];
    let out = run(net(0.0), both).unwrap();
    let absorbed = |i: usize| out.cases[i].nodes[0].absorbed.value();
    // 直達日射の余弦は cos 0° = 1 と cos 60° = 0.5
    assert!((absorbed(0) - ABSORBED).abs() < 1e-9);
    assert!((absorbed(1) - 0.5 * ABSORBED).abs() < 1e-9);
    let written = run(net(60.0), vec![case("held", JointLaws::new())]).unwrap();
    assert_eq!(
        out.cases[1].nodes[0].temperature,
        written.cases[0].nodes[0].temperature
    );
    assert!(run(net(0.0), vec![case("x", laws("other"))]).is_err());
}
