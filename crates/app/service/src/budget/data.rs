//! データ量バジェットの保持期間と、解析で求めた保持量。

use super::{Uncounted, analysis_error};
use fune_projection::Context;
use fune_projection::malformed::checked;
use sat_analysis::budget::BudgetItem;
use sat_analysis::cdh::{DataBudgetInput, data_budget::stored_volume, data_volumes};
use sat_units::typed::{Information, Qty, Time};

/// 配分する部品ごとの保持量と、解析が報告する全体の保持量。
pub(super) struct Retained {
    pub items: Vec<BudgetItem>,
    pub total: Qty<Information>,
    pub retention: Qty<Time>,
}

pub(super) fn count(ctx: &Context<'_>) -> Result<Retained, Uncounted> {
    retained(&checked(ctx, fune_projection::cdh::data_volumes)?)
}

/// 読めないレートがあって保持量が出ないときの、読めたレートだけの保持量（下限）。ほかの入力も足りなければ None。
pub(super) fn count_readable(ctx: &Context<'_>) -> Result<Option<Retained>, Uncounted> {
    fune_projection::cdh::data_volumes_readable(ctx)
        .map(|input| retained(&input))
        .transpose()
}

fn retained(input: &DataBudgetInput) -> Result<Retained, Uncounted> {
    let out = data_volumes(input).map_err(analysis_error)?;
    let retention = input.retention();
    let items = out
        .parts
        .iter()
        .map(|p| {
            let daily = p.hk_per_day + p.mission_per_day;
            BudgetItem::counted(&p.part, stored_volume(daily, retention).value(), 1)
        })
        .collect();
    Ok(Retained {
        items,
        total: out.storage_required,
        retention,
    })
}
