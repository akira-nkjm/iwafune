//! モードの結果を、同じ姿勢則を選ぶ通常解析と比較する。
use super::*;
use crate::dto::{AnalysisRunStatus, SetText};
use fune_model::role::{Role, STATE_OFF};
use sat_analysis::aocs::{RwUnloading, SensorFov, UnloadTime};
use sat_analysis::catalog::run_typed;
use sat_analysis::spec::Verdict;

fn demo() -> Workspace {
    Workspace::open(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"),
    )
    .unwrap()
}

#[test]
fn every_mode_matches_the_same_law_as_case_attitude() {
    let s = demo().snapshot().unwrap();
    let default = s.design.cases["hot_imaging"].clone();
    let cards = system_modes_of(&s, sat_analysis::spec::System::Aocs).unwrap();
    let mut momenta = Vec::new();
    for card in cards.modes {
        let mut case = default.clone();
        case.mode = Some(card.id.clone().into());
        let mut ctx = fune_projection::Context::bare(&s.design, &s.resolved);
        ctx.case = Some(&case);
        let rw =
            run_typed::<RwUnloading>(&fune_projection::aocs::rw_unloading(&ctx).unwrap()).unwrap();
        let fov =
            run_typed::<SensorFov>(&fune_projection::aocs::sensor_fov(&ctx).unwrap()).unwrap();
        let unload =
            run_typed::<UnloadTime>(&fune_projection::aocs::unload_time(&ctx).unwrap()).unwrap();
        let view = card.aocs.unwrap();
        assert_eq!(view.rw.status, AnalysisRunStatus::Ok);
        assert_eq!(
            view.momentum_per_orbit.unwrap().si,
            rw.secular_per_orbit.value()
        );
        assert_eq!(view.unloads_per_day.map(|q| q.si), rw.unloads_per_day);
        assert_eq!(
            view.unload_times
                .iter()
                .map(|u| (u.means, u.time.si))
                .collect::<Vec<_>>(),
            [(
                crate::dto::AocsUnloadMeans::Mtq,
                unload.mtq.unwrap().time.value()
            )]
        );
        assert_eq!(
            view.sensor_fov.verdict,
            Verdict::worst(fov.checks.iter().map(|c| c.verdict))
        );
        momenta.push(rw.secular_per_orbit.value());
    }
    assert!(momenta.windows(2).any(|w| w[0] != w[1]));
}

#[test]
fn default_projection_is_identical_to_explicit_default_mode() {
    let s = demo().snapshot().unwrap();
    let ctx = fune_projection::Context::new(&s.design, &s.resolved, Some("hot_imaging")).unwrap();
    let mode = fune_projection::timeline::case_mode_id(&ctx);
    assert_eq!(
        serde_json::to_value(fune_projection::aocs::rw_unloading(&ctx).unwrap()).unwrap(),
        serde_json::to_value(
            fune_projection::aocs::rw_unloading_for_mode(&ctx, mode.as_deref()).unwrap()
        )
        .unwrap()
    );
    assert_eq!(
        serde_json::to_value(fune_projection::aocs::sensor_fov(&ctx).unwrap()).unwrap(),
        serde_json::to_value(
            fune_projection::aocs::sensor_fov_for_mode(&ctx, mode.as_deref()).unwrap()
        )
        .unwrap()
    );
}

#[test]
fn cards_keep_missing_law_details() {
    let mut s = demo().snapshot().unwrap();
    s.design.analysis.aocs.as_mut().unwrap().law.remove("SAFE");
    let view = aocs::mode_view(&s, "SAFE").unwrap();
    assert!(view.attitude.law.is_none());
    assert_eq!(view.rw.status, AnalysisRunStatus::MissingInputs);
    assert_eq!(view.sensor_fov.status, AnalysisRunStatus::MissingInputs);
    assert!(view.momentum_per_orbit.is_none());
    assert!(view.sensor_fov.verdict.is_none());
    assert!(!view.devices.is_empty());
    assert!(
        view.rw
            .missing
            .iter()
            .any(|m| m.path == "analysis.aocs.law.SAFE")
    );
}

