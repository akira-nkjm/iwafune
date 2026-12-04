//! 太陽電池の面と影の箱を動かす関節（`[joint]`）の射影。太陽電池の面（役割 `solar_panel` の部品）ごとに、部品自身と取付の連鎖の祖先から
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
use sat_analysis::power::solar::{
    SolarJoint, SolarJointLaw, SolarJointMotion, SolarJointRange, SolarPanel,
};
use sat_analysis::structure::external_geometry::ShadowingInput;
use sat_astro::math::Vec3;
use sat_units::typed::Qty;
use std::collections::BTreeMap;

/// パネルまたは影の箱を動かす関節（関節を持つ部品の ID 順）。
pub(super) fn solar_joints(
    ctx: &Context<'_>,
    panels: &[SolarPanel],
    shadowing: Option<&ShadowingInput>,
    m: &mut MissingInputs,
) -> Vec<SolarJoint> {
    if !ctx.resolved.parts.values().any(|p| p.joint.is_some()) {
        return Vec::new();
    }
    let mut parts: BTreeMap<&str, (bool, bool)> = panels
        .iter()
        .map(|p| (p.id.as_str(), (true, false)))
        .collect();
    if let Some(shadowing) = shadowing.filter(|s| s.is_enabled()) {
        for b in &shadowing.boxes {
            parts.entry(&b.id).or_default().1 = true;
        }
    }
    let mut moved: BTreeMap<&str, (Vec<String>, Vec<String>)> = BTreeMap::new();
    for (part, (panel, shadow_box)) in parts {
        let kind = if panel { "Solar panel" } else { "Shadow box" };
        if let Some(id) = single_joint(ctx, part, kind, m) {
            let (panels, boxes) = moved.entry(id).or_default();
            if panel {
                panels.push(part.to_owned());
            }
            if shadow_box {
                boxes.push(part.to_owned());
            }
        }
    }
    moved
        .into_iter()
        .filter_map(|(id, (panels, boxes))| solar_joint(ctx, id, panels, boxes, m))
        .collect()
}

/// 面や箱に関節が複数あれば不足入力とする。
fn single_joint<'a>(
    ctx: &Context<'a>,
    part: &'a str,
    kind: &str,
    m: &mut MissingInputs,
) -> Option<&'a str> {
    match pose::moving_joints(ctx.resolved, part).as_slice() {
        [] => None,
        [only] => Some(*only),
        many => {
            m.push(
                Target::Part { id: part.to_owned() },
                format!(
                    "{kind} `{part}` has more than one joint on its mount chain ({}); chained joints are not supported",
                    many.join(", ")
                ),
            );
            None
        }
    }
}

/// 関節 1 つ（部品 `id` の `[joint]`）→ 解析の入力。軸と向ける方向は部品の座標系から機体座標へ直す。
fn solar_joint(
    ctx: &Context<'_>,
    id: &str,
    panels: Vec<String>,
    boxes: Vec<String>,
    m: &mut MissingInputs,
) -> Option<SolarJoint> {
    let joint: &JointSi = ctx.resolved.parts.get(id)?.joint.as_ref()?;
    let (pivot, orientation) = pose::body_pose(ctx.resolved, id)?;
    let body = |[x, y, z]: [f64; 3]| orientation.rotate(Vec3::new(x, y, z));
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
        motion: (!boxes.is_empty()).then_some(SolarJointMotion { pivot, boxes }),
    })
}
