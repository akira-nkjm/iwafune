//! 関節の駆動の確認（手計算）。β 角がほぼ 0 の円軌道・ナディア指向では、軌道面の法線（機体 y）まわりに太陽を追う関節は
//! 軌道の角速度 ω₀ = 2π/P で一様に回る。

use super::super::*;
use crate::joint::{SolarJointLaw, SolarJointRange, ThermalJoint};
use crate::power::testkit::{leo_timeline, nadir_pointing_z};
use crate::structure::mass_properties::MassPropertiesItem;
use sat_astro::math::Mat3;

const BODY_KG: f64 = 8.0;
const PADDLE_KG: f64 = 2.0;
/// パドルの中心から軸までの距離 [m]
const ARM: f64 = 0.5;

fn item(id: &str, mass: f64, position: Vec3, size: Option<Vec3>) -> MassPropertiesItem {
    MassPropertiesItem {
        id: id.to_owned(),
        mass: Qty::from_raw(mass),
        count: 1,
        position,
        size,
        shape: Default::default(),
        orientation: None,
        inertia: None,
        moved_by: Vec::new(),
    }
}

/// 原点の質点（8 kg）と、軸から 0.5 m 離れた板（2 kg、0.6 × 0.4 × 0.01 m）。擾乱は無い。
fn input(max_rate_deg_s: Option<f64>, range_deg: Option<f64>) -> RwUnloadingInput {
    let joint = ThermalJoint {
        id: "PADDLE".to_owned(),
        parent: None,
        pivot: Vec3::ZERO,
        axis: Vec3::Y,
        law: SolarJointLaw::SunTracking { track: Vec3::X },
        range: range_deg.map(|r| SolarJointRange {
            min: Qty::from_raw(-r.to_radians()),
            max: Qty::from_raw(r.to_radians()),
        }),
        max_rate: max_rate_deg_s.map(|r| Qty::from_raw(r.to_radians())),
        parts: vec!["PADDLE".to_owned()],
    };
    RwUnloadingInput {
        timeline: leo_timeline(nadir_pointing_z(), 2.0, 10.0),
        spacecraft: DisturbanceSpacecraft {
            inertia: Mat3::diagonal(Vec3::new(0.05, 0.05, 0.05)),
            aero: None,
            srp: None,
            geometry: None,
            residual_dipole: None,
            atmosphere: Default::default(),
            density_scale: None,
            thrust: None,
            joint_envelope: None,
        },
        wheels: [("RW_X", Vec3::X), ("RW_Y", Vec3::Y), ("RW_Z", Vec3::Z)]
            .iter()
            .map(|(id, axis)| RwWheel {
                id: (*id).to_owned(),
                axis: *axis,
                max_momentum: Qty::from_raw(0.02),
                max_torque: Qty::from_raw(0.002),
            })
            .collect(),
        usable_momentum_fraction: None,
        required_unload_interval: None,
        rcs: None,
        joint_drive: Some(RwUnloadingJointInput {
            items: vec![
                item("BODY", BODY_KG, Vec3::ZERO, None),
                item(
                    "PADDLE",
                    PADDLE_KG,
                    Vec3::new(ARM, 0.0, 0.0),
                    Some(Vec3::new(0.6, 0.4, 0.01)),
                ),
            ],
            joints: vec![joint],
        }),
    }
}

/// 軸まわりの、機体に対する回転の慣性: 板の自身の m(a² + c²)/12 と、換算質量 mM/(m+M) × 腕²（重心も動くので m ではない）。
fn relative_inertia() -> f64 {
    let own = PADDLE_KG * (0.6f64.powi(2) + 0.01f64.powi(2)) / 12.0;
    let reduced = PADDLE_KG * BODY_KG / (PADDLE_KG + BODY_KG);
    own + reduced * ARM * ARM
}