#[test]
fn a_failed_analysis_fails_the_view_and_keeps_its_error() {
    let mut s = demo().snapshot().unwrap();
    s.design
        .analysis
        .aocs
        .as_mut()
        .unwrap()
        .usable_momentum_fraction = Some(2.0);
    let cards = system_modes_of(&s, sat_analysis::spec::System::Aocs).unwrap();
    let view = cards
        .modes
        .iter()
        .find(|m| m.id == "NOMINAL")
        .unwrap()
        .aocs
        .as_ref()
        .unwrap();
    assert_eq!(view.rw.status, AnalysisRunStatus::Failed);
    assert!(view.rw.error.is_some());
    assert!(view.momentum_per_orbit.is_none());
    assert_eq!(view.sensor_fov.status, AnalysisRunStatus::Ok);
    assert!(view.rw.verdict.is_none());
    assert!(fails(&cards));
}

#[test]
fn counted_devices_include_duty_cold_spares_off_and_unassigned() {
    let mut s = demo().snapshot().unwrap();
    let part = s.design.parts.get_mut("RW_X").unwrap();
    part.count = 3;
    part.redundancy = fune_model::design::Redundancy::Cold;
    let assignment = s
        .design
        .modes
        .get_mut("NOMINAL")
        .unwrap()
        .states
        .get_mut("RW_X")
        .unwrap();
    assignment.state = "on".into();
    assignment.active = Some(2);
    assignment.duty = [("peak".into(), 0.25)].into();
    let s = Snapshot::of(s.design, Default::default());
    let view = aocs::mode_view(&s, "NOMINAL").unwrap();
    let group = view
        .devices
        .iter()
        .find(|g| g.role == Some(Role::ReactionWheel))
        .unwrap();
    let wheel = group.devices.iter().find(|d| d.part == "RW_X").unwrap();
    assert_eq!(wheel.active, Some(true));
    assert!(
        wheel
            .states
            .iter()
            .any(|s| s.state == "peak" && s.count == 2 && s.fraction.si == 0.25)
    );
    assert!(
        wheel
            .states
            .iter()
            .any(|s| s.state == STATE_OFF && s.count == 1 && s.fraction.si == 1.0)
    );
    // RW_Y と RW_Z の各 1 台 + RW_X の稼働 2 台（予備 1 台は含めない）。
    assert_eq!((group.active_count, group.total_count), (4, 5));
}

/// 軌道条件は共有しても、アンロード時間は各モードの機器構成で評価する（既定ケースのモードの結果を全モードに写さない）。
/// 大容量のホイールを NOMINAL では使わず（`active = 0`）、SAFE では使えば、SAFE の時間は直接 SAFE を解析した結果と一致し、NOMINAL より長い。
#[test]
fn unload_time_follows_the_devices_of_each_mode() {
    let mut s = demo().snapshot().unwrap();
    let mut big = s.design.parts.get("RW_X").unwrap().clone();
    big.id = "RW_BIG".into();
    big.count = 2;
    big.redundancy = fune_model::design::Redundancy::Cold;
    big.attr.insert(
        "max_momentum".into(),
        fune_model::value::Authored::bare(fune_model::value::Value::Scalar(
            fune_model::value::Scalar::new(10.0, "N*m*s"),
        )),
    );
    s.design.parts.insert("RW_BIG".into(), big);
    let mut idle = fune_model::design::StateAssign::new(STATE_OFF);
    idle.active = Some(0);
    s.design
        .modes
        .get_mut("NOMINAL")
        .unwrap()
        .states
        .insert("RW_BIG".into(), idle);
    let s = Snapshot::of(s.design, Default::default());
    let mtq = |view: &crate::dto::AocsModeView| {
        view.unload_times
            .iter()
            .find(|t| t.means == crate::dto::AocsUnloadMeans::Mtq)
            .map(|t| t.time.si)
            .unwrap()
    };
    let nominal = mtq(&aocs::mode_view(&s, "NOMINAL").unwrap());
    let safe = mtq(&aocs::mode_view(&s, "SAFE").unwrap());
    assert!(safe > nominal, "{safe} {nominal}");
    // 直接 SAFE を解析した結果と一致する
    let ctx = aocs::case_context(&s).unwrap();
    let direct = run_typed::<UnloadTime>(
        &fune_projection::aocs::unload_time_for_mode(&ctx, Some("SAFE")).unwrap(),
    )
    .unwrap();
    assert_eq!(safe, direct.mtq.unwrap().time.value());
}

