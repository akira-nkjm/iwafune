//! 関節の角度と角速度の要求の判定（`joint_angle_min:<部品>`・`joint_angle_max:<部品>`・`joint_rate_max:<部品>`）。
//! 値は時系列の関節の角度（全サンプル）の最小・最大と、サンプルの間の角速度の最大（[`JointAngleSummary`]）。

use super::OrbitGenerationInput;
use crate::power::solar::JointAngleSummary;
use crate::spec::{AnalysisError, Check, Verdict, quantity_text};
use sat_units::typed::{Angle, AngularVelocity, Qty};
use serde::{Deserialize, Serialize};

/// 等しい角度・角速度を丸め誤差で違反にしないための、基準を超えてよい量 [rad]・[rad/s]。
const TOLERANCE: f64 = 1e-9;

/// 関節 1 つの角度と角速度への要求。省いた欄は判定しない。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OrbitGenerationJointLimit {
    /// 関節を持つ部品の ID（`array.joints` の ID）
    pub id: String,
    /// 角度の下限
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub min_angle: Option<Qty<Angle>>,
    /// 角度の上限
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub max_angle: Option<Qty<Angle>>,
    /// 角速度の大きさの上限
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub max_rate: Option<Qty<AngularVelocity>>,
}

impl OrbitGenerationJointLimit {
    /// どれかの要求があるか。
    pub fn is_set(&self) -> bool {
        self.min_angle.is_some() || self.max_angle.is_some() || self.max_rate.is_some()
    }
}

/// 要求の関節が入力にあり、値が有限であることを確かめる。
pub(super) fn validate(input: &OrbitGenerationInput) -> Result<(), AnalysisError> {
    for limit in &input.joint_limits {
        let bad = |what: &str| {
            Err(AnalysisError::InvalidInput(format!(
                "The limit of joint {} {what}",
                limit.id
            )))
        };
        if !input.array.joints.iter().any(|j| j.id == limit.id) {
            return bad("names no joint of the array");
        }
        let values = [
            limit.min_angle.map(Qty::value),
            limit.max_angle.map(Qty::value),
            limit.max_rate.map(Qty::value),
        ];
        if values.into_iter().flatten().any(|v| !v.is_finite()) {
            return bad("must be finite");
        }
    }
    Ok(())
}

/// 要求のある関節の判定。
pub(super) fn checks(
    limits: &[OrbitGenerationJointLimit],
    angles: &[JointAngleSummary],
) -> Vec<Check> {
    let mut out = Vec::new();
    for limit in limits {
        let Some(used) = angles.iter().find(|a| a.id == limit.id) else {
            continue;
        };
        let id = &limit.id;
        if let Some(min) = limit.min_angle {
            out.push(check(
                (sat_checkkey::joint_angle_min(id), "Smallest joint angle"),
                used.min.value() - min.value(),
                format!(
                    "{id}: smallest angle {} (at least {} required)",
                    quantity_text::<Angle>(used.min.value()),
                    quantity_text::<Angle>(min.value())
                ),
            ));
        }
        if let Some(max) = limit.max_angle {
            out.push(check(
                (sat_checkkey::joint_angle_max(id), "Largest joint angle"),
                max.value() - used.max.value(),
                format!(
                    "{id}: largest angle {} (at most {} allowed)",
                    quantity_text::<Angle>(used.max.value()),
                    quantity_text::<Angle>(max.value())
                ),
            ));
        }
        if let (Some(max), Some(peak)) = (limit.max_rate, used.peak_rate) {
            out.push(check(
                (sat_checkkey::joint_rate_max(id), "Largest joint rate"),
                max.value() - peak.value(),
                format!(
                    "{id}: largest rate between samples {} (at most {} allowed)",
                    quantity_text::<AngularVelocity>(peak.value()),
                    quantity_text::<AngularVelocity>(max.value())
                ),
            ));
        }
    }
    out
}

fn check((key, label): (String, &str), margin: f64, message: String) -> Check {
    let margin = if margin.abs() <= TOLERANCE {
        0.0
    } else {
        margin
    };
    Check::new(&key, label, Verdict::from_ok(margin >= 0.0), message).with_margin(margin)
}
