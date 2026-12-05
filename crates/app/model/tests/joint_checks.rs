//! 部品の関節 `[joint]` の検査: 正しい関節は情報 `joint.scope` だけ、零の軸・`track` の欠け・軸と平行な `track`・
//! 範囲の順・範囲の外の固定角・角度でない単位は誤り、使わない欄は警告。
use fune_model::design::{Joint, JointLaw, Part};
use fune_model::value::{Quantity, RangeValue, Vector3};
use fune_model::{Design, Severity, check};

fn tracking() -> Joint {
    Joint {
        track: Some(Vector3::unitless(1.0, 0.0, 0.0)),
        ..Joint::new(Vector3::unitless(0.0, 1.0, 0.0), JointLaw::SunTracking)
    }
}

fn degrees(min: f64, max: f64) -> RangeValue {
    RangeValue {
        min,
        max,
        unit: "deg".into(),
    }
}

/// 部品 1 つに関節を付けた設計の、関節と単位の診断（コード・重さ）。
fn found(joint: Joint) -> Vec<(String, Severity)> {
    let mut design = Design::default();
    let mut part = Part::new("SAP");
    part.joint = Some(joint);
    design.parts.insert(part.id.clone(), part);
    check(&design)
        .into_iter()
        .filter(|d| d.code.starts_with("joint.") || d.code.starts_with("unit."))
        .map(|d| (d.code, d.severity))
        .collect()
}

fn has(found: &[(String, Severity)], code: &str, severity: Severity) -> bool {
    found.iter().any(|(c, s)| c == code && *s == severity)
}

fn only_scope(found: &[(String, Severity)]) -> bool {
    found.len() == 1 && has(found, "joint.scope", Severity::Info)
}

#[test]
fn a_valid_joint_gives_only_the_scope_information() {
    assert!(only_scope(&found(tracking())));
    let mut ranged = tracking();
    ranged.range = Some(degrees(-180.0, 180.0));
    assert!(only_scope(&found(ranged)));
    let fixed = Joint {
        angle: Some(Quantity::new(30.0, "deg")),
        range: Some(degrees(0.0, 90.0)),
        ..Joint::new(Vector3::unitless(0.0, 0.0, 1.0), JointLaw::Fixed)
    };
    assert!(only_scope(&found(fixed)));
}

#[test]
fn the_axis_and_the_tracked_direction_are_checked() {
    let mut j = tracking();
    j.axis = Vector3::unitless(0.0, 0.0, 0.0);
    assert!(has(&found(j), "joint.axis_zero", Severity::Error));
    let mut j = tracking();
    j.track = None;
    assert!(has(&found(j), "joint.track_missing", Severity::Error));
    let mut j = tracking();
    j.track = Some(Vector3::unitless(0.0, 3.0, 0.0));
    assert!(has(&found(j), "joint.track_parallel", Severity::Error));
    let mut j = tracking();
    j.track = Some(Vector3::unitless(0.0, 0.0, 0.0));
    assert!(has(&found(j), "joint.track_zero", Severity::Error));
    // 方向は無次元（単位を書けば誤り）
    let mut j = tracking();
    j.axis = Vector3 {
        unit: Some("mm".into()),
        ..Vector3::unitless(0.0, 1.0, 0.0)
    };
    assert!(has(&found(j), "joint.direction", Severity::Error));
}

#[test]
fn the_range_and_the_angle_are_checked() {
    let mut j = tracking();
    j.range = Some(degrees(10.0, 10.0));
    assert!(has(&found(j), "joint.range", Severity::Error));
    let mut j = tracking();
    j.range = Some(degrees(20.0, -20.0));
    assert!(has(&found(j), "joint.range", Severity::Error));
    // 4 周ちょうどは通り、それを超える幅（単位の取り違え）は誤り
    let mut j = tracking();
    j.range = Some(degrees(0.0, 1440.0));
    assert!(only_scope(&found(j)));
    let mut j = tracking();
    j.range = Some(degrees(0.0, 1441.0));
    assert!(has(&found(j), "joint.range", Severity::Error));
    let mut j = tracking();
    j.range = Some(RangeValue {
        min: 0.0,
        max: 1.0e8,
        unit: "rad".into(),
    });
    assert!(has(&found(j), "joint.range", Severity::Error));
    let mut j = tracking();
    j.range = Some(RangeValue {
        min: -1.0,
        max: 1.0,
        unit: "kg".into(),
    });
    assert!(has(&found(j), "unit.dimension", Severity::Error));
    let fixed = |angle: Quantity| Joint {
        angle: Some(angle),
        range: Some(degrees(-90.0, 90.0)),
        ..Joint::new(Vector3::unitless(0.0, 0.0, 1.0), JointLaw::Fixed)
    };
    assert!(has(
        &found(fixed(Quantity::new(120.0, "deg"))),
        "joint.angle_range",
        Severity::Error
    ));
    // 角度の単位の取り違えは単位の誤り（rad の 1.0 は範囲の中）
    assert!(only_scope(&found(fixed(Quantity::new(1.0, "rad")))));
    assert!(has(
        &found(fixed(Quantity::new(1.0, "m"))),
        "unit.dimension",
        Severity::Error
    ));
}

#[test]
fn keys_the_law_does_not_use_are_warnings() {
    let mut j = tracking();
    j.angle = Some(Quantity::new(10.0, "deg"));
    assert!(has(&found(j), "joint.unused", Severity::Warning));
    let mut j = Joint::new(Vector3::unitless(0.0, 0.0, 1.0), JointLaw::Fixed);
    j.track = Some(Vector3::unitless(1.0, 0.0, 0.0));
    assert!(has(&found(j), "joint.unused", Severity::Warning));
}
