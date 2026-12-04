//! 太陽電池の面を動かす関節（`[joint]`）の射影。太陽電池の面（役割 `solar_panel` の部品）ごとに、部品自身と取付の連鎖の祖先から
//! 関節を探し、有効な形態（`ctx.resolved`）の機体座標の軸・向ける方向にして解析の入力（`SolarJoint`）にする。
//!
//! 1 つの面の連鎖に関節が 2 つ以上あるとき（2 軸の追尾）は、この段階では計算しない。**どれか 1 つを黙って使うことはせず**、
//! 面と関節の ID を挙げて不足の入力（対応しない場合）として報告する。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::pose;
use fune_model::Target;
use sat_analysis::power::solar::{SolarJoint, SolarPanel};
use std::collections::BTreeMap;

/// 入力に載ったパネル `panels` を動かす関節（関節を持つ部品の ID 順）。
pub(super) fn solar_joints(
    ctx: &Context<'_>,
    panels: &[SolarPanel],
    m: &mut MissingInputs,
) -> Vec<SolarJoint> {
    let mut moved: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for panel in panels {
        let found = pose::moving_joints(ctx.resolved, &panel.id);
        match found.as_slice() {
            [] => {}
            [only] => moved.entry(only).or_default().push(panel.id.clone()),
            many => m.push(
                Target::Part {
                    id: panel.id.clone(),
                },
                format!(
                    "Solar panel `{}` has more than one joint on its mount chain ({}); chained joints (two-axis motion) are not supported yet, so no joint is applied",
                    panel.id,
                    many.join(", ")
                ),
            ),
        }
    }
    moved
        .into_iter()
        .filter_map(|(id, panels)| solar_joint(ctx, id, panels, m))
        .collect()
}

/// 関節 1 つ（部品 `id` の `[joint]`）→ 解析の入力。軸と向ける方向は部品の座標系から機体座標へ直す。
fn solar_joint(
    ctx: &Context<'_>,
    id: &str,
    panels: Vec<String>,
    m: &mut MissingInputs,
) -> Option<SolarJoint> {
    let (_, axis, law, range) = pose::joint_motion(ctx, id, m)?;
    Some(SolarJoint {
        id: id.to_owned(),
        axis,
        law,
        range,
        panels,
    })
}
