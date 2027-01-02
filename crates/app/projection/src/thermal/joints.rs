//! 外部入熱と内部の放射に関わる部品（外面・影の箱・形態係数の箱）を動かす関節を集める。

use crate::{context::Context, missing::MissingInputs, pose};
use sat_analysis::structure::external_geometry::ShadowingInput;
use sat_analysis::thermal::{
    ThermalJoint,
    network::{ThermalSurface, ThermalViewFactors},
};
use std::collections::BTreeSet;

/// 関節を外面・影の箱・形態係数の箱に対応させる。連鎖の集め方は `pose::joints_of`。
pub(super) fn joints(
    ctx: &Context<'_>,
    surfaces: &[ThermalSurface],
    shadowing: Option<&ShadowingInput>,
    view_factors: Option<&ThermalViewFactors>,
    m: &mut MissingInputs,
) -> Vec<ThermalJoint> {
    if !ctx.parts().any(|p| p.joint.is_some()) {
        return Vec::new();
    }
    let boxes = shadowing
        .filter(|s| s.is_enabled())
        .into_iter()
        .flat_map(|s| &s.boxes)
        .chain(view_factors.into_iter().flat_map(|v| &v.boxes));
    let parts: BTreeSet<_> = surfaces
        .iter()
        .map(|s| s.id.as_str())
        .chain(boxes.map(|b| b.id.as_str()))
        .collect();
    pose::joints_of(ctx, parts, m)
}
