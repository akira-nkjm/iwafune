//! 手計算との比較。軌道面に垂直な軸の関節は、ナディア指向の機体の上で 1 周に 1 回転して太陽を追う（太陽は慣性系で止まっている）。

use super::*;
use crate::joint::{SolarJointLaw, SolarJointRange};
use crate::modes::StateAssignment;
use crate::power::testkit::{leo, leo_timeline, nadir_pointing_z, sun_pointing_z};
use crate::spec::Verdict;
use sat_astro::math::Vec3;

const STEP_S: f64 = 30.0;

fn joint() -> ThermalJoint {
    ThermalJoint {
        id: "SADA".to_owned(),
        parent: None,
        pivot: Vec3::ZERO,
        axis: Vec3::Y,
        law: SolarJointLaw::SunTracking { track: Vec3::X },
        range: None,
        max_rate: None,
        parts: vec!["SADA".to_owned()],
    }
}

fn mode(id: &str, state: &str, duty: &[(&str, f64)]) -> ModeDef {
    ModeDef {
        id: id.to_owned(),
        label: id.to_owned(),
        assignments: vec![assignment(state, duty)],
        eclipse: Vec::new(),
    }
}

fn assignment(state: &str, duty: &[(&str, f64)]) -> StateAssignment {
    StateAssignment {
        part: "SADA".to_owned(),
        state: state.to_owned(),
        active: None,
        spare_state: None,
        duty: duty.iter().map(|(s, f)| ((*s).to_owned(), *f)).collect(),
    }
}

fn case(mode: &str) -> JointDriveCase {
    JointDriveCase {
        mode: mode.to_owned(),
        timeline: leo_timeline(nadir_pointing_z(), 1.0, STEP_S),
        joint_laws: JointLaws::new(),
    }
}

/// 駆動中 4 W の駆動機構。`max_rate` は軌道の平均運動の 2 倍（要る時間の割合は 0.5）。
fn input() -> JointDriveInput {
    let mean_motion = TAU / leo().period_s();
    JointDriveInput {
        joints: vec![ThermalJoint {
            max_rate: Some(Qty::from_raw(2.0 * mean_motion)),
            ..joint()
        }],
        drives: vec![JointDrivePart {
            id: "SADA".to_owned(),
            power: Some(StateValues {
                default: None,
                by_state: BTreeMap::from([(DRIVING_STATE.to_owned(), Qty::from_raw(4.0))]),
            }),
            rated_revolutions: None,
        }],
        cases: vec![case("NADIR")],
        modes: vec![mode("NADIR", "hold", &[(DRIVING_STATE, 0.6)])],
        base_mode: None,
        mission_duration: None,
    }
}

fn check<'a>(out: &'a JointDriveOutput, key: &str) -> &'a Check {
    out.checks.iter().find(|c| c.key == key).unwrap()
}

fn per_orbit(out: &JointDriveOutput, row: usize) -> f64 {
    out.by_mode[row].revolutions_per_day.value() * leo().period_s() / SECONDS_PER_DAY
}

#[test]
fn a_nadir_pointing_body_turns_the_joint_once_per_orbit() {
    let out = JointDrive::run(&input()).unwrap();
    let turns = per_orbit(&out, 0);
    // 換算はケプラー周期。J2 の摂動で緯度引数の進みはそれより約 0.13 % 遅い
    assert!((turns - 1.0).abs() < 2e-3, "{turns}");
    let row = &out.by_mode[0];
    assert!((row.drive_time_needed.unwrap().value() - 0.5).abs() < 1e-3);
    assert!((row.drive_time_written.unwrap().value() - 0.6).abs() < 1e-12);
    // 4 W × 0.6
    assert!((row.mean_drive_power.unwrap().value() - 2.4).abs() < 1e-12);
    assert_eq!(check(&out, "joint_drive_time:SADA").verdict, Verdict::Ok);
}

/// ±90° の範囲では、半周だけ太陽を追って端で止まり、反対の端へ半周戻る。行きと戻りで 1 周に 1 回転。
#[test]
fn the_return_through_the_range_is_counted() {
    let mut i = input();
    i.joints[0].max_rate = None;
    i.joints[0].range = Some(SolarJointRange {
        min: Qty::from_raw(-TAU / 4.0),
        max: Qty::from_raw(TAU / 4.0),
    });
    let out = JointDrive::run(&i).unwrap();
    assert!(
        (per_orbit(&out, 0) - 1.0).abs() < 1e-2,
        "{}",
        per_orbit(&out, 0)
    );
    // 上限が無ければ、要る時間は分からない
    assert!(out.by_mode[0].drive_time_needed.is_none());
    let time = check(&out, "joint_drive_time:SADA");
    assert_eq!(time.verdict, Verdict::Ok);
    assert!(time.message.contains("max_rate"), "{}", time.message);
}

