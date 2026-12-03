//! 乾燥時の質量特性の射影。姿勢系と推進系もこの入力を共有する。

use crate::body_boxes::placed;
use crate::context::Context;
use crate::missing::MissingInputs;
use crate::quantity::qty_opt;
use fune_model::Target;
use fune_model::design::BudgetKind;
use sat_analysis::structure::mass_properties::{MassPropertiesItem, MassPropertiesSummary};
use sat_analysis::structure::{MassPropertiesInput, mass_properties as compute};
use sat_units::typed::{Mass, Qty};

/// 質量を持つ部品の質量特性の項目（位置は取付をたどった機体座標の部品原点。外形 `size` があれば箱として慣性を足す）。
pub fn items(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<MassPropertiesItem> {
    let mut out = Vec::new();
    for p in ctx.resolved.parts.values() {
        // 1 個あたりの質量と員数を渡す（員数を掛けるのは解析）。
        let Some(mass) = crate::parts::mass_or_missing(ctx, p, m) else {
            continue;
        };
        let at = placed(ctx, p);
        out.push(MassPropertiesItem {
            id: at.id,
            mass: Qty::from_raw(mass),
            count: p.count_or_one(),
            position: at.position,
            size: at.size,
            orientation: Some(at.orientation),
            inertia: None,
        });
    }
    if out.is_empty() {
        m.push(Target::any_part("mass"), "No part with a mass");
    }
    out
}

/// `structure.mass_properties`
pub fn mass_properties(ctx: &Context<'_>) -> Result<MassPropertiesInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let items = items(ctx, &mut m);
    let limit = ctx.budget_limit(BudgetKind::Mass);
    let target = Target::requirement(
        limit.as_ref().map_or("", |c| c.requirement.as_str()),
        Some("constraint.value"),
    );
    let max_mass = qty_opt::<Mass>(limit.as_ref().map(|c| &c.value), target, &mut m);
    m.finish(|| {
        Some(MassPropertiesInput {
            items,
            max_mass,
            com_box: None,
        })
    })
}

/// 機体の質量特性（姿勢の解析に慣性を渡すため）。計算は `sat_analysis::structure::mass_properties`。
pub fn summary(ctx: &Context<'_>, m: &mut MissingInputs) -> Option<MassPropertiesSummary> {
    let items = items(ctx, m);
    match compute(&items) {
        Ok(s) => Some(s),
        Err(e) => {
            let target = Target::any_part("mass");
            m.push(target, format!("Cannot compute the mass properties ({e})"));
            None
        }
    }
}
