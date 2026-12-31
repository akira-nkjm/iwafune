//! 関節で動く部品に載ったセンサの射影: センサを動かす関節（`pose::moving_joints`）だけが `aocs.sensor_fov` の入力に載り、
//! 関節で動かないセンサだけの設計は入力が変わらないこと。

use fune_model::Design;
use fune_model::design::{Joint, JointLaw};
use fune_model::value::{Quantity, Vector3};
use fune_projection::{Context, ProjectionError, aocs, project_json};
use sat_analysis::aocs::sensor_fov::{SensorFov, SensorFovInput, SensorFovOutput};
use sat_analysis::spec::Analysis;
use std::path::Path;

fn demo() -> Design {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root)
        .expect("the demo should load")
        .design
}

/// `axis`（部品座標）のまわりに 90° 固定の関節。
fn quarter_turn(axis: Vector3) -> Joint {
    let mut joint = Joint::new(axis, JointLaw::Fixed);
    joint.angle = Some(Quantity::new(90.0, "deg"));
    joint
}

fn input(design: &Design) -> SensorFovInput {
    let resolved = fune_model::resolve(design);
    let ctx = Context::new(design, &resolved, Some("hot_imaging")).unwrap();
    aocs::sensor_fov(&ctx).expect("no missing input")
}

fn min_limb_deg(out: &SensorFovOutput, sensor: &str) -> f64 {
    let s = out.sensors.iter().find(|s| s.id == sensor).unwrap();
    let limb = s.targets.iter().find(|t| t.target.key() == "earth_limb");
    limb.unwrap().min_angle.value().to_degrees()
}

/// デモの関節（`SAP_PY`）はセンサを動かさないので、入力に関節の欄が出ない（結果も関節の無い設計と同じ）。
#[test]
fn a_joint_that_carries_no_sensor_stays_out_of_the_input() {
    let with = input(&demo());
    assert!(with.joints.is_empty());
    let mut d = demo();
    d.parts.get_mut("SAP_PY").unwrap().joint = None;
    let json = |i: &SensorFovInput| serde_json::to_value(i).unwrap();
    assert_eq!(json(&with), json(&input(&d)));
    assert!(json(&with).get("joints").is_none());
}

/// センサ自身の関節も、センサを載せた部品の関節も、動かすセンサとともに載る。ほかのセンサは載らない。
/// `STT` の視線は機体の −Y（地心と直角。縁までの角は 90° − asin(6378.137/6928.137) = 22.98°）。機体の x 軸まわりに 90° 回すと
/// −Y → −Z で、地心（+Z）と逆を向くので、縁までの角は 180° − asin(…) = 112.98°。
#[test]
fn the_joints_of_the_sensor_and_of_its_carrier_reach_the_input() {
    let mut d = demo();
    let before = SensorFov::run(&input(&d)).unwrap();
    assert!((min_limb_deg(&before, "STT") - 22.98).abs() < 0.02);
    let resolved = fune_model::resolve(&d);
    let (_, frame) =
        fune_projection::pose::body_pose(resolved.in_configuration(None), "STT").unwrap();
    let x = frame.rotate_inverse(sat_astro::math::Vec3::X);
    d.parts.get_mut("STT").unwrap().joint = Some(quarter_turn(Vector3::unitless(x.x, x.y, x.z)));
    d.parts.get_mut("SS_PX").unwrap().mount.as_mut().unwrap().on = "SAP_PY".into();
    d.parts
        .get_mut("SS_PX")
        .unwrap()
        .mount
        .as_mut()
        .unwrap()
        .point = None;
    let input = input(&d);
    let moved: Vec<(&str, &[String])> = input
        .joints
        .iter()
        .map(|j| (j.id.as_str(), j.parts.as_slice()))
        .collect();
    assert_eq!(
        moved,
        [
            ("SAP_PY", ["SS_PX".to_owned()].as_slice()),
            ("STT", ["STT".to_owned()].as_slice()),
        ]
    );
    let after = SensorFov::run(&input).unwrap();
    assert!((min_limb_deg(&after, "STT") - 112.98).abs() < 0.02);
}

/// 向ける方向の無い太陽追尾の関節は、黙って外さず不足入力になる。
#[test]
fn a_sensor_joint_without_track_is_a_missing_input() {
    let mut d = demo();
    let axis = Vector3::unitless(0.0, 0.0, 1.0);
    d.parts.get_mut("STT").unwrap().joint = Some(Joint::new(axis, JointLaw::SunTracking));
    let resolved = fune_model::resolve(&d);
    let ctx = Context::new(&d, &resolved, Some("hot_imaging")).unwrap();
    let Err(ProjectionError::Missing(m)) = project_json("aocs.sensor_fov", &ctx) else {
        panic!("a sun_tracking joint without `track` must be a missing input");
    };
    assert!(m.into_vec().iter().any(|x| x.reason.contains("track")));
}
