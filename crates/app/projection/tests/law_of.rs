//! 姿勢則の設定 → 姿勢則（`context::law_of`）: 既定の基準は設定に書かない（None のまま）、書いた基準は天体に直し、
//! 足りない向け先は欄の名前で返す。
use fune_model::design::{
    AttitudeLawKind, AttitudeLawSetting, AttitudeReferenceKind, CentralBodyKind,
};
use fune_projection::context::{IncompleteLaw, law_of};
use sat_astro::attitude::{AttitudeLaw, SecondaryReference};
use sat_astro::ephem::CentralBody;

fn setting(kind: AttitudeLawKind) -> AttitudeLawSetting {
    AttitudeLawSetting {
        law: kind,
        target: None,
        axis: None,
        secondary: None,
        along_track: None,
        secondary_reference: None,
        secondary_target: None,
        orientation: None,
    }
}

#[test]
fn unwritten_references_stay_the_law_default() {
    for (kind, expected) in [
        (
            AttitudeLawKind::SunPointing,
            SecondaryReference::OrbitNormal,
        ),
        (AttitudeLawKind::NadirPointing, SecondaryReference::Velocity),
    ] {
        let law = law_of(&setting(kind)).unwrap();
        match &law {
            AttitudeLaw::SunPointing { reference, .. }
            | AttitudeLaw::NadirPointing { reference, .. } => assert_eq!(*reference, None),
            other => panic!("{other:?}"),
        }
        assert_eq!(law.secondary_reference(), Some(expected));
    }
}

#[test]
fn written_references_and_targets_become_bodies() {
    let mut s = setting(AttitudeLawKind::BodyPointing);
    s.target = Some(CentralBodyKind::Moon);
    s.secondary_reference = Some(AttitudeReferenceKind::Sun);
    match law_of(&s).unwrap() {
        AttitudeLaw::BodyPointing {
            target, reference, ..
        } => {
            assert_eq!(target, CentralBody::Moon);
            assert_eq!(reference, Some(SecondaryReference::Body(CentralBody::Sun)));
        }
        other => panic!("{other:?}"),
    }
    s.secondary_reference = Some(AttitudeReferenceKind::Body);
    s.secondary_target = Some(CentralBodyKind::Mars);
    assert_eq!(
        law_of(&s).unwrap().secondary_reference(),
        Some(SecondaryReference::Body(CentralBody::Mars))
    );
}

#[test]
fn the_nadir_secondary_axis_is_still_along_track_only() {
    let mut s = setting(AttitudeLawKind::NadirPointing);
    s.secondary = Some(fune_model::value::Vector3::unitless(0.0, 1.0, 0.0));
    s.along_track = Some(fune_model::value::Vector3::unitless(0.0, 0.0, 1.0));
    match law_of(&s).unwrap() {
        AttitudeLaw::NadirPointing { along_track, .. } => {
            assert_eq!(along_track, sat_astro::math::Vec3::Z);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn missing_targets_are_named() {
    assert_eq!(
        law_of(&setting(AttitudeLawKind::BodyPointing)).unwrap_err(),
        IncompleteLaw::Target
    );
    let mut s = setting(AttitudeLawKind::SunPointing);
    s.secondary_reference = Some(AttitudeReferenceKind::Body);
    assert_eq!(law_of(&s).unwrap_err(), IncompleteLaw::SecondaryTarget);
}

/// 向け先の無い body_pointing を持つモードは、電源の解析で不足入力（モードと欄の名前つき）になり、別の姿勢則で計算した結果にならない。
#[test]
fn an_incomplete_mode_law_is_a_missing_input_of_the_power_analyses() {
    use fune_projection::{Context, power};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let mut d = fune_store::load(&root).unwrap().design;
    let laws = &mut d.analysis.aocs.as_mut().unwrap().law;
    laws.get_mut("MISSION").unwrap().law = AttitudeLawKind::BodyPointing;
    let resolved = fune_model::resolve(&d);
    let ctx = Context::new(&d, &resolved, None).unwrap();
    let missing = power::energy_balance(&ctx).expect_err("missing input");
    let paths: Vec<String> = missing
        .into_vec()
        .iter()
        .filter_map(|m| m.target.as_ref().map(ToString::to_string))
        .collect();
    assert!(
        paths.contains(&"analysis.aocs.law.MISSION.target".to_owned()),
        "{paths:?}"
    );
}

/// `inertial` は副軸の基準を使わない: `secondary_reference = "body"` で `secondary_target` が無くても、不足入力にしない
/// （検査は使わない欄を警告にするだけ）。
#[test]
fn an_inertial_law_does_not_read_the_secondary_reference() {
    let mut s = setting(AttitudeLawKind::Inertial);
    s.secondary_reference = Some(AttitudeReferenceKind::Body);
    assert!(matches!(law_of(&s), Ok(AttitudeLaw::Inertial { .. })));
    // 副軸を使う姿勢則は、これまでどおり足りない欄を返す
    let mut s = setting(AttitudeLawKind::SunPointing);
    s.secondary_reference = Some(AttitudeReferenceKind::Body);
    assert_eq!(law_of(&s).unwrap_err(), IncompleteLaw::SecondaryTarget);
}
