//! 太陽電池の面と影の箱を動かす関節（`[joint]`）の射影。太陽電池の面（役割 `solar_panel` の部品）ごとに、部品自身と取付の連鎖の祖先から
//! 関節を探し、有効な形態（`ctx.resolved`）の機体座標の軸・向ける方向にして解析の入力（`SolarJoint`）にする。
//!
//! 1 つの面の連鎖に関節が 2 つ以上あるとき（2 軸の追尾）は、最も近い関節に面を付け、関節どうしを親でつなぐ（[`pose::joints_of`]）。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::pose;
use sat_analysis::joint::ThermalJoint;
use sat_analysis::power::orbit_generation::{OrbitGeneration, OrbitGenerationJointLimit};
use sat_analysis::power::solar::{JointLaws, SolarArray, SolarJoint, SolarJointMotion, SolarPanel};
use sat_analysis::spec::Analysis;
use sat_analysis::structure::external_geometry::ShadowingInput;
use sat_units::typed::Qty;
use std::collections::{BTreeMap, BTreeSet};

/// パネルまたは影の箱を動かす関節（親が子より先で、ほかは関節を持つ部品の ID 順）。対象の取付の連鎖だけを読み、関係のない部品は読まない。
pub(super) fn solar_joints(
    ctx: &Context<'_>,
    panels: &[SolarPanel],
    shadowing: Option<&ShadowingInput>,
    m: &mut MissingInputs,
) -> Vec<SolarJoint> {
    let panels: BTreeSet<&str> = panels.iter().map(|p| p.id.as_str()).collect();
    let boxes: BTreeSet<&str> = shadowing
        .filter(|s| s.is_enabled())
        .map(|s| s.boxes.iter().map(|b| b.id.as_str()).collect())
        .unwrap_or_default();
    let mut pending = pose::joints_of(ctx, panels.union(&boxes).copied().collect(), m);
    let mut ordered: Vec<ThermalJoint> = Vec::with_capacity(pending.len());
    // 親を読めなかった関節は入れない（不足入力は `joints_of` が記録する）
    while let Some(i) = pending.iter().position(|j| {
        let listed = |id: &String| ordered.iter().any(|o| o.id == *id);
        j.parent.as_ref().is_none_or(listed)
    }) {
        ordered.push(pending.remove(i));
    }
    let shadowed = with_boxes(&ordered, &boxes);
    ordered
        .into_iter()
        .map(|j| {
            let kept = |set: &BTreeSet<&str>| -> Vec<String> {
                let parts = j.parts.iter().filter(|p| set.contains(p.as_str()));
                parts.cloned().collect()
            };
            SolarJoint {
                panels: kept(&panels),
                motion: shadowed.contains(&j.id).then(|| SolarJointMotion {
                    pivot: j.pivot,
                    boxes: kept(&boxes),
                }),
                id: j.id,
                parent: j.parent,
                axis: j.axis,
                law: j.law,
                range: j.range,
                max_rate: j.max_rate,
            }
        })
        .collect()
}

/// 影の幾何を持たせる関節: 箱を動かす関節と、それと連鎖した関節（`joints` は親が子より先）。
fn with_boxes(joints: &[ThermalJoint], boxes: &BTreeSet<&str>) -> BTreeSet<String> {
    // 関節 → 連鎖の根の関節
    let mut roots: BTreeMap<&str, &str> = BTreeMap::new();
    for j in joints {
        let root = j.parent.as_ref().and_then(|p| roots.get(p.as_str()));
        let root = root.copied().unwrap_or(&j.id);
        roots.insert(&j.id, root);
    }
    let moving: BTreeSet<&str> = joints
        .iter()
        .filter(|j| j.parts.iter().any(|p| boxes.contains(p.as_str())))
        .filter_map(|j| roots.get(j.id.as_str()).copied())
        .collect();
    roots
        .iter()
        .filter(|(_, root)| moving.contains(*root))
        .map(|(id, _)| (*id).to_owned())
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