#[test]
fn unassigned_devices_are_unknown() {
    let mut design = demo().snapshot().unwrap().design;
    design
        .modes
        .get_mut("NOMINAL")
        .unwrap()
        .states
        .remove("RW_X");
    let s = Snapshot::of(design, Default::default());
    let view = aocs::mode_view(&s, "NOMINAL").unwrap();
    assert_eq!(
        view.devices
            .iter()
            .find(|g| g.role == Some(Role::ReactionWheel))
            .unwrap()
            .devices
            .iter()
            .find(|d| d.part == "RW_X")
            .unwrap()
            .active,
        None
    );
}

#[test]
fn all_attitude_fields_round_trip_through_the_existing_set_text_entry() {
    let ws = demo();
    let s = ws.snapshot().unwrap();
    for mode in s.design.ordered_modes() {
        let view = aocs::mode_view(&s, mode.id.as_str()).unwrap();
        for field in view.attitude.fields {
            let op = crate::edit::set_op(
                &ws,
                &SetText {
                    path: field.path,
                    value: field.text,
                    ..Default::default()
                },
            )
            .unwrap();
            let updated = crate::preview::snapshot_with(&ws, &[op]).unwrap();
            let next = aocs::mode_view(&updated, mode.id.as_str()).unwrap();
            assert_eq!(
                serde_json::to_value(view.attitude.axes.clone()).unwrap(),
                serde_json::to_value(next.attitude.axes).unwrap()
            );
        }
    }
}

#[test]
fn editing_law_axes_and_inertial_orientation_recomputes_the_card() {
    let ws = demo();
    let mut ops = Vec::new();
    for (field, value) in [
        ("law", "nadir_pointing"),
        ("axis", "0 1 0"),
        ("along_track", "1 0 0"),
    ] {
        ops.push(
            crate::edit::set_op(
                &ws,
                &SetText {
                    path: format!("analysis.aocs.law.SAFE.{field}"),
                    value: value.into(),
                    ops: ops.clone(),
                    ..Default::default()
                },
            )
            .unwrap(),
        );
    }
    let s = crate::preview::snapshot_with(&ws, &ops).unwrap();
    let view = aocs::mode_view(&s, "SAFE").unwrap();
    assert_eq!(
        view.attitude.axes[0].body,
        format!("[0, {}, 0]", crate::units::number_text(1.0))
    );
    assert_eq!(view.attitude.axes[0].target_en, "Nadir");
    assert_eq!(view.rw.status, AnalysisRunStatus::Ok);
    for (field, value) in [("law", "inertial"), ("orientation", "0 1 0 0")] {
        ops.push(
            crate::edit::set_op(
                &ws,
                &SetText {
                    path: format!("analysis.aocs.law.SAFE.{field}"),
                    value: value.into(),
                    ops: ops.clone(),
                    ..Default::default()
                },
            )
            .unwrap(),
        );
    }
    let s = crate::preview::snapshot_with(&ws, &ops).unwrap();
    let view = aocs::mode_view(&s, "SAFE").unwrap();
    assert_eq!(
        view.attitude.axes[0].target_en,
        format!("ECI [0, 0, {}]", crate::units::number_text(-1.0))
    );
    assert_eq!(view.rw.status, AnalysisRunStatus::Ok);
    // プレビューは保存済みの姿勢則を変えない。
    assert_eq!(
        ws.snapshot().unwrap().design.analysis.aocs.unwrap().law["SAFE"].law,
        fune_model::design::AttitudeLawKind::SunPointing
    );
}

