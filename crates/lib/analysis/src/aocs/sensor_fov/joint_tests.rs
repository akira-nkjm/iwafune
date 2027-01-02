//! 関節で動くセンサの視線。角度は手計算（ナディア指向 +Z = 地心、+X = 速度方向、軌道面の法線は ±Y）と比べる。

use super::*;
use crate::joint::{SolarJointLaw, SolarJointRange};
use crate::power::testkit::{leo_timeline, nadir_pointing_z};
use std::f64::consts::FRAC_PI_2;

fn sensor(id: &str, boresight: Vec3) -> SensorFovSensor {
    SensorFovSensor {
        id: id.to_owned(),
        boresight,
        fov_half_angle: None,
        exclusion_sun: Some(Qty::from_raw(0.5)),
        exclusion_earth: Some(Qty::from_raw(0.3)),
        exclusion_moon: Some(Qty::from_raw(0.2)),
        max_intrusion_fraction: None,
        max_intrusion_by_target: Vec::new(),
    }
}

fn joint(id: &str, axis: Vec3, law: SolarJointLaw, parts: &[&str]) -> ThermalJoint {
    ThermalJoint {
        id: id.to_owned(),
        parent: None,
        pivot: Vec3::new(0.3, 0.0, 0.0),
        axis,
        law,
        range: None,
        max_rate: None,
        parts: parts.iter().map(|p| (*p).to_owned()).collect(),
    }
}

fn fixed(angle: f64) -> SolarJointLaw {
    SolarJointLaw::Fixed {
        angle: Qty::from_raw(angle),
    }
}

fn run(sensors: Vec<SensorFovSensor>, joints: Vec<ThermalJoint>) -> SensorFovOutput {
    SensorFov::run(&SensorFovInput {
        timeline: leo_timeline(nadir_pointing_z(), 1.0, 60.0),
        sensors,
        joints,
    })
    .unwrap()
}

fn angles<'a>(out: &'a SensorFovOutput, key: &str) -> &'a [f64] {
    let channel = out.series.channels.iter().find(|c| c.key == key);
    &channel.unwrap().values
}

fn assert_same(a: &[f64], b: &[f64]) {
    assert_eq!(a.len(), b.len());
    assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9));
}

/// 視線 +Z を x 軸まわりに +90° 回すと −Y（右手系: Z → −Y）。どの天体との角も、−Y に書いたセンサと同じ。
/// 関節の無い同じ視線のセンサは、関節のある入力でも関節の無い入力と同じ値のまま。
#[test]
fn a_fixed_joint_turns_only_the_sensor_it_carries() {
    let sensors = || {
        vec![
            sensor("MOVED", Vec3::Z),
            sensor("STILL", Vec3::Z),
            sensor("MY", -Vec3::Y),
        ]
    };
    let out = run(
        sensors(),
        vec![joint("ARM", Vec3::X, fixed(FRAC_PI_2), &["MOVED"])],
    );
    let written = run(sensors(), Vec::new());
    for body in ["sun", "earth_limb", "moon"] {
        let of = |id: &str| format!("{id}:{body}");
        assert_same(angles(&out, &of("MOVED")), angles(&out, &of("MY")));
        assert_eq!(
            angles(&out, &of("STILL")),
            angles(&written, &of("STILL")),
            "{body}"
        );
    }
    // 視線が地球の円盤の中（侵入 100 %）から、地心と直角（縁まで 22° = 0.38 rad、禁止角 0.3 rad）へ移って外へ出る
    let earth = |o: &SensorFovOutput| o.sensors[0].targets[1].intrusion_fraction.value();
    assert_eq!((earth(&written), earth(&out)), (1.0, 0.0));
    let check = out.checks.iter().find(|c| c.key == "joint_pose").unwrap();
    assert_eq!(
        check.message,
        "The boresight of MOVED follows the joint angle on ARM at each sample"
    );
    assert!(written.checks.iter().all(|c| c.key != "joint_pose"));
}

/// y 軸まわりの太陽追尾で +X を太陽に向けると、太陽は「回した +X」と y の張る面にあるので、それと直角の「回した +Z」との角は
/// いつも 90°。書かれた姿勢のまま（+Z = 地心）なら、角は 1 周で大きく変わる。
#[test]
fn a_sun_tracking_joint_turns_the_boresight_at_each_sample() {
    let tracking = SolarJointLaw::SunTracking { track: Vec3::X };
    let out = run(
        vec![sensor("MOVED", Vec3::Z), sensor("STILL", Vec3::Z)],
        vec![joint("DRIVE", Vec3::Y, tracking.clone(), &["MOVED"])],
    );
    assert!(
        angles(&out, "MOVED:sun")
            .iter()
            .all(|a| (a - FRAC_PI_2).abs() < 1e-9)
    );
    let still = angles(&out, "STILL:sun");
    let spread = still.iter().copied().fold(f64::MIN, f64::max)
        - still.iter().copied().fold(f64::MAX, f64::min);
    assert!(spread > 2.0);
    // 可動範囲 ±0.1 rad では、視線は書かれた向きから 0.1 rad より離れない
    let mut limited = joint("DRIVE", Vec3::Y, tracking, &["MOVED"]);
    limited.range = Some(SolarJointRange {
        min: Qty::from_raw(-0.1),
        max: Qty::from_raw(0.1),
    });
    let out = run(
        vec![sensor("MOVED", Vec3::Z), sensor("STILL", Vec3::Z)],
        vec![limited],
    );
    let limb = |id: &str| angles(&out, &format!("{id}:earth_limb")).to_vec();
    let moved: Vec<f64> = limb("MOVED")
        .iter()
        .zip(limb("STILL"))
        .map(|(m, s)| m - s)
        .collect();
    // 書かれた視線は地心そのものなので、離れた角がそのまま差になる。追尾はほとんどの時刻で範囲の端に当たる
    assert!(moved.iter().all(|d| (-1e-9..=0.1 + 1e-9).contains(d)));
    assert!(moved.iter().any(|d| (d - 0.1).abs() < 1e-9));
}

/// 親（x 軸まわり 90°）に載った子（z 軸まわり 90°）の視線 +X: 子で X → Y、親で Y → Z。
#[test]
fn chained_joints_compose_from_parent_to_child() {
    let mut child = joint("CHILD", Vec3::Z, fixed(FRAC_PI_2), &["MOVED"]);
    child.parent = Some("BASE".to_owned());
    let out = run(
        vec![sensor("MOVED", Vec3::X), sensor("PZ", Vec3::Z)],
        vec![child, joint("BASE", Vec3::X, fixed(FRAC_PI_2), &[])],
    );
    assert_same(angles(&out, "MOVED:sun"), angles(&out, "PZ:sun"));
    assert_same(
        angles(&out, "MOVED:earth_limb"),
        angles(&out, "PZ:earth_limb"),
    );
}

/// 関節の入力の誤りは、熱ではなくセンサの関節として伝える。
#[test]
fn a_bad_joint_is_named_as_a_sensor_joint() {
    let input = SensorFovInput {
        timeline: leo_timeline(nadir_pointing_z(), 0.1, 60.0),
        sensors: vec![sensor("S", Vec3::Z)],
        joints: vec![joint("ARM", Vec3::ZERO, fixed(0.0), &["S"])],
    };
    let error = SensorFov::run(&input).unwrap_err().to_string();
    assert!(
        error.contains("Sensor joint ARM axis is a zero vector"),
        "{error}"
    );
}
