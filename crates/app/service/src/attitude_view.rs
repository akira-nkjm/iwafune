//! 実効姿勢則の軸の表示と、既存の設定編集へのパス。
use crate::dto::{AocsAttitudeView, AocsAxisView, AocsLawField};
use fune_model::builtin::enum_label;
use fune_model::design::{
    AnalysisSystem, AttitudeLawKind, AttitudeLawSetting, AttitudeReferenceKind,
};
use fune_model::value::{Quaternion, Vector3, quaternion_to_text, vector_to_text};
use fune_projection::context::law_of;
use fune_projection::{Context, MissingInputs};
use sat_astro::attitude::{
    AttitudeLaw, DEFAULT_PRIMARY_AXIS, DEFAULT_SECONDARY_AXIS, SecondaryReference,
};
use sat_astro::math::Vec3;

pub(crate) fn view(ctx: &Context<'_>, mode: &str) -> AocsAttitudeView {
    let prefix = AnalysisSystem::Aocs
        .setting_path()
        .child(&["law", mode])
        .to_string();
    // 読んだ設定の記録（`attitude_law` が残す）はここでも残す。不足は表示に使わない
    let _ = ctx.attitude_law(Some(mode), &mut MissingInputs::new());
    // 姿勢則の種類・欄・軸は、どれも効いている姿勢則（フェーズが上書きしていればフェーズの値）から作る。
    // 種類だけ設計の値だと、上書きされたときに欄・軸と食い違う
    let effective = ctx.laws().get(mode).copied();
    let mut view = view_of(&prefix, effective, effective);
    view.overridden_by = ctx
        .phase()
        .filter(|p| p.law.contains_key(mode))
        .map(|p| p.id.to_string());
    view
}

/// フェーズの `[law.<モード>]` の姿勢則と実効軸（欄のパスは `fune phase set-field` の `law.<モード>.<キー>`）。
pub(crate) fn phase_view(mode: &str, setting: &AttitudeLawSetting) -> AocsAttitudeView {
    view_of(&format!("law.{mode}"), Some(setting), Some(setting))
}

/// 設定（`prefix` はその表のパス）と実効の設定から、欄と軸を作る。実効の設定が姿勢則にならない（向け先が足りない）ときも、
/// 足りない欄は編集できるよう欄を出し、軸は出さない。
fn view_of(
    prefix: &str,
    setting: Option<&AttitudeLawSetting>,
    effective: Option<&AttitudeLawSetting>,
) -> AocsAttitudeView {
    let law = setting.map(|s| s.law);
    let mut fields = vec![field(
        prefix,
        "law",
        law.map(|l| l.to_string()).unwrap_or_default(),
    )];
    let mut axes = Vec::new();
    if let Some(es) = effective {
        let resolved = law_of(es).ok();
        fields.extend(law_fields(prefix, es, resolved.as_ref()));
        axes = resolved.map(|l| axes_of(es, &l)).unwrap_or_default();
    }
    AocsAttitudeView {
        law,
        fields,
        axes,
        overridden_by: None,
    }
}

/// 姿勢則の種類に応じた欄（向ける天体・軸・副軸・副軸の基準）。値は書かれたものか、既定の値。
fn law_fields(
    path: &str,
    es: &AttitudeLawSetting,
    resolved: Option<&AttitudeLaw>,
) -> Vec<AocsLawField> {
    let axis = |name: &str, value: Option<&Vector3>, fallback: Vec3| {
        field(
            path,
            name,
            vector_to_text(value.unwrap_or(&authored(fallback))),
        )
    };
    let primary = axis("axis", es.axis.as_ref(), DEFAULT_PRIMARY_AXIS);
    let secondary = |name: &str, value: Option<&Vector3>| axis(name, value, DEFAULT_SECONDARY_AXIS);
    match es.law {
        AttitudeLawKind::Inertial => {
            let q = resolved.map_or(Quaternion::IDENTITY, inertial_orientation);
            vec![field(path, "orientation", quaternion_to_text(&q))]
        }
        kind => {
            let mut out = Vec::new();
            if kind == AttitudeLawKind::BodyPointing {
                out.push(field(
                    path,
                    "target",
                    es.target.map(|t| t.to_string()).unwrap_or_default(),
                ));
            }
            out.push(primary);
            out.push(match kind {
                AttitudeLawKind::NadirPointing => secondary("along_track", es.along_track.as_ref()),
                _ => secondary("secondary", es.secondary.as_ref()),
            });
            let reference = reference_kind(es, resolved);
            out.push(field(
                path,
                "secondary_reference",
                reference.map(|r| r.to_string()).unwrap_or_default(),
            ));
            if reference == Some(AttitudeReferenceKind::Body) {
                out.push(field(
                    path,
                    "secondary_target",
                    es.secondary_target
                        .map(|t| t.to_string())
                        .unwrap_or_default(),
                ));
            }
            out
        }
    }
}

/// 副軸の基準の種類（書かれていればそれ、なければ姿勢則の既定。向け先が足りなくて姿勢則にならないときは不明）。
fn reference_kind(
    es: &AttitudeLawSetting,
    resolved: Option<&AttitudeLaw>,
) -> Option<AttitudeReferenceKind> {
    es.secondary_reference.or_else(|| {
        match resolved?.secondary_reference()? {
            SecondaryReference::OrbitNormal => Some(AttitudeReferenceKind::OrbitNormal),
            SecondaryReference::Velocity => Some(AttitudeReferenceKind::Velocity),
            // 既定の基準は天体ではない
            SecondaryReference::Body(_) => None,
        }
    })
}