/// SAFE の姿勢則を `(欄, 値)` の列で書き換えたプレビューのカード。
fn edited_card(edits: &[(&str, &str)]) -> crate::dto::AocsModeView {
    let ws = demo();
    let mut ops = Vec::new();
    for (field, value) in edits {
        ops.push(
            crate::edit::set_op(
                &ws,
                &SetText {
                    path: format!("analysis.aocs.law.SAFE.{field}"),
                    value: (*value).into(),
                    ops: ops.clone(),
                    ..Default::default()
                },
            )
            .unwrap(),
        );
    }
    let s = crate::preview::snapshot_with(&ws, &ops).unwrap();
    aocs::mode_view(&s, "SAFE").unwrap()
}

#[test]
fn body_pointing_card_carries_the_target_and_reference_labels_in_both_languages() {
    let view = edited_card(&[
        ("law", "body_pointing"),
        ("target", "moon"),
        ("secondary_reference", "body"),
        ("secondary_target", "earth"),
    ]);
    let names: Vec<&str> = view
        .attitude
        .fields
        .iter()
        .map(|f| f.field.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "law",
            "target",
            "axis",
            "secondary",
            "secondary_reference",
            "secondary_target"
        ]
    );
    let axes: Vec<(&str, &str)> = view
        .attitude
        .axes
        .iter()
        .map(|a| (a.target.as_str(), a.target_en.as_str()))
        .collect();
    assert_eq!(axes, [("月", "Moon"), ("地球", "Earth")]);
    assert_eq!(view.rw.status, AnalysisRunStatus::Ok);
}

#[test]
fn reference_defaults_are_shown_as_the_effective_kind() {
    let sun = edited_card(&[]);
    let text = |view: &crate::dto::AocsModeView| {
        view.attitude
            .fields
            .iter()
            .find(|f| f.field == "secondary_reference")
            .map(|f| f.text.clone())
    };
    assert_eq!(text(&sun).as_deref(), Some("orbit_normal"));
    assert_eq!(sun.attitude.axes[1].target_en, "Orbit normal");
    let nadir = edited_card(&[("law", "nadir_pointing")]);
    assert_eq!(text(&nadir).as_deref(), Some("velocity"));
    assert_eq!(nadir.attitude.axes[1].target_en, "Along track");
}

#[test]
fn body_pointing_without_a_target_is_a_missing_input_that_the_editor_can_fix() {
    let view = edited_card(&[("law", "body_pointing")]);
    assert!(view.attitude.axes.is_empty());
    let target = view
        .attitude
        .fields
        .iter()
        .find(|f| f.field == "target")
        .expect("the target field is offered");
    assert_eq!(target.path, "analysis.aocs.law.SAFE.target");
    assert_eq!(target.text, "");
    assert_eq!(view.rw.status, AnalysisRunStatus::MissingInputs);
    assert!(
        view.rw
            .missing
            .iter()
            .any(|m| m.path == "analysis.aocs.law.SAFE.target")
    );
}

#[test]
fn eclipse_devices_use_the_inherited_and_overridden_states() {
    let mut s = demo().snapshot().unwrap();
    let mode = s.design.modes.get_mut("NOMINAL").unwrap();
    let mut assignment = mode.states["RW_X"].clone();
    assignment.state = STATE_OFF.into();
    assignment.duty.clear();
    mode.eclipse.insert("RW_X".into(), assignment);
    let s = Snapshot::of(s.design, Default::default());
    let view = aocs::mode_view(&s, "NOMINAL").unwrap();
    let group = |groups: &[crate::dto::AocsDeviceGroup]| {
        groups
            .iter()
            .find(|g| g.role == Some(Role::ReactionWheel))
            .map(|g| g.active_count)
            .unwrap()
    };
    assert_eq!(group(&view.devices), 3);
    assert_eq!(group(&view.eclipse_devices), 2);
}

