//! `structure.cone_clearance` の射影。円錐を持つもの（担い手）と、全部品の箱（[`super::boxes`]）、距離の上限の設定。
//!
//! どの部品がどの属性から円錐を持つかの表 [`CARRIERS`] と、部品座標での円錐の読み方（頂点・ノズルを含む）は [`super::part_cones`]
//! （3D の表示と共有する）で、ここは機体座標に直す（[`crate::pose::to_body`]）。置き場所は `ctx.resolved` から（形態を選べば、その配置で判定する）。
//! 軸や半頂角が書かれていない担い手は、不足入力にせず、そのまま解析へ渡して理由つきで一覧に残す。

use super::acknowledged::acknowledgements;
use super::joints::swept_joints;
use super::part_cones::{CARRIERS, part_cones};
use crate::body_boxes::{boxes, placed};
use crate::context::Context;
use crate::missing::MissingInputs;
use crate::pose::to_body;
use crate::quantity::setting_opt;
use fune_model::design::FindingKind;
use fune_model::design::setting_dims as dims;
use sat_analysis::structure::cone_clearance::{ConeCarrier, ConeClearanceInput};
use sat_analysis::structure::interference::InterferenceBox;
use sat_units::typed::Qty;

/// `structure.cone_clearance`: 全部品の箱と、表の担い手、距離の上限（`analysis/structure.toml` の `cone_clearance_range`。無ければ解析の既定）。
pub fn cone_clearance(ctx: &Context<'_>) -> Result<ConeClearanceInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let body = boxes(ctx);
    let range = ctx
        .design
        .analysis
        .structure
        .as_ref()
        .and_then(|s| s.cone_clearance_range.as_ref());
    let range = setting_opt(&dims::STRUCTURE_CONE_CLEARANCE_RANGE, &[], range, &mut m);
    let carriers = carriers(ctx, &mut m);
    let acknowledged = acknowledgements(ctx, FindingKind::ConeClearance);
    let joints = swept_joints(ctx, &mut m);
    m.finish(|| {
        Some(ConeClearanceInput {
            boxes: body.boxes.into_iter().map(InterferenceBox::from).collect(),
            unsized_parts: body.unsized_parts,
            carriers,
            range,
            acknowledged,
            joints,
        })
    })
}

/// 表の役割を持つ部品（ID の昇順。部品が複数の行に当てはまれば行ごと、ノズルを書いた噴流はノズルごとに 1 つ）。
fn carriers(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<ConeCarrier> {
    let mut out = Vec::new();
    for p in ctx.resolved.parts.values() {
        let Some(role) = p.role else { continue };
        let position = placed(ctx, p).position;
        for row in CARRIERS.iter().filter(|r| r.roles.contains(&role)) {
            // 軸や半頂角が無い担い手は不足入力にせず、解析が理由つきで一覧に残す（書かれているのに読めない頂点とノズルは `m` に残る）
            for cone in part_cones(ctx, p, row, m) {
                let to_body = |v| to_body(ctx.resolved, &p.id, v);
                out.push(ConeCarrier {
                    id: p.id.clone(),
                    kind: cone.kind,
                    nozzle: cone.nozzle,
                    position,
                    apex: cone.apex.map(|a| position + to_body(a)),
                    axis: cone.axis.map(to_body),
                    half_angle: cone.half_angle.map(Qty::from_raw),
                    mount_ancestors: ctx
                        .resolved
                        .mount_ancestors(&p.id)
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                });
            }
        }
    }
    out
}
