//! 部品の関節 `[joint]` の検査: 正しい関節は情報 `joint.scope` だけ、零の軸・`track` の欠け・軸と平行な `track`・
//! 範囲の順・範囲の外の固定角・角度でない単位は誤り、使わない欄は警告。
use fune_model::design::{Configuration, Joint, JointLaw, JointOverride, Mode, Part};
use fune_model::id::Id;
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
fn the_drive_rate_limit_is_checked() {
    let with = |value: f64, unit: &str| {
        found(Joint {
            max_rate: Some(Quantity::new(value, unit)),
            ..tracking()
        })
    };
    assert!(only_scope(&with(0.5, "deg/s")));
    for value in [0.0, -1.0, f64::INFINITY] {
        assert!(has(
            &with(value, "deg/s"),
            "joint.max_rate",
            Severity::Error
        ));
    }
    assert!(has(&with(1.0, "deg"), "unit.dimension", Severity::Error));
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

/// `SAP`（追尾、±90°）と関節の無い `BOX` を持つ設計の、モード `SAFE` と形態 `STOWED` に同じ上書きを書いたときの、情報でない診断。
fn found_overrides(part: &str, over: JointOverride) -> Vec<(String, Severity, String)> {
    let mut design = Design::default();
    let mut sap = Part::new("SAP");
    sap.joint = Some(Joint {
        range: Some(degrees(-90.0, 90.0)),
        ..tracking()
    });
    for p in [sap, Part::new("BOX")] {
        design.parts.insert(p.id.clone(), p);
    }
    let mut mode = Mode {
        id: Id::new("SAFE"),
        ..Mode::default()
    };
    mode.joint.insert(Id::new(part), over.clone());
    design.modes.insert(mode.id.clone(), mode);
    let mut stowed = Configuration {
        id: Id::new("STOWED"),
        ..Configuration::default()
    };
    stowed.joint.insert(Id::new(part), over);
    design.configurations.insert(stowed.id.clone(), stowed);
    check(&design)
        .into_iter()
        .filter(|d| d.severity != Severity::Info)
        .filter(|d| {
            ["joint.", "unit.", "ref."]
                .iter()
                .any(|p| d.code.starts_with(p))
        })
        .map(|d| (d.code, d.severity, format!("{:?}", d.target)))
        .collect()
}

/// 上書きも部品の則と同じ検査を通る（範囲と軸は部品のもの）。誤りは書いた場所ごとに 1 つずつ、そのモードと形態を指す。
#[test]
fn overrides_are_checked_against_the_joint_of_the_part() {
    let fixed = |deg: f64, unit: &str| JointOverride {
        law: JointLaw::Fixed,
        track: None,
        angle: Some(Quantity::new(deg, unit)),
    };
    let track = |v: Option<Vector3>| JointOverride {
        law: JointLaw::SunTracking,
        track: v,
        angle: None,
    };
    let ok = track(Some(Vector3::unitless(-1.0, 0.0, 0.0)));
    assert!(found_overrides("SAP", ok).is_empty());
    assert!(found_overrides("SAP", fixed(90.0, "deg")).is_empty());
    let parallel = Some(Vector3::unitless(0.0, 1.0, 0.0));
    for (part, over, code) in [
        ("SAP", fixed(91.0, "deg"), "joint.angle_range"),
        ("SAP", fixed(1.0, "kg"), "unit.dimension"),
        ("SAP", track(None), "joint.track_missing"),
        ("SAP", track(parallel), "joint.track_parallel"),
        ("BOX", fixed(0.0, "deg"), "joint.override"),
        ("NOPE", fixed(0.0, "deg"), "ref.part"),
    ] {
        let found = found_overrides(part, over);
        assert_eq!(found.len(), 2, "{part}: {found:?}");
        assert!(
            found
                .iter()
                .all(|(c, s, _)| c == code && *s == Severity::Error),
            "{found:?}"
        );
        for place in ["SAFE", "STOWED"] {
            assert!(found.iter().any(|f| f.2.contains(place)), "{found:?}");
        }
    }
}

/// 地上局を追う則は太陽を追う則と同じ検査を通り、地上局の無い設計では警告になる。
#[test]
fn a_station_tracking_joint_needs_a_track_and_a_station() {
    let mut joint = tracking();
    joint.law = JointLaw::StationTracking;
    let result = found(joint.clone());
    assert!(has(&result, "joint.station_missing", Severity::Warning));
    assert_eq!(result.len(), 2, "{result:?}");
    joint.angle = Some(Quantity::new(10.0, "deg"));
    assert!(has(
        &found(joint.clone()),
        "joint.unused",
        Severity::Warning
    ));
    joint.track = None;
    assert!(has(&found(joint), "joint.track_missing", Severity::Error));
}