/// 機器の一覧は AOCS の系に属する部品だけを役割別に並べる。ペイロードのカメラは出ず、役割の無い種別の部品は「その他」に入る。
#[test]
fn devices_are_the_parts_of_the_aocs_system_grouped_by_role_with_other_last() {
    use fune_model::design::Part;
    use fune_model::id::Id;
    let mut d = demo().snapshot().unwrap().design;
    let mut kind = fune_model::builtin::kinds()["gps"].clone();
    kind.id = Id::new("sun_lidar");
    kind.role = None;
    kind.states = vec!["off".into(), "on".into()];
    d.kinds.insert(kind.id.clone(), kind);
    let mut part: Part = d.parts["GPS"].clone();
    part.id = Id::new("LIDAR");
    part.catalog = None;
    part.kind = Some(Id::new("sun_lidar"));
    d.parts.insert(part.id.clone(), part);
    let s = Snapshot::of(d, Default::default());
    let view = aocs::mode_view(&s, "NOMINAL").unwrap();
    let roles: Vec<Option<Role>> = view.devices.iter().map(|g| g.role).collect();
    assert_eq!(
        roles,
        [
            Some(Role::StarTracker),
            Some(Role::SunSensor),
            Some(Role::Gps),
            Some(Role::ReactionWheel),
            Some(Role::Magnetorquer),
            None,
        ]
    );
    let all: Vec<&str> = view
        .devices
        .iter()
        .flat_map(|g| g.devices.iter().map(|d| d.part.as_str()))
        .collect();
    assert!(!all.contains(&"CAM"), "{all:?}");
    let other = view.devices.last().unwrap();
    assert_eq!(
        (other.label.as_str(), other.label_en.as_deref()),
        ("その他", Some("Other"))
    );
    assert_eq!(
        other
            .devices
            .iter()
            .map(|d| d.part.as_str())
            .collect::<Vec<_>>(),
        ["LIDAR"]
    );
    // 見出しは役割の名前（`role_label`）
    let gps = &view.devices[2];
    assert_eq!(
        gps.label,
        fune_model::builtin::role_label(Role::Gps).unwrap().label
    );
    assert_eq!(view.eclipse_devices.len(), view.devices.len());
}

/// スラスタだけでアンロードする設計では、モードカードにも RCS の時間が出る（MTQ は出ない）。
#[test]
fn rcs_only_unloading_shows_on_the_card() {
    let o: sat_analysis::aocs::UnloadTimeOutput = serde_json::from_value(
        crate::analysis::kpi::tests::unload_output(None, Some(Some(40.0))),
    )
    .unwrap();
    let times = aocs::unload_times(&o);
    assert_eq!(times.len(), 1);
    assert_eq!(times[0].means, crate::dto::AocsUnloadMeans::Rcs);
    assert_eq!(times[0].time.si, 40.0);
    assert_eq!(times[0].label, "RCS（最悪の向き）");
}

