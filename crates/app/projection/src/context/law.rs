//! 姿勢則の設定 → `sat_astro::attitude::AttitudeLaw`。**設定を姿勢則にするのはここだけ**（フェーズの上書きの表示も使う）。

use crate::context::{quat, vec3};
use crate::orbit_central::central_body;
use fune_model::design::{AttitudeLawKind, AttitudeLawSetting, AttitudeReferenceKind};
use fune_model::value::Vector3;
use sat_astro::attitude::{
    AttitudeLaw, DEFAULT_INERTIAL_ORIENTATION, DEFAULT_PRIMARY_AXIS, DEFAULT_SECONDARY_AXIS,
    SecondaryReference,
};
use sat_astro::ephem::CentralBody;
use sat_astro::math::Vec3;

/// 姿勢則を作るのに足りない欄（`check` も同じ矛盾を診断にする）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncompleteLaw {
    /// body_pointing の `target`
    Target,
    /// `secondary_reference = "body"` の `secondary_target`
    SecondaryTarget,
}

impl IncompleteLaw {
    /// 足りない欄の名前。
    pub fn key(self) -> &'static str {
        match self {
            Self::Target => "target",
            Self::SecondaryTarget => "secondary_target",
        }
    }
}

/// 姿勢則の設定 → 姿勢則（書かれていない軸は既定の軸、書かれていない基準は姿勢則ごとの既定）。
/// 向ける天体や基準の天体が書かれていなければ、足りない欄を返す。
pub fn law_of(s: &AttitudeLawSetting) -> Result<AttitudeLaw, IncompleteLaw> {
    let axis = s.axis.as_ref().map_or(DEFAULT_PRIMARY_AXIS, vec3);
    // 副軸の欄の名前は姿勢則で違う（ナディア指向は従来どおり `along_track`）。ほかの姿勢則の欄は読まない
    let secondary_of =
        |v: &Option<Vector3>| -> Vec3 { v.as_ref().map_or(DEFAULT_SECONDARY_AXIS, vec3) };
    // 副軸の基準を読むのは副軸を使う姿勢則だけ（`inertial` は使わないので、書かれた基準の不足で止めない）
    let reference = match s.law {
        AttitudeLawKind::Inertial => None,
        _ => reference_of(s)?,
    };
    Ok(match s.law {
        AttitudeLawKind::SunPointing => AttitudeLaw::SunPointing {
            axis,
            secondary: secondary_of(&s.secondary),
            reference,
        },
        AttitudeLawKind::NadirPointing => AttitudeLaw::NadirPointing {
            axis,
            along_track: secondary_of(&s.along_track),
            reference,
        },
        AttitudeLawKind::BodyPointing => AttitudeLaw::BodyPointing {
            target: central_body(s.target.ok_or(IncompleteLaw::Target)?),
            axis,
            secondary: secondary_of(&s.secondary),
            reference,
        },
        AttitudeLawKind::Inertial => AttitudeLaw::Inertial {
            q_body_to_eci: s
                .orientation
                .as_ref()
                .map_or(DEFAULT_INERTIAL_ORIENTATION, quat),
        },
    })
}

/// 副軸の基準の設定 → 基準（書かれていなければ `None` = 姿勢則の既定）。
fn reference_of(s: &AttitudeLawSetting) -> Result<Option<SecondaryReference>, IncompleteLaw> {
    s.secondary_reference
        .map(|kind| {
            Ok(match kind {
                AttitudeReferenceKind::Sun => SecondaryReference::Body(CentralBody::Sun),
                AttitudeReferenceKind::OrbitNormal => SecondaryReference::OrbitNormal,
                AttitudeReferenceKind::Velocity => SecondaryReference::Velocity,
                AttitudeReferenceKind::Body => SecondaryReference::Body(central_body(
                    s.secondary_target.ok_or(IncompleteLaw::SecondaryTarget)?,
                )),
            })
        })
        .transpose()
}
