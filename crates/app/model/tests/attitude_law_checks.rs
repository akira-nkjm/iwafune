//! 姿勢則の欄の検査（`setting.law_key`。警告で、途中の状態の書き込みを拒まない）。
use fune_model::design::{
    AnalysisSystem, AocsSettings, AttitudeLawKind, AttitudeLawSetting, AttitudeReferenceKind,
    CentralBodyKind, Mode, Phase,
};
use fune_model::{Design, Severity};

fn law(kind: AttitudeLawKind) -> AttitudeLawSetting {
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

/// 法則を `analysis.aocs.law.NOMINAL` に、同じものをフェーズ `LEOP` の上書きに書いた設計の `setting.law_key` の診断（対象の文字列と重さ）。
fn law_diagnostics(setting: AttitudeLawSetting) -> Vec<(String, Severity)> {
    let mut d = Design::default();
    d.modes.insert(
        "NOMINAL".into(),
        Mode {
            id: "NOMINAL".into(),
            ..Mode::default()
        },
    );
    d.analysis.aocs = Some(AocsSettings {
        law: [("NOMINAL".to_owned(), setting.clone())].into(),
        ..AocsSettings::default()
    });
    d.phases.insert(
        "LEOP".into(),
        Phase {
            id: "LEOP".into(),
            law: [("NOMINAL".to_owned(), setting)].into(),
            ..Phase::default()
        },
    );
    fune_model::check(&d)
        .into_iter()
        .filter(|x| x.code == "setting.law_key")
        .map(|x| {
            (
                x.target.map(|t| t.to_string()).unwrap_or_default(),
                x.severity,
            )
        })
        .collect()
}

#[test]
fn existing_laws_have_no_new_diagnostics() {
    for kind in [
        AttitudeLawKind::SunPointing,
        AttitudeLawKind::NadirPointing,
        AttitudeLawKind::Inertial,
    ] {
        assert!(law_diagnostics(law(kind)).is_empty());
    }
    let mut stray = law(AttitudeLawKind::NadirPointing);
    stray.secondary = stray.along_track.clone();
    assert!(law_diagnostics(stray).is_empty());
}

#[test]
fn a_complete_body_pointing_law_is_clean() {
    let mut l = law(AttitudeLawKind::BodyPointing);
    l.target = Some(CentralBodyKind::Earth);
    l.secondary_reference = Some(AttitudeReferenceKind::Sun);
    assert!(law_diagnostics(l.clone()).is_empty());
    l.secondary_reference = Some(AttitudeReferenceKind::Body);
    l.secondary_target = Some(CentralBodyKind::Moon);
    assert!(law_diagnostics(l).is_empty());
}

#[test]
fn incomplete_or_misplaced_keys_are_warnings_on_both_tables() {
    let aocs = AnalysisSystem::Aocs.setting_path();
    let cases: Vec<(AttitudeLawSetting, &str)> = vec![
        // 向け先が足りない
        (law(AttitudeLawKind::BodyPointing), "target"),
        // 種類に合わない
        (
            AttitudeLawSetting {
                target: Some(CentralBodyKind::Earth),
                ..law(AttitudeLawKind::SunPointing)
            },
            "target",
        ),
        (
            AttitudeLawSetting {
                secondary_reference: Some(AttitudeReferenceKind::Velocity),
                ..law(AttitudeLawKind::Inertial)
            },
            "secondary_reference",
        ),
        // 基準の天体の組
        (
            AttitudeLawSetting {
                secondary_reference: Some(AttitudeReferenceKind::Body),
                ..law(AttitudeLawKind::NadirPointing)
            },
            "secondary_target",
        ),
        (
            AttitudeLawSetting {
                secondary_target: Some(CentralBodyKind::Moon),
                ..law(AttitudeLawKind::NadirPointing)
            },
            "secondary_target",
        ),
        // 主軸と同じ天体を基準にしている
        (
            AttitudeLawSetting {
                secondary_reference: Some(AttitudeReferenceKind::Sun),
                ..law(AttitudeLawKind::SunPointing)
            },
            "secondary_reference",
        ),
        (
            AttitudeLawSetting {
                target: Some(CentralBodyKind::Earth),
                secondary_reference: Some(AttitudeReferenceKind::Body),
                secondary_target: Some(CentralBodyKind::Earth),
                ..law(AttitudeLawKind::BodyPointing)
            },
            "secondary_reference",
        ),
    ];
    for (setting, key) in cases {
        let found = law_diagnostics(setting.clone());
        let mine = format!("{}.law.NOMINAL.{key}", aocs);
        let phase = format!("phases.LEOP.law.NOMINAL.{key}");
        for expected in [&mine, &phase] {
            assert!(
                found
                    .iter()
                    .any(|(t, s)| t == expected && *s == Severity::Warning),
                "{setting:?}: {expected} not in {found:?}"
            );
        }
    }
}
