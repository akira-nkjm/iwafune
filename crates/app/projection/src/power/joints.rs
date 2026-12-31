//! 太陽電池の面と影の箱を動かす関節（`[joint]`）の射影。太陽電池の面（役割 `solar_panel` の部品）ごとに、部品自身と取付の連鎖の祖先から
//! 関節を探し、有効な形態（`ctx.resolved`）の機体座標の軸・向ける方向にして解析の入力（`SolarJoint`）にする。
//!
//! 1 つの面の連鎖に関節が 2 つ以上あるとき（2 軸の追尾）は、この段階では計算しない。**どれか 1 つを黙って使うことはせず**、
//! 面と関節の ID を挙げて不足の入力（対応しない場合）として報告する。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::pose;
use fune_model::Target;
use sat_analysis::power::orbit_generation::{OrbitGeneration, OrbitGenerationJointLimit};
use sat_analysis::power::solar::{JointLaws, SolarArray, SolarJoint, SolarJointMotion, SolarPanel};
use sat_analysis::spec::Analysis;
use sat_analysis::structure::external_geometry::ShadowingInput;
use sat_units::typed::Qty;
use std::collections::BTreeMap;

/// パネルまたは影の箱を動かす関節（関節を持つ部品の ID 順）。対象の取付の連鎖だけを読み、関係のない部品は読まない。
pub(super) fn solar_joints(
    ctx: &Context<'_>,
    panels: &[SolarPanel],
    shadowing: Option<&ShadowingInput>,
    m: &mut MissingInputs,
) -> Vec<SolarJoint> {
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

/// モード `mode` で `array` の則と違う関節の則。
pub(super) fn laws_in(
    ctx: &Context<'_>,
    mode: &str,
    array: &SolarArray,
    m: &mut MissingInputs,
) -> JointLaws {
    let written = array.joints.iter().map(|j| (&j.id, &j.law));
    pose::joint_laws_in(ctx, Some(mode), written, m)
}

/// 関節の角度と角速度への要求（`power.orbit_generation` の判定 `joint_angle_min`・`joint_angle_max`・`joint_rate_max`）。
/// 要求の無い関節は入れない。
pub(super) fn limits(ctx: &Context<'_>, array: &SolarArray) -> Vec<OrbitGenerationJointLimit> {
    let criterion = |key: String| ctx.criterion(OrbitGeneration::ID, &key).map(|c| c.si);
    array
        .joints
        .iter()
        .map(|j| OrbitGenerationJointLimit {
            id: j.id.clone(),
            min_angle: criterion(sat_checkkey::joint_angle_min(&j.id)).map(Qty::from_raw),
            max_angle: criterion(sat_checkkey::joint_angle_max(&j.id)).map(Qty::from_raw),
            max_rate: criterion(sat_checkkey::joint_rate_max(&j.id)).map(Qty::from_raw),
        })
        .filter(OrbitGenerationJointLimit::is_set)
        .collect()
}

/// 面や箱に関節が複数あれば不足入力とする。
fn single_joint<'a>(
    ctx: &Context<'a>,
    part: &'a str,
    kind: &str,
    m: &mut MissingInputs,
) -> Option<&'a str> {
    match pose::moving_joints(ctx.mounted(part), part).as_slice() {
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
    let max_rate = pose::joint_max_rate(ctx, id, m);
    let (pivot, axis, law, range) = pose::joint_motion(ctx, id, m)?;
    Some(SolarJoint {
        id: id.to_owned(),
        axis,
        law,
        range,
        max_rate: max_rate?,
        panels,
        motion: (!boxes.is_empty()).then_some(SolarJointMotion { pivot, boxes }),
    })
}
