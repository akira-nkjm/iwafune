//! バジェットが「失敗」かどうかの判定（`fune budget` の終了コード）。HTTP は判定を `BudgetView` のまま返すので、この関数は CLI が使う。

use crate::dto::{BudgetPropellant, BudgetView, NotVerifiedReason};
use sat_analysis::spec::Verdict;

/// バジェットが失敗か: 入力が足りない、乾燥・推薬込みの合計が違反、または入力不足や解析の失敗で推薬（RCS でのアンロードの分を含む）を数えられない。
/// 警告は失敗にしない。`--json` でも表でも同じ判定を使う。
pub fn fails(b: &BudgetView) -> bool {
    let wet = match &b.propellant {
        Some(BudgetPropellant::Counted { wet, .. }) => wet.verdict,
        _ => None,
    };
    !b.missing.is_empty()
        || b.verdict == Some(Verdict::Violation)
        || wet == Some(Verdict::Violation)
        || propellant_gap(b).is_some()
}

/// 推薬を数えられなかった理由。推進系が無ければ不足にはならない。
pub(crate) fn propellant_gap(b: &BudgetView) -> Option<(NotVerifiedReason, String)> {
    match &b.propellant {
        Some(BudgetPropellant::Missing { missing }) => {
            let paths: Vec<_> = missing.iter().map(|m| m.path.as_str()).collect();
            Some((
                NotVerifiedReason::MissingInputs,
                format!("The propellant analysis needs {}", paths.join(", ")),
            ))
        }
        Some(BudgetPropellant::Failed { message }) => Some((
            NotVerifiedReason::Failed,
            format!("The propellant analysis failed ({message})"),
        )),
        Some(BudgetPropellant::Counted {
            uncounted_unloading: Some(u),
            ..
        }) => Some((NotVerifiedReason::MissingInputs, u.message())),
        Some(BudgetPropellant::Counted { .. } | BudgetPropellant::NoPropulsion) | None => None,
    }
}
