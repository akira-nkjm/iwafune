//! 部品の関節 → `SetJoint`。打った軸・則・向ける方向・角度・範囲（`fune part joint`・`POST /ops/from_command` の `part_joint`）を
//! 読む。軸と方向はベクトル、角度は量、範囲は属性の範囲の値と同じ書き方（`"-180 .. 180 deg"`）で、読み方は `super::text`・
//! `fune_model::value`。関節を丸ごと置き換える（`--rm` で外す）。値の誤り（単位・零の軸・範囲の順など）は適用後の検査が拒む。

use super::text::{given, invalid, quantity_from_text, vector_from_text};
use crate::dto::JointText;
use crate::error::Result;
use fune_model::design::{Joint, JointLaw};
use fune_model::value::{Value, ValueType, value_from_text};
use fune_ops::Op;

/// `fune part joint` → `SetJoint`（関節を丸ごと置き換える。`remove` なら外す）。
pub fn joint_op(t: &JointText) -> Result<Op> {
    let part = t.part.trim().to_owned();
    let fields = [&t.axis, &t.law, &t.track, &t.angle, &t.range];
    if t.remove {
        if fields.iter().any(|f| given(f).is_some()) {
            return Err(invalid(
                "Give either the joint fields or --rm (remove the joint), not both",
            ));
        }
        return Ok(Op::SetJoint { part, joint: None });
    }
    let axis =
        given(&t.axis).ok_or_else(|| invalid("Give the rotation axis (--axis \"0 1 0\")"))?;
    let law = given(&t.law).ok_or_else(|| {
        invalid(format!(
            "Give the joint law (--law {})",
            <JointLaw as fune_model::enum_text::EnumText>::NAMES.join(" / ")
        ))
    })?;
    let law = law.parse::<JointLaw>().map_err(invalid)?;
    let range = match given(&t.range) {
        Some(text) => match value_from_text(text, ValueType::Range).map_err(invalid)? {
            Value::Range(r) => Some(r),
            _ => return Err(invalid(format!("Cannot read as a range: {text}"))),
        },
        None => None,
    };
    Ok(Op::SetJoint {
        part,
        joint: Some(Joint {
            axis: vector_from_text(axis)?,
            law,
            track: given(&t.track).map(vector_from_text).transpose()?,
            angle: given(&t.angle).map(quantity_from_text).transpose()?,
            range,
        }),
    })
}
