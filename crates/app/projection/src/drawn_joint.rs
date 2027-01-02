//! 3D に描く関節（支点・軸・可動範囲・固定角）。座標変換と有効な則は解析と同じ [`joint_motion`](crate::pose) から取る。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::pose::joint_motion;
use sat_analysis::joint::{SolarJointLaw, fixed_angle_allowed};
use sat_astro::math::Vec3;

/// 書かれた姿勢（角度 0）の機体座標での関節。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawnJoint {
    /// 支点 [m]
    pub pivot: Vec3,
    /// 回転軸（単位ベクトル。右ねじの向きが正）
    pub axis: Vec3,
    /// 可動範囲 [rad]（無ければ制限なし）
    pub range: Option<[f64; 2]>,
    /// `fixed` の角度 [rad]（追尾の則は `None`）
    pub fixed_angle: Option<f64>,
}

/// 部品 `id` の関節。則は文脈の形態のもの（モードの上書きは使わない）。関節が無いか、値が読めない・軸がゼロ・固定角が範囲の外なら
/// `None`（誤りは `fune check` が示す）。
pub fn drawn_joint(ctx: &Context<'_>, id: &str) -> Option<DrawnJoint> {
    let ctx = ctx.with_joint_mode(None);
    let (pivot, axis, law, range) = joint_motion(&ctx, id, &mut MissingInputs::new())?;
    let fixed_angle = match law {
        SolarJointLaw::Fixed { angle } => {
            Some(fixed_angle_allowed(angle, range).then(|| angle.value())?)
        }
        SolarJointLaw::SunTracking { .. } | SolarJointLaw::StationTracking { .. } => None,
    };
    Some(DrawnJoint {
        pivot,
        axis: axis.normalized()?,
        range: range.map(|r| [r.min.value(), r.max.value()]),
        fixed_angle,
    })
}
