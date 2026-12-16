//! 姿勢則の設定（`analysis/aocs.toml` の `[law.<モード>]` とフェーズの `[law.<モード>]`）。serde の形がそのままファイルの形。
//!
//! 種類（`law`）は 4 つ。太陽指向・ナディア指向・天体指向は 2 軸の合わせ込み（主軸 `axis` を向け先へ、副軸 `secondary` を基準へ）、
//! 慣性固定は `orientation` だけ。副軸を合わせる基準は `secondary_reference`（省略時は姿勢則ごとの既定。
//! `sat_astro::attitude::AttitudeLaw::secondary_reference`）。副軸の欄の名前は、ナディア指向だけ従来どおり `along_track`
//! （基準を速度方向以外にしても名前は変えない。既存のファイルの意味を変えないため）、ほかは `secondary`。
//! 設定 → `sat_astro::attitude::AttitudeLaw` は fune-projection の `law_of`。

use crate::design::conditions::CentralBodyKind;
use crate::enum_text::enum_text;
use crate::value::{Quaternion, SettingValue, Vector3};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

enum_text! {
    /// 姿勢則の種類（sat_astro::attitude::AttitudeLaw に射影する）。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
    pub enum AttitudeLawKind: "attitude law kind" {
        SunPointing = "sun_pointing",
        NadirPointing = "nadir_pointing",
        BodyPointing = "body_pointing",
        Inertial = "inertial",
    }
}

enum_text! {
    /// 副軸を合わせる基準の種類（`secondary_reference`。`body` は `secondary_target` の天体）。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
    pub enum AttitudeReferenceKind: "attitude reference" {
        Sun = "sun",
        OrbitNormal = "orbit_normal",
        Velocity = "velocity",
        Body = "body",
    }
}

/// モードごとの姿勢則。軸は機体座標の単位ベクトル。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct AttitudeLawSetting {
    pub law: AttitudeLawKind,
    /// body_pointing で主軸を向ける天体（太陽指向は太陽、ナディア指向は軌道の中心天体に固定）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<CentralBodyKind>,
    /// 向け先（太陽・中心天体・`target`）に向ける軸
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<Vector3>,
    /// 副軸（基準にできるだけ合わせる軸。sun_pointing・body_pointing）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary: Option<Vector3>,
    /// nadir_pointing の副軸（基準にできるだけ合わせる軸。名前は従来のまま）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along_track: Option<Vector3>,
    /// 副軸を合わせる基準（省略時は、sun_pointing は軌道面の法線、nadir_pointing・body_pointing は速度方向）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_reference: Option<AttitudeReferenceKind>,
    /// `secondary_reference = "body"` のときの天体
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_target: Option<CentralBodyKind>,
    /// inertial の機体 → ECI の回転
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<Quaternion>,
}

/// 姿勢則の設定の矛盾（`check` が警告にする）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LawProblem {
    /// 問題の欄（`target` など）
    pub key: &'static str,
    pub message: String,
}

impl AttitudeLawSetting {
    /// 欄の名前 → 値の形の見本（まだ書かれていない欄を文字列から読むときの型だけに使う。既定値ではない）。
    pub fn field_shape(field: &str) -> Option<crate::value::SettingValue> {
        match field {
            "axis" | "secondary" | "along_track" => {
                Some(SettingValue::Vector(Vector3::unitless(0.0, 0.0, 0.0)))
            }
            "orientation" => Some(SettingValue::Quaternion(Quaternion::IDENTITY)),
            _ => None,
        }
    }

    /// 欄の矛盾（種類に合わない欄・足りない欄・向け先と基準が同じ天体）。**この検査はここだけ**（解析の設定とフェーズの上書きが共通に使う）。
    pub fn problems(&self) -> Vec<LawProblem> {
        let mut out = Vec::new();
        let mut add = |key: &'static str, message: String| out.push(LawProblem { key, message });
        let two_axis = self.law != AttitudeLawKind::Inertial;
        let kind = self.law.to_string();
        if self.law == AttitudeLawKind::BodyPointing {
            if self.target.is_none() {
                add(
                    "target",
                    "`target` (the body to point at) is required for body_pointing".into(),
                );
            }
        } else if self.target.is_some() {
            add(
                "target",
                format!("`target` is used only by body_pointing, not by {kind}"),
            );
        }
        let nadir = self.law == AttitudeLawKind::NadirPointing;
        // 種類が読まない軸と回転（黙って無視されないよう知らせる）
        for (key, written, used) in [
            ("axis", self.axis.is_some(), two_axis),
            ("secondary", self.secondary.is_some(), two_axis && !nadir),
            ("along_track", self.along_track.is_some(), nadir),
            ("orientation", self.orientation.is_some(), !two_axis),
        ] {
            if written && !used {
                add(key, format!("`{key}` is not used by {kind}"));
            }
        }
        if !two_axis {
            for (key, written) in [
                ("secondary_reference", self.secondary_reference.is_some()),
                ("secondary_target", self.secondary_target.is_some()),
            ] {
                if written {
                    add(key, format!("`{key}` is not used by {kind}"));
                }
            }
        }
        if two_axis {
            self.reference_problems(&mut add);
        }
        out
    }

    /// `secondary_reference` と `secondary_target` の組と、向け先と同じ天体を基準にしていないこと。
    fn reference_problems(&self, add: &mut impl FnMut(&'static str, String)) {
        let reference = self.secondary_reference;
        match (reference, self.secondary_target) {
            (Some(AttitudeReferenceKind::Body), None) => add(
                "secondary_target",
                "`secondary_target` (the body) is required when `secondary_reference` is \"body\""
                    .into(),
            ),
            (r, Some(_)) if r != Some(AttitudeReferenceKind::Body) => add(
                "secondary_target",
                "`secondary_target` is used only when `secondary_reference` is \"body\"".into(),
            ),
            _ => {}
        }
        let primary = match self.law {
            AttitudeLawKind::SunPointing => Some(CentralBodyKind::Sun),
            AttitudeLawKind::BodyPointing => self.target,
            _ => None,
        };
        let secondary = match reference {
            Some(AttitudeReferenceKind::Sun) => Some(CentralBodyKind::Sun),
            Some(AttitudeReferenceKind::Body) => self.secondary_target,
            _ => None,
        };
        if primary.is_some() && primary == secondary {
            add(
                "secondary_reference",
                "The secondary reference points at the same body as the primary axis, so it cannot orient the secondary axis"
                    .into(),
            );
        }
    }
}
