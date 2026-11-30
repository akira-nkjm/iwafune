//! 質量バジェットのハーネス暫定見積もり。

use super::analysis_error;
use crate::error::Result;
use fune_model::design::Design;
use sat_analysis::budget::{BudgetItem, counted_total};

/// ハーネスの記録が無いときだけ、成長余裕前の部品質量に方針の割合を掛ける。
pub(super) fn allowance(design: &Design, parts: &[BudgetItem]) -> Result<Option<BudgetItem>> {
    let fraction = design.budget.policy.harness.allowance;
    if !design.harnesses.is_empty() || fraction == 0.0 {
        return Ok(None);
    }
    let bare = counted_total(parts).map_err(analysis_error)?;
    Ok((bare > 0.0).then(|| BudgetItem::counted("Harness allowance", bare * fraction, 1)))
}
