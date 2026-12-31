//! 往復の検査の見本（部品の木・値・解除と欄・配置の Op）。

use super::{mm, quat, s, scalar};
use fune_service::dto::{
    Joint, JointLaw, JointOverride, JointOverrideSite, Op, PartField, Pose, Provenance, Quantity,
    RangeValue, Value, Vector3,
};
use serde_json::json;

pub(in super::super) fn part_ops() -> Vec<Op> {
    [tree_ops(), value_ops(), unset_and_field_ops(), place_ops()].concat()
}

fn tree_ops() -> Vec<Op> {
    vec![
        Op::CreatePart {
            id: s("RW_W"),
            group: Some(s("aocs")),
            group_under: vec![],
            catalog: Some(s("local/rw_10mNms")),
            kind: None,
            count: Some(2),
            label: Some(s("Spare RW")),
            mode_state: Some(s("off")),
        },
        Op::CreatePart {
            id: s("RW_W"),
            group: Some(s("RW")),
            group_under: vec![s("aocs")],
            catalog: None,
            kind: Some(s("reaction_wheel")),
            count: None,
            label: None,
            mode_state: None,
        },
        Op::CreatePart {
            id: s("HTR_X"),
            group: None,
            group_under: vec![],
            catalog: None,
            kind: Some(s("heater")),
            count: None,
            label: None,
            mode_state: None,
        },
        Op::RemovePart { id: s("RW_Z") },
        Op::RenamePart {
            id: s("RW_Z"),
            to: s("RW_S"),
        },
        Op::RenameGroup {
            id: s("aocs"),
            to: s("aocs"),
        },
        Op::MovePart {
            id: s("RW_Z"),
            to: Some(s("power")),
            under: vec![],
        },
        Op::MovePart {
            id: s("RW_Z"),
            to: Some(s("RW")),
            under: vec![s("aocs")],
        },
        Op::MovePart {
            id: s("RW_Z"),
            to: None,
            under: vec![],
        },
    ]
}

fn value_ops() -> Vec<Op> {
    let ranged = serde_json::from_value::<Value>(json!({ "type": "scalar",
        "data": { "value": 620.0, "min": 600.0, "max": 640.0, "unit": "g" } }))
    .unwrap();
    let from = Some(Provenance {
        source: Some(s("em_test_2026_10")),
        at: Some(s("TR-EM table 4")),
        note: Some(s("EM measurement \"v2\"")),
    });
    vec![
        Op::SetValue {
            part: s("RW_X"),
            attr: s("mass"),
            state: None,
            value: ranged,
            from,
        },
        Op::SetValue {
            part: s("RW_X"),
            attr: s("power"),
            state: Some(s("on")),
            value: scalar(1.2, "W"),
            from: None,
        },
        Op::SetValue {
            part: s("RW_X"),
            attr: s("temp_op"),
            state: None,
            value: serde_json::from_value(
                json!({ "type": "range", "data": { "min": -20.0, "max": 60.0, "unit": "degC" } }),
            )
            .unwrap(),
            from: None,
        },
        Op::SetValue {
            part: s("RW_X"),
            attr: s("size"),
            state: None,
            value: Value::Vec3(mm(100.0, 100.0, 20.0)),
            from: None,
        },
        Op::SetValue {
            part: s("PANEL_PX"),
            attr: s("material"),
            state: None,
            value: Value::Enum(s("al6061_t6")),
            from: None,
        },
        Op::SetValue {
            part: s("RW_X"),
            attr: s("heat_fraction"),
            state: None,
            value: scalar(0.8, ""),
            from: None,
        },
    ]
}

fn unset_and_field_ops() -> Vec<Op> {
    vec![
        Op::UnsetValue {
            part: s("RW_X"),
            attr: s("mass"),
            state: None,
        },
        Op::UnsetValue {
            part: s("RW_X"),
            attr: s("power"),
            state: Some(s("peak")),
        },
        Op::SetField {
            part: s("RW_X"),
            field: PartField::Label(Some(s("X-axis RW"))),
        },
        Op::SetField {
            part: s("RW_X"),
            field: PartField::Label(None),
        },
        Op::SetField {
            part: s("RW_X"),
            field: PartField::Count(3),
        },
        Op::SetField {
            part: s("RW_X"),
            field: serde_json::from_value(json!({"field":"redundancy","value":"warm"})).unwrap(),
        },
        Op::SetField {
            part: s("RW_X"),
            field: PartField::Candidates(vec!["local/a".into(), "local/b".into()]),
        },
        Op::SetField {
            part: s("RW_X"),
            field: serde_json::from_value(json!({ "field": "maturity", "value": "new" })).unwrap(),
        },
    ]
}