fn inertial_orientation(law: &AttitudeLaw) -> Quaternion {
    match law {
        AttitudeLaw::Inertial { q_body_to_eci: q } => Quaternion {
            w: q.w,
            x: q.x,
            y: q.y,
            z: q.z,
        },
        _ => Quaternion::IDENTITY,
    }
}

/// 主軸・副軸と向け先の表示（向け先の名前は語彙の表示名）。
fn axes_of(es: &AttitudeLawSetting, law: &AttitudeLaw) -> Vec<AocsAxisView> {
    match law {
        AttitudeLaw::SunPointing {
            axis, secondary, ..
        } => vec![
            body_axis(*axis, "central_body", "sun"),
            reference_axis(*secondary, es, law),
        ],
        AttitudeLaw::NadirPointing {
            axis, along_track, ..
        } => vec![
            axis_view(*axis, "地心", "Nadir"),
            reference_axis(*along_track, es, law),
        ],
        AttitudeLaw::BodyPointing {
            axis, secondary, ..
        } => vec![
            body_axis(
                *axis,
                "central_body",
                &es.target.map(|t| t.to_string()).unwrap_or_default(),
            ),
            reference_axis(*secondary, es, law),
        ],
        AttitudeLaw::Inertial { q_body_to_eci: q } => [Vec3::Z, Vec3::X]
            .into_iter()
            .map(|v| {
                let target = format!("ECI {}", vector(q.normalized().rotate(v)));
                axis_view(v, &target, &target)
            })
            .collect(),
    }
}

/// 副軸の行（向け先は副軸の基準）。
fn reference_axis(body: Vec3, es: &AttitudeLawSetting, law: &AttitudeLaw) -> AocsAxisView {
    match reference_kind(es, Some(law)) {
        Some(AttitudeReferenceKind::Body) => body_axis(
            body,
            "central_body",
            &es.secondary_target
                .map(|t| t.to_string())
                .unwrap_or_default(),
        ),
        Some(AttitudeReferenceKind::Sun) => body_axis(body, "central_body", "sun"),
        Some(kind) => body_axis(body, "attitude_reference", &kind.to_string()),
        None => axis_view(body, "", ""),
    }
}

/// 向け先の名前を語彙（`labels.toml`）の表示名で出す行。語彙に無い名前はそのまま出す。
fn body_axis(body: Vec3, vocabulary: &str, value: &str) -> AocsAxisView {
    let (ja, en) = enum_label(vocabulary, value).map_or_else(
        || (value.to_owned(), value.to_owned()),
        |l| {
            (
                l.label.clone(),
                l.label_en.clone().unwrap_or_else(|| l.label.clone()),
            )
        },
    );
    axis_view(body, &ja, &en)
}

fn field(prefix: &str, name: &str, text: String) -> AocsLawField {
    AocsLawField {
        field: name.into(),
        path: format!("{prefix}.{name}"),
        text,
    }
}

fn authored(v: Vec3) -> Vector3 {
    Vector3 {
        x: v.x,
        y: v.y,
        z: v.z,
        unit: None,
        frame: None,
    }
}

fn vector(v: Vec3) -> String {
    format!(
        "[{}, {}, {}]",
        crate::units::number_text(v.x),
        crate::units::number_text(v.y),
        crate::units::number_text(v.z)
    )
}

fn axis_view(body: Vec3, target: &str, target_en: &str) -> AocsAxisView {
    AocsAxisView {
        body: vector(body),
        target: target.into(),
        target_en: target_en.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fune_model::design::{Case, Phase};
    use fune_model::id::Id;

    /// フェーズがそのモードの姿勢則を上書きしているとき、姿勢則の種類・欄・軸は、どれも上書きした側（効いている値）から作る。
    #[test]
    fn law_kind_follows_the_phase_override_like_fields_and_axes() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
        let mut d = fune_store::load(&root).unwrap().design;
        let design_kind = d.analysis.aocs.as_ref().unwrap().law["NOMINAL"].law;
        assert_ne!(design_kind, AttitudeLawKind::Inertial);
        let inertial: AttitudeLawSetting =
            serde_json::from_value(serde_json::json!({ "law": "inertial" })).unwrap();
        d.phases.insert(
            Id::new("OVERRIDE"),
            Phase {
                id: Id::new("OVERRIDE"),
                law: [("NOMINAL".to_owned(), inertial)].into(),
                ..Phase::default()
            },
        );
        d.cases.insert(
            Id::new("override"),
            Case {
                id: Id::new("override"),
                label: None,
                description: None,
                mode: Some(Id::new("NOMINAL")),
                phase: Some(Id::new("OVERRIDE")),
                side: None,
                thermal_case: None,
                beta: None,
                orbits: None,
                sun_distance: None,
                epoch: None,
            },
        );
        let resolved = fune_model::resolve(&d);
        let with = Context::new(&d, &resolved, Some("override")).unwrap();
        let v = view(&with, "NOMINAL");
        assert_eq!(v.law, Some(AttitudeLawKind::Inertial));
        assert_eq!(v.fields[0].text, "inertial");
        assert!(v.fields.iter().any(|f| f.field == "orientation"));
        // 設計の欄へ書いても効かないので、上書きしているフェーズを返す（画面は編集させない）
        assert_eq!(v.overridden_by.as_deref(), Some("OVERRIDE"));
        // 上書きの無いケースは設計の姿勢則のまま
        let without = Context::new(&d, &resolved, None).unwrap();
        assert_eq!(view(&without, "NOMINAL").law, Some(design_kind));
        assert_eq!(view(&without, "NOMINAL").overridden_by, None);
    }
}
