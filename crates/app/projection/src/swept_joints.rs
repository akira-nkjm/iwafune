//! 干渉と円錐の遮りが可動範囲を走査する関節（[`swept_joints`]）。**どの部品を関節が動かすかは `pose::moving_joints`、
//! 支点・軸・角度の則・範囲は `pose::joint_motion` が決める**（ここは、その結果を走査の入力の型に詰め替えるだけ）。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::pose;
use sat_analysis::power::solar::SolarJointLaw;
use sat_analysis::structure::joint_range::SweptJoint;
use std::collections::BTreeMap;

/// 設計の関節（`[joint]` を持つ部品の ID 順）。動かす部品が無い関節も返す（解析が、箱を動かさない関節を除く）。
/// 関節が 1 つも無ければ空（入力の JSON は変わらない）。追尾の関節（`sun_tracking`・`station_tracking`）は範囲を走査し（範囲が無ければ全周）、
/// `fixed` の関節は書かれた角度の 1 つだけを見る。
pub fn swept_joints(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<SweptJoint> {
    let mut moves: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for p in ctx.parts() {
        for joint in pose::moving_joints(ctx.mounted(&p.id), &p.id) {
            moves.entry(joint).or_default().push(p.id.clone());
        }
    }
    moves
        .into_iter()
        .filter_map(|(id, moves)| {
            let (pivot, axis, law, range) = pose::joint_motion(ctx, id, m)?;
            Some(SweptJoint {
                id: id.to_owned(),
                axis: pose::unit_axis(id, axis, m)?,
                pivot,
                range: range.map(|r| [r.min, r.max]),
                fixed_angle: match law {
                    SolarJointLaw::Fixed { angle } => Some(angle),
                    SolarJointLaw::SunTracking { .. } | SolarJointLaw::StationTracking { .. } => {
                        None
                    }
                },
                moves,
            })
        })
        .collect()
}