/// 一様に回るパドルの角運動量は I·ω₀ で一定。y のホイールだけがその逆向きを持ち、反トルクはほぼ 0。
/// 外からのトルクが無いので永年成分は無いが、容量からは空けておく量として結果に出る。
#[test]
fn a_steadily_tracking_paddle_loads_the_wheel_on_its_axis() {
    let out = RwUnloading::run(&input(None, None)).unwrap();
    let drive = out.joint_drive.as_ref().unwrap();
    let rate = std::f64::consts::TAU / out.period.value();
    let expect = relative_inertia() * rate;
    let got = drive.peak_momentum.value();
    assert!((got - expect).abs() < 0.01 * expect, "{got} vs {expect}");
    let peak = drive.joints[0].peak_rate.value();
    assert!((peak - rate).abs() < 0.01 * rate, "{peak} vs {rate}");
    assert_eq!(drive.joints[0].jumps, 0);
    let torque = drive.peak_torque.value();
    assert!(torque * out.period.value() < 0.05 * expect, "{torque}");
    assert!((out.wheels[1].peak_momentum.value() - got).abs() < 1e-3 * expect);
    assert!(out.wheels[0].peak_momentum.value() < 1e-6);
    assert!((out.peak_momentum.value() - got).abs() < 1e-12);
    assert!(out.secular_per_orbit.value() < 1e-15);
    assert!(out.peak_disturbance.value() < 1e-15);
    let check = out.checks.iter().find(|c| c.key == "joint_drive").unwrap();
    assert!(check.message.contains("PADDLE"), "{}", check.message);
}

/// ±90° の範囲で太陽が裏へ回ると、パドルは反対の端へ戻る。上限 0.5°/s があれば戻りの角運動量は I × 0.5°/s、
/// 止まった状態から 1 刻み（10 s）で動き出す反トルクは I × 0.5°/s ÷ 10 s。
#[test]
fn a_rate_limited_return_gives_the_reaction_torque_of_the_drive() {
    let out = RwUnloading::run(&input(Some(0.5), Some(90.0))).unwrap();
    let drive = out.joint_drive.as_ref().unwrap();
    let h = relative_inertia() * 0.5f64.to_radians();
    let got = drive.peak_momentum.value();
    assert!((got - h).abs() < 1e-6 * h, "{got} vs {h}");
    let torque = drive.peak_torque.value();
    assert!(
        (torque - h / 10.0).abs() < 1e-6 * h,
        "{torque} vs {}",
        h / 10.0
    );
    assert!((out.wheels[1].peak_torque.value() - torque).abs() < 1e-12);
    // 容量は 1 台の 0.016 N·m·s。戻りの 0.0048 N·m·s を超えないので飽和しない
    assert!(out.first_saturation.is_none());
}

/// 上限が無ければ戻りの速さは決まらない。戻りを数え、角運動量は追尾の分だけにして、判定文が上限を書くよう求める。
#[test]
fn a_return_without_a_rate_limit_is_counted_but_not_in_the_momentum() {
    let out = RwUnloading::run(&input(None, Some(90.0))).unwrap();
    let drive = out.joint_drive.as_ref().unwrap();
    assert!(drive.joints[0].jumps >= 1);
    let tracking = relative_inertia() * std::f64::consts::TAU / out.period.value();
    let got = drive.peak_momentum.value();
    assert!(
        (got - tracking).abs() < 0.01 * tracking,
        "{got} vs {tracking}"
    );
    let check = out.checks.iter().find(|c| c.key == "joint_drive").unwrap();
    assert!(check.message.contains("max_rate"), "{}", check.message);
}

/// 駆動の角運動量はアンロード間隔の容量から引かれ、永年成分は変えない。
#[test]
fn the_drive_momentum_shortens_the_unload_interval() {
    let mut with = input(Some(0.5), Some(90.0));
    with.spacecraft.inertia = Mat3::from_rows(
        Vec3::new(0.05, 0.0, 0.002),
        Vec3::new(0.0, 0.05, 0.0),
        Vec3::new(0.002, 0.0, 0.05),
    );
    let mut without = with.clone();
    without.joint_drive = None;
    let (a, b) = (
        RwUnloading::run(&with).unwrap(),
        RwUnloading::run(&without).unwrap(),
    );
    assert_eq!(a.secular_per_orbit.value(), b.secular_per_orbit.value());
    assert_eq!(a.cyclic_amplitude.value(), b.cyclic_amplitude.value());
    let lost = a.joint_drive.unwrap().peak_momentum.value() / a.secular_per_orbit.value()
        * a.period.value();
    let (ia, ib) = (
        a.unload_interval.unwrap().value(),
        b.unload_interval.unwrap().value(),
    );
    assert!((ib - ia - lost).abs() < 1e-6 * ib, "{ib} - {ia} vs {lost}");
}
