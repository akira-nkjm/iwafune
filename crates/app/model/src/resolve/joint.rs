//! 関節（`[joint]`）の SI への換算。**関節の単位換算はここだけ**（角度は rad）。読めない値は 0 とみなす（`check` が報告する）。

use super::JointSi;
use crate::design::{Joint, JointLaw};
use crate::value::units::to_si;

/// 角度を省略した関節の実効角度 [rad]（解析の換算も `check` の範囲検査もこれを使う）。
pub const DEFAULT_ANGLE_RAD: f64 = 0.0;

/// 書かれた関節 → SI（軸・`track` は書かれたまま、角度と範囲は rad）。
pub fn joint_si(joint: &Joint) -> JointSi {
    let rad = |value: f64, unit: &str| to_si(value, unit).unwrap_or(0.0);
    JointSi {
        axis: [joint.axis.x, joint.axis.y, joint.axis.z],
        law: joint.law,
        track: joint.track.as_ref().map(|t| [t.x, t.y, t.z]),
        angle: joint
            .angle
            .as_ref()
            .map_or(DEFAULT_ANGLE_RAD, |a| rad(a.value, &a.unit)),
        range: joint
            .range
            .as_ref()
            .map(|r| [rad(r.min, &r.unit), rad(r.max, &r.unit)]),
    }
}

impl JointSi {
    /// 太陽追尾の関節か（`track` が無ければ向ける方向が無いので追尾できない。`check` の誤り）。
    pub fn tracks_sun(&self) -> bool {
        self.law == JointLaw::SunTracking && self.track.is_some()
    }
}