/// モードの無い設計の姿勢系の表示: 書かれているのに読めない値（部品の属性・設定・どれかの部品の属性）だけを不足入力として出す。
/// 書かれていないだけの値は出さない。モードがあれば各モードのカードが出すので、全体の不足入力には重ねない。
#[test]
fn unreadable_values_are_reported_without_modes() {
    use crate::system_modes::{fails, system_modes_of};
    use fune_model::value::{Authored, Quantity, Scalar, Value};
    use sat_analysis::spec::System;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let with_modes = Workspace::open(root).unwrap().snapshot().unwrap().design;
    let view = |design: &fune_model::Design| {
        system_modes_of(
            &Snapshot::of(design.clone(), Default::default()),
            System::Aocs,
        )
        .unwrap()
    };
    let paths = |design: &fune_model::Design| -> Vec<String> {
        view(design).missing.into_iter().map(|m| m.path).collect()
    };
    let unreadable = || Authored::bare(Value::Scalar(Scalar::new(1.0, "not_a_unit")));

    let mut design = with_modes.clone();
    design.modes.clear();
    assert!(!fails(&view(&design)));
    // 値の無いだけの部品（ホイールの角運動量なし）は、モードの無い設計では問題にしない
    let mut absent = design.clone();
    absent.parts.retain(|id, _| id.as_str() != "RW_X");
    absent.conditions.orbit = Default::default();
    assert!(!fails(&view(&absent)), "{:?}", view(&absent).missing);

    let set = |design: &mut fune_model::Design, attr: &str| {
        let part = design.parts.get_mut("RW_X").unwrap();
        part.attr.insert(attr.into(), unreadable());
    };
    set(&mut design, "max_momentum");
    assert_eq!(paths(&design), ["RW_X.max_momentum"]);
    assert!(fails(&view(&design)));
    design.conditions.orbit.as_mut().unwrap().altitude = Some(Quantity::new(500.0, "not_a_unit"));
    assert_eq!(
        paths(&design),
        ["conditions.orbit.altitude", "RW_X.max_momentum"]
    );

    let mut design = with_modes;
    set(&mut design, "max_momentum");
    let view = view(&design);
    assert!(view.missing.is_empty() && fails(&view));
}

/// 任意の値も、書かれているのに読めなければモードの無い設計で報告する: センサの視野・禁止角（視線が無くても）と、
/// 質量特性を作れない（部品の無い）設計の擾乱の設定。書かれていない任意の値は報告しない。
#[test]
fn unreadable_optional_values_are_reported_without_modes() {
    use crate::system_modes::{fails, system_modes_of};
    use fune_model::value::{Authored, Quantity, Scalar, Value, Vector3};
    use sat_analysis::spec::System;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let mut design = Workspace::open(root).unwrap().snapshot().unwrap().design;
    design.modes.clear();
    let paths = |design: &fune_model::Design| -> Vec<String> {
        let view = system_modes_of(
            &Snapshot::of(design.clone(), Default::default()),
            System::Aocs,
        )
        .unwrap();
        assert_eq!(fails(&view), !view.missing.is_empty());
        view.missing.into_iter().map(|m| m.path).collect()
    };

    for attr in [
        "fov_half_angle",
        "exclusion_sun",
        "exclusion_earth",
        "exclusion_moon",
    ] {
        let mut design = design.clone();
        let sensor = design.parts.get_mut("CAM").unwrap();
        sensor.attr.insert(
            attr.into(),
            Authored::bare(Value::Scalar(Scalar::new(1.0, "not_a_unit"))),
        );
        assert_eq!(paths(&design), [format!("CAM.{attr}")]);
        design
            .parts
            .get_mut("CAM")
            .unwrap()
            .attr
            .remove("boresight");
        assert_eq!(paths(&design), [format!("CAM.{attr}")]);
    }

    // 部品が無く、質量特性を作れない設計
    design.parts.clear();
    let aocs = design.analysis.aocs.get_or_insert_default();
    aocs.aero_area = None;
    aocs.srp_area = None;
    aocs.cp_offset_aero = None;
    aocs.cp_offset_srp = None;
    aocs.residual_dipole = None;
    assert_eq!(paths(&design), [""; 0]);
    let vector = || Vector3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
        unit: Some("not_a_unit".into()),
        frame: None,
    };
    let aocs = design.analysis.aocs.as_mut().unwrap();
    aocs.aero_area = Some(Quantity::new(1.0, "not_a_unit"));
    aocs.srp_area = Some(Quantity::new(1.0, "not_a_unit"));
    aocs.cp_offset_aero = Some(vector());
    aocs.cp_offset_srp = Some(vector());
    aocs.residual_dipole = Some(vector());
    let mut found = paths(&design);
    found.sort();
    assert_eq!(
        found,
        [
            "analysis.aocs.aero_area",
            "analysis.aocs.cp_offset_aero",
            "analysis.aocs.cp_offset_srp",
            "analysis.aocs.residual_dipole",
            "analysis.aocs.srp_area",
        ]
    );
}