#[test]
fn too_little_written_drive_time_is_a_warning() {
    let mut i = input();
    i.modes = vec![mode("NADIR", "hold", &[(DRIVING_STATE, 0.4)])];
    let out = JointDrive::run(&i).unwrap();
    let time = check(&out, "joint_drive_time:SADA");
    assert_eq!(time.verdict, Verdict::Warning);
    assert!(
        time.message.contains("NADIR (written 40"),
        "{}",
        time.message
    );

    // 状態の割り当てが無いモードも、上限が無くても、駆動の時間が 0 なら足りない
    i.modes[0].assignments.clear();
    i.joints[0].max_rate = None;
    let out = JointDrive::run(&i).unwrap();
    assert!(out.by_mode[0].drive_time_written.is_none());
    assert_eq!(
        check(&out, "joint_drive_time:SADA").verdict,
        Verdict::Warning
    );

    // 駆動の消費電力が無ければ、数えていないことだけを知らせる
    i.drives.clear();
    let out = JointDrive::run(&i).unwrap();
    let time = check(&out, "joint_drive_time:SADA");
    assert_eq!(time.verdict, Verdict::Ok);
    assert!(time.message.contains("not counted"), "{}", time.message);
}

/// 蝕の間だけ止めると書いたモードでは、日照の割合の分だけが駆動の時間になる。
#[test]
fn the_eclipse_override_is_weighted_by_the_eclipse_fraction() {
    let mut i = input();
    i.modes = vec![mode("NADIR", DRIVING_STATE, &[])];
    i.modes[0].eclipse = vec![assignment("hold", &[])];
    let out = JointDrive::run(&i).unwrap();
    // 高度 500 km・β ≈ −11° の円柱影の蝕は 1 周の約 37 %
    let written = out.by_mode[0].drive_time_written.unwrap().value();
    assert!((0.60..0.66).contains(&written), "{written}");
}

#[test]
fn the_mission_turns_are_judged_against_the_rating() {
    let mut i = input();
    let orbits = 1000.0;
    i.mission_duration = Some(Qty::from_raw(leo().period_s() * orbits));
    i.drives[0].rated_revolutions = Some(Qty::from_raw(2.0 * orbits));
    let out = JointDrive::run(&i).unwrap();
    let life = &out.joints[0];
    assert!((life.mission_revolutions.unwrap().value() - orbits).abs() < 2.0);
    assert!((life.revolutions_margin.unwrap().value() - 1.0).abs() < 5e-3);
    let verdict = |rated: f64, i: &JointDriveInput| {
        let mut i = i.clone();
        i.drives[0].rated_revolutions = Some(Qty::from_raw(rated));
        check(&JointDrive::run(&i).unwrap(), "joint_life:SADA").verdict
    };
    assert_eq!(verdict(2.0 * orbits, &i), Verdict::Ok);
    assert_eq!(verdict(1.1 * orbits, &i), Verdict::Warning);
    assert_eq!(verdict(0.9 * orbits, &i), Verdict::Violation);
    // 期間が無ければ、比べていないことを知らせる
    i.mission_duration = None;
    assert_eq!(verdict(2.0 * orbits, &i), Verdict::Warning);
}

/// 基本のモードがあればそのモードで、無ければ最もよく回るモードで、期間のすべてを過ごすとする。
#[test]
fn the_base_mode_sets_the_mission_turns() {
    let mut i = input();
    i.modes.insert(0, mode("PARKED", "off", &[]));
    let mut parked = case("PARKED");
    let fixed = SolarJointLaw::Fixed {
        angle: Qty::from_raw(0.0),
    };
    parked.joint_laws.insert("SADA".to_owned(), fixed);
    i.cases.insert(0, parked);
    let out = JointDrive::run(&i).unwrap();
    assert_eq!(out.joints[0].mode, "NADIR");
    let still = &out.by_mode[0];
    assert_eq!(still.revolutions_per_day.value(), 0.0);
    assert_eq!(still.drive_time_needed.unwrap().value(), 0.0);
    // 止まっているモードは、駆動の時間が 0 でも足りる
    assert_eq!(check(&out, "joint_drive_time:SADA").verdict, Verdict::Ok);

    i.base_mode = Some("PARKED".to_owned());
    let out = JointDrive::run(&i).unwrap();
    assert_eq!(out.joints[0].mode, "PARKED");
    assert_eq!(out.joints[0].revolutions_per_day.value(), 0.0);
}

/// 太陽を向いた機体の関節は回らない（角度の丸めを回転に数えない）。
#[test]
fn a_sun_pointing_body_leaves_the_joint_still() {
    let mut i = input();
    i.cases[0].timeline = leo_timeline(sun_pointing_z(), 1.0, STEP_S);
    i.modes[0].assignments.clear();
    let out = JointDrive::run(&i).unwrap();
    assert_eq!(out.by_mode[0].revolutions_per_day.value(), 0.0);
    assert_eq!(check(&out, "joint_drive_time:SADA").verdict, Verdict::Ok);
}

#[test]
fn a_joint_that_never_tracks_is_left_out() {
    let mut i = input();
    i.joints[0].law = SolarJointLaw::Fixed {
        angle: Qty::from_raw(0.0),
    };
    let out = JointDrive::run(&i).unwrap();
    assert!(out.joints.is_empty() && out.by_mode.is_empty() && out.checks.is_empty());
}

#[test]
fn invalid_inputs_are_errors() {
    let mut i = input();
    i.drives[0].id = "OTHER".to_owned();
    assert!(JointDrive::run(&i).is_err());
    let mut i = input();
    i.drives[0].rated_revolutions = Some(Qty::from_raw(0.0));
    assert!(JointDrive::run(&i).is_err());
    let mut i = input();
    i.mission_duration = Some(Qty::from_raw(-1.0));
    assert!(JointDrive::run(&i).is_err());
    let mut i = input();
    i.modes.clear();
    assert!(JointDrive::run(&i).is_err());
}
