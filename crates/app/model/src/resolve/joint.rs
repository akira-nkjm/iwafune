//! 関節（`[joint]`）の SI への換算。**関節の単位換算はここだけ**（角度は rad、角速度は rad/s）。読めない値は 0 とみなさず、
//! 読めないと分かる形で残す（`check` が報告し、射影が不足入力にする）。

use super::{JointRateLimit, JointSi, JointTravel};
use crate::design::{Joint, JointLaw};
use crate::value::units::expect_dimension;

/// 角度を省略した関節の実効角度 [rad]（解析の換算も `check` の範囲検査もこれを使う）。
pub const DEFAULT_ANGLE_RAD: f64 = 0.0;

/// 書かれた関節 → SI（軸・`track` は書かれたまま、角度と範囲は rad、角速度の上限は rad/s）。
pub fn joint_si(joint: &Joint) -> JointSi {
    let angle_unit = |unit: &str| expect_dimension(unit, "Angle").ok();
    JointSi {
        axis: [joint.axis.x, joint.axis.y, joint.axis.z],
        law: joint.law,
        track: joint.track.as_ref().map(|t| [t.x, t.y, t.z]),
        angle: joint.angle.as_ref().map_or(Some(DEFAULT_ANGLE_RAD), |a| {
            angle_unit(&a.unit).map(|u| u.to_si(a.value))
        }),
        range: match &joint.range {
            None => JointTravel::Free,
            Some(r) => angle_unit(&r.unit).map_or(JointTravel::Unreadable, |u| {
                JointTravel::Range([u.to_si(r.min), u.to_si(r.max)])
            }),
        },
        max_rate: match &joint.max_rate {
            None => JointRateLimit::Unlimited,
            Some(q) => expect_dimension(&q.unit, "AngularVelocity")
                .ok()
                .map(|u| u.to_si(q.value))
                .filter(|r| r.is_finite() && *r > 0.0)
                .map_or(JointRateLimit::Unreadable, JointRateLimit::Limit),
        },
    }
}

impl JointSi {
    /// 太陽追尾の関節か（`track` が無ければ向ける方向が無いので追尾できない。`check` の誤り）。
    pub fn tracks_sun(&self) -> bool {
        self.law == JointLaw::SunTracking && self.track.is_some()
    }
}
