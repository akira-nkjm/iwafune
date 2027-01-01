//! 部品の関節 → `SetJoint`、形態かモードの則の上書き → `SetJointOverride`。打った軸・則・向ける方向・角度・範囲・角速度の上限（`fune part joint`・
//! `POST /ops/from_command` の `part_joint`）を読む。軸と方向はベクトル、角度と角速度の上限は量、範囲は属性の範囲の値と同じ書き方
//! （`"-180 .. 180 deg"`）で、読み方は `super::text`・`fune_model::value`。どちらも丸ごと置き換える（`--rm` で外す）。
//! 値の誤り（単位・零の軸・範囲の順など）は適用後の検査が拒む。

use super::text::{given, invalid, quantity_from_text, vector_from_text};
use crate::dto::JointText;
use crate::error::Result;
use fune_model::design::{Joint, JointLaw, JointOverride, JointOverrideSite};
use fune_model::value::{RangeValue, Value, ValueType, value_from_text};
use fune_ops::Op;

/// `fune part joint` → `SetJoint`（関節を丸ごと置き換える。`remove` なら外す）か、`configuration`・`mode` があれば `SetJointOverride`。
pub fn joint_op(t: &JointText) -> Result<Op> {
    let part = t.part.trim().to_owned();
    let site = override_site(t)?;
    if t.remove {
        let fields = [&t.axis, &t.law, &t.track, &t.angle, &t.range, &t.max_rate];
        if fields.iter().any(|f| given(f).is_some()) {
            return Err(invalid(
                "Give either the joint fields or --rm (remove the joint), not both",
            ));
        }
        return Ok(match site {
            Some(site) => Op::SetJointOverride {
                part,
                site,
                joint: None,
            },
            None => Op::SetJoint { part, joint: None },
        });
    }
    if let Some(site) = site {
        if [&t.axis, &t.range, &t.max_rate]
            .iter()
            .any(|f| given(f).is_some())
        {
            return Err(invalid(
                "An override changes only the law (--law, --track, --angle). The axis, the range and the drive rate limit are those of the part: change them without --configuration and --mode",
            ));
        }
        let joint = Some(JointOverride {
            law: law(t)?,
            track: given(&t.track).map(vector_from_text).transpose()?,
            angle: given(&t.angle).map(quantity_from_text).transpose()?,
        });
        return Ok(Op::SetJointOverride { part, site, joint });
    }
    let axis =
        given(&t.axis).ok_or_else(|| invalid("Give the rotation axis (--axis \"0 1 0\")"))?;
    Ok(Op::SetJoint {
        part,
        joint: Some(Joint {
            law: law(t)?,
            axis: vector_from_text(axis)?,
            track: given(&t.track).map(vector_from_text).transpose()?,
            angle: given(&t.angle).map(quantity_from_text).transpose()?,
            range: range(t)?,
            max_rate: given(&t.max_rate).map(quantity_from_text).transpose()?,
        }),
    })
}

/// 上書きを書く場所（形態かモード。どちらも省けば部品の関節）。空の ID は省いたことにせず、誤りにする
/// （`--mode "" --rm` で部品の関節を外さない）。
fn override_site(t: &JointText) -> Result<Option<JointOverrideSite>> {
    for (flag, id) in [("--configuration", &t.configuration), ("--mode", &t.mode)] {
        if id.is_some() && given(id).is_none() {
            return Err(invalid(format!("{flag} needs an ID")));
        }
    }
    match (given(&t.configuration), given(&t.mode)) {
        (Some(_), Some(_)) => Err(invalid("Give at most one of --configuration and --mode")),
        (Some(c), None) => Ok(Some(JointOverrideSite::Configuration(c.to_owned()))),
        (None, Some(m)) => Ok(Some(JointOverrideSite::Mode(m.to_owned()))),
        (None, None) => Ok(None),
    }
}

fn law(t: &JointText) -> Result<JointLaw> {
    let law = given(&t.law).ok_or_else(|| {
        invalid(format!(
            "Give the joint law (--law {})",
            <JointLaw as fune_model::enum_text::EnumText>::NAMES.join(" / ")
        ))
    })?;
    law.parse::<JointLaw>().map_err(invalid)
}

fn range(t: &JointText) -> Result<Option<RangeValue>> {
    let Some(text) = given(&t.range) else {
        return Ok(None);
    };
    match value_from_text(text, ValueType::Range).map_err(invalid)? {
        Value::Range(r) => Ok(Some(r)),
        _ => Err(invalid(format!("Cannot read as a range: {text}"))),
    }
}