/// 既定ケースが選んだフェーズの軌道と、部品の関節・外形の読めない値も、モードの無い設計で報告する（フェーズに書かれていない欄は報告しない）。
#[test]
fn unreadable_phase_orbits_joints_and_sizes_are_reported_without_modes() {
    use crate::system_modes::{fails, system_modes_of};
    use fune_model::design::{Joint, JointLaw, Phase};
    use fune_model::value::{Authored, Quantity, RangeValue, Scalar, Value, Vector3};
    use sat_analysis::spec::System;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let mut design = Workspace::open(root).unwrap().snapshot().unwrap().design;
    design.modes.clear();
    let paths = |design: &fune_model::Design| -> Vec<String> {
        let view = system_modes_of(
            &Snapshot::of(design.clone(), Default::default()),
            System::Aocs,
        )
        .unwrap();
        assert_eq!(fails(&view), !view.missing.is_empty());
        view.missing.into_iter().map(|m| m.path).collect()
    };

    let mut phased = design.clone();
    let mut orbit = phased.conditions.orbit.clone().unwrap();
    orbit.altitude = None;
    let phase = Phase {
        id: "LEOP".into(),
        orbit: Some(orbit),
        ..Default::default()
    };
    phased.phases.insert("LEOP".into(), phase);
    for case in phased.cases.values_mut() {
        case.phase = Some("LEOP".into());
    }
    assert_eq!(paths(&phased), [""; 0]);
    let phase = phased.phases.get_mut("LEOP").unwrap();
    phase.orbit.as_mut().unwrap().altitude = Some(Quantity::new(500.0, "not_a_unit"));
    assert_eq!(paths(&phased), ["phases.LEOP.orbit.altitude"]);

    // 遷移のマヌーバの日付（読めないものをすべて。書かれていない日付は報告しない）
    let mut cruise = design.clone();
    let maneuver = r#"{"id": "MT", "category": "insertion", "method": "impulsive", "target": {"body": "mars"},
        "transfer": {"departure": "not a date", "arrival": "not a date", "flybys": [
            {"body": "venus", "date": "not a date"}, {"body": "earth", "date": "not a date"}]}}"#;
    let maneuver = serde_json::from_str::<fune_model::design::Maneuver>(maneuver).unwrap();
    cruise.maneuvers.insert("MT".into(), maneuver);
    let orbit = cruise.conditions.orbit.as_mut().unwrap();
    orbit.source = Some(fune_model::design::OrbitSource::Transfer);
    orbit.maneuver = Some("MT".into());
    for case in cruise.cases.values_mut() {
        (case.phase, case.beta) = (None, None);
    }
    let keys = ["arrival", "departure", "flybys", "flybys"]; // 通過は読めない日付ごとに 1 件
    assert_eq!(
        paths(&cruise),
        keys.map(|k| format!("maneuvers.MT.transfer.{k}"))
    );
    let transfer = cruise.maneuvers.get_mut("MT").unwrap().transfer.as_mut();
    let transfer = transfer.unwrap();
    transfer.flybys.clear();
    (transfer.departure, transfer.arrival) = (None, Some(" ".into()));
    assert_eq!(paths(&cruise), [""; 0]);

    // 既定ケースの値の誤りは、軌道の高度が書かれていなくて軌道を作れなくても報告する
    let mut cased = design.clone();
    let id = cased.cases.keys().next().unwrap().clone();
    cased.analysis.common.get_or_insert_default().default_case = Some(id.to_string());
    cased.conditions.orbit.as_mut().unwrap().altitude = None;
    assert_eq!(paths(&cased), [""; 0]);
    let case = cased.cases.get_mut(&id).unwrap();
    // 読めても、地球を回る軌道には当てられない
    case.sun_distance = Some(Quantity::new(1.0, "AU"));
    assert_eq!(paths(&cased), [format!("cases.{id}.sun_distance")]);
    let case = cased.cases.get_mut(&id).unwrap();
    case.sun_distance = Some(Quantity::new(1.0, "not_a_unit"));
    case.beta = Some(Quantity::new(1.0, "not_a_unit"));
    case.epoch = Some("not a date".into());
    let keys = ["beta", "epoch", "sun_distance"];
    let all = keys.map(|k| format!("cases.{id}.{k}"));
    assert_eq!(paths(&cased), all);
    cased.conditions.orbit = None;
    assert_eq!(paths(&cased), all);

    let axis = |x: f64| Vector3 {
        x,
        y: 0.0,
        z: 0.0,
        unit: None,
        frame: None,
    };
    let mut joint = Joint::new(axis(1.0), JointLaw::SunTracking);
    joint.track = Some(Vector3 {
        z: 1.0,
        ..axis(0.0)
    });
    let with = |joint: &Joint| {
        let mut design = design.clone();
        design.parts.get_mut("CAM").unwrap().joint = Some(joint.clone());
        paths(&design)
    };
    let range = |unit: &str| RangeValue {
        min: -90.0,
        max: 90.0,
        unit: unit.into(),
    };
    joint.range = Some(range("deg"));
    assert_eq!(with(&joint), [""; 0]);
    joint.range = Some(range("not_a_unit"));
    assert_eq!(with(&joint), ["CAM"]);
    joint.range = Some(RangeValue {
        max: f64::INFINITY,
        ..range("deg")
    });
    assert_eq!(with(&joint), ["CAM"]);
    // 質量特性を作れない設計（質量を持つ部品が無い）でも報告する
    let mut massless = design.clone();
    massless.parts.retain(|id, _| id.as_str() == "CAM");
    let cam = massless.parts.get_mut("CAM").unwrap();
    cam.attr.remove("mass");
    cam.catalog = None;
    cam.mount = None;
    assert_eq!(paths(&massless), [""; 0]);
    massless.parts.get_mut("CAM").unwrap().joint = Some(joint.clone());
    assert_eq!(paths(&massless), ["CAM"]);
    // 同じ関節の範囲と軸の誤りは、両方出す
    joint.axis = axis(0.0);
    assert_eq!(with(&joint), ["CAM", "CAM"]);
    joint.range = None;
    assert_eq!(with(&joint), ["CAM"]);

    // 空文字列の単位は、単位を書いていないのと同じ（SI として読む）
    let mut unitless = design.clone();
    let size = Value::Vec3(Vector3 {
        y: 1.0,
        z: 1.0,
        unit: Some(String::new()),
        ..axis(1.0)
    });
    let cam = unitless.parts.get_mut("CAM").unwrap();
    cam.attr.insert("size".into(), Authored::bare(size));
    assert_eq!(paths(&unitless), [""; 0]);
    // 形の違う・次元の違う外形
    for value in [
        Value::Scalar(Scalar::new(0.1, "m")),
        Value::Vec3(Vector3 {
            unit: Some("kg".into()),
            ..axis(1.0)
        }),
    ] {
        let mut design = design.clone();
        let cam = design.parts.get_mut("CAM").unwrap();
        cam.attr.insert("size".into(), Authored::bare(value));
        assert_eq!(paths(&design), ["CAM.size"]);

        // 質量の無い部品の外形は、部品の箱から出す受圧面にだけ使う（姿勢変更の時間は止めない）
        let cam = design.parts.get_mut("CAM").unwrap();
        cam.attr.remove("mass");
        cam.catalog = None;
        assert_eq!(paths(&design), ["CAM.size"]);
        let s = Snapshot::of(design.clone(), Default::default());
        let ctx = fune_projection::Context::bare(&s.design, &s.resolved);
        let slew = fune_projection::aocs::slew_time(&ctx)
            .err()
            .unwrap_or_default()
            .into_vec();
        assert!(slew.iter().all(|m| m.path != "CAM.size"), "{slew:?}");
        let settings = design.analysis.aocs.as_mut().unwrap();
        (settings.drag_coefficient, settings.srp_coefficient) = (None, None);
        assert_eq!(paths(&design), [""; 0]);
    }
}
