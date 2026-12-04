//! 外部入熱に関わる部品（外面か影の箱）と、その部品を動かす関節を集める。

use crate::{context::Context, missing::MissingInputs, pose};
use sat_analysis::structure::external_geometry::ShadowingInput;
use sat_analysis::thermal::{ThermalJoint, network::ThermalSurface};
use std::collections::{BTreeMap, BTreeSet};

/// 関節を外面と影の箱に対応させる。取付の連鎖は `pose::moving_joints` が決める。
pub(super) fn joints(
    ctx: &Context<'_>,
    surfaces: &[ThermalSurface],
    shadowing: Option<&ShadowingInput>,
    m: &mut MissingInputs,
) -> Vec<ThermalJoint> {
    if !ctx.resolved.parts.values().any(|p| p.joint.is_some()) {
        return Vec::new();
    }
    let boxes = shadowing
        .filter(|s| s.is_enabled())
        .into_iter()
        .flat_map(|s| &s.boxes);
    let parts: BTreeSet<_> = surfaces
        .iter()
        .map(|s| s.id.as_str())
        .chain(boxes.map(|b| b.id.as_str()))
        .collect();
    let mut moved: BTreeMap<_, (Option<&str>, Vec<String>)> = BTreeMap::new();
    for part in parts {
        let chain = pose::moving_joints(ctx.resolved, part);
        for (i, &id) in chain.iter().enumerate() {
            let (_, attached) = moved
                .entry(id)
                .or_insert_with(|| (chain.get(i + 1).copied(), Vec::new()));
            if i == 0 {
                attached.push(part.to_owned());
            }
        }
    }
    moved
        .into_iter()
        .filter_map(|(id, (parent, parts))| {
            let (pivot, axis, law, range) = pose::joint_motion(ctx, id, m)?;
            Some(ThermalJoint {
                id: id.to_owned(),
                parent: parent.map(str::to_owned),
                pivot,
                axis,
                law,
                range,
                parts,
            })
        })
        .collect()
}
