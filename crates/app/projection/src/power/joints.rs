//! 太陽電池の面を動かす関節（`[joint]`）の射影。太陽電池の面（役割 `solar_panel` の部品）ごとに、部品自身と取付の連鎖の祖先から
//! 関節を探し、有効な形態（`ctx.resolved`）の機体座標の軸・向ける方向にして解析の入力（`SolarJoint`）にする。
//!
//! 1 つの面の連鎖に関節が 2 つ以上あるとき（2 軸の追尾）は、この段階では計算しない。**どれか 1 つを黙って使うことはせず**、
//! 面と関節の ID を挙げて不足の入力（対応しない場合）として報告する。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::pose;
use fune_model::Target;
use fune_model::design::JointLaw;
use fune_model::resolve::JointSi;
use sat_analysis::power::solar::{SolarJoint, SolarJointLaw, SolarJointRange, SolarPanel};
use sat_astro::math::Vec3;
use sat_units::typed::Qty;
use std::collections::BTreeMap;

/// 入力に載ったパネル `panels` を動かす関節（関節を持つ部品の ID 順）。
pub(super) fn solar_joints(
    ctx: &Context<'_>,
    panels: &[SolarPanel],
    m: &mut MissingInputs,
) -> Vec<SolarJoint> {
    let mut moved: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for panel in panels {
        let found = chain_joints(ctx, &panel.id);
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

/// パネルの部品とその取付の祖先のうち、関節を持つ部品の ID（近いほうから）。
fn chain_joints<'a>(ctx: &'a Context<'_>, part: &'a str) -> Vec<&'a str> {
    std::iter::once(part)
        .chain(ctx.resolved.mount_ancestors(part))
        .filter(|id| {
            ctx.resolved
                .parts
                .get(*id)
                .is_some_and(|p| p.joint.is_some())
        })
        .collect()
}

/// 関節 1 つ（部品 `id` の `[joint]`）→ 解析の入力。軸と向ける方向は部品の座標系から機体座標へ直す。
fn solar_joint(
    ctx: &Context<'_>,
    id: &str,
    panels: Vec<String>,
    m: &mut MissingInputs,
) -> Option<SolarJoint> {
    let joint: &JointSi = ctx.resolved.parts.get(id)?.joint.as_ref()?;
    let body = |v: [f64; 3]| pose::to_body(ctx.resolved, id, Vec3::new(v[0], v[1], v[2]));
    let law = match joint.law {
        JointLaw::SunTracking => SolarJointLaw::SunTracking {
            track: body(m.need(
                joint.track,
                Target::Part { id: id.to_owned() },
                "A sun_tracking joint needs `track` (the part-frame direction to turn toward the Sun)",
            )?),
        },
        JointLaw::Fixed => SolarJointLaw::Fixed {
            angle: Qty::from_raw(joint.angle),
        },
    };
    Some(SolarJoint {
        id: id.to_owned(),
        axis: body(joint.axis),
        law,
        range: joint.range.map(|[min, max]| SolarJointRange {
            min: Qty::from_raw(min),
            max: Qty::from_raw(max),
        }),
        panels,
    })
}