fn place_ops() -> Vec<Op> {
    let q = quat();
    vec![
        Op::Place {
            part: s("RW_X"),
            on: Some(s("PANEL_MZ")),
            point: Some(s("RW_SLOT_X")),
            position: Some(mm(0.0, 0.0, 12.0)),
            orientation: Some(q.clone()),
            configuration: None,
        },
        Op::Place {
            part: s("RW_X"),
            on: None,
            point: None,
            position: None,
            orientation: None,
            configuration: None,
        },
        // 形態の中の配置は取付を変えない（取付先を書かなくてよく、取付先が無いことは「根にする」ではない）
        Op::Place {
            part: s("RW_X"),
            on: None,
            point: None,
            position: Some(mm(2.6, -1.5, 0.0)),
            orientation: Some(q.clone()),
            configuration: Some(s("STOWED")),
        },
        Op::Place {
            part: s("RW_X"),
            on: Some(s("PANEL_MZ")),
            point: Some(s("RW_SLOT_X")),
            position: None,
            orientation: Some(q.clone()),
            configuration: Some(s("STOWED")),
        },
        Op::SetPort {
            part: s("RW_X"),
            port: s("PWR"),
            net: Some(s("P12V")),
        },
        Op::SetPort {
            part: s("RW_X"),
            port: s("PWR"),
            net: None,
        },
        Op::SetMountPoint {
            part: s("PANEL_MZ"),
            point: s("SLOT_9"),
            pose: Some(Pose {
                position: Some(mm(30.0, -5.0, 5.0)),
                orientation: Some(q),
            }),
        },
        Op::SetMountPoint {
            part: s("PANEL_MZ"),
            point: s("SLOT_9"),
            pose: None,
        },
        Op::SetMountLoad {
            part: "SAP_PY".into(),
            load: Some(fune_service::dto::MountLoad {
                fastener_count: Some(4),
                allowable_shear: Some(Quantity::new(80.0, "N")),
                ultimate_moment: Some(Quantity::new(2.0, "N*m")),
                ..Default::default()
            }),
        },
        Op::SetMountLoad {
            part: "SAP_PY".into(),
            load: None,
        },
        Op::SetJoint {
            part: s("SAP_PY"),
            joint: Some(Joint {
                track: Some(Vector3::unitless(1.0, 0.0, 0.0)),
                range: Some(RangeValue {
                    min: -170.5,
                    max: 170.5,
                    unit: s("deg"),
                }),
                max_rate: Some(Quantity::new(0.5, "deg/s")),
                ..Joint::new(Vector3::unitless(0.0, 1.0, 0.0), JointLaw::SunTracking)
            }),
        },
        Op::SetJoint {
            part: s("SAP_PY"),
            joint: Some(Joint {
                angle: Some(Quantity::new(30.0, "deg")),
                ..Joint::new(Vector3::unitless(0.0, 0.0, 1.0), JointLaw::Fixed)
            }),
        },
        Op::SetJoint {
            part: s("SAP_PY"),
            joint: None,
        },
        Op::SetJointOverride {
            part: s("SAP_PY"),
            site: JointOverrideSite::Mode(s("SAFE")),
            joint: Some(JointOverride {
                law: JointLaw::Fixed,
                track: None,
                angle: Some(Quantity::new(-30.0, "deg")),
            }),
        },
        Op::SetJointOverride {
            part: s("SAP_PY"),
            site: JointOverrideSite::Configuration(s("STOWED")),
            joint: Some(JointOverride {
                law: JointLaw::StationTracking,
                track: Some(Vector3::unitless(1.0, 0.0, 0.0)),
                angle: None,
            }),
        },
        Op::SetJointOverride {
            part: s("SAP_PY"),
            site: JointOverrideSite::Mode(s("SAFE")),
            joint: None,
        },
    ]
}
