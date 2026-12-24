//! 要求の Op のコマンド（`fune requirement add|set|rm`）。

use super::text::Cmd;
use crate::op::Op;
use fune_model::design::Requirement;
use fune_model::value::{Quantity, provenance_to_text, quantity_to_text};

/// 要求の Op のコマンド。該当しなければ None。
pub(super) fn requirement_op(op: &Op) -> Option<Vec<String>> {
    Some(vec![match op {
        Op::CreateRequirement { requirement } => requirement_cmd("add", requirement),
        Op::SetRequirement { requirement } => requirement_cmd("set", requirement),
        Op::RemoveRequirement { id } => Cmd::new(&["fune", "requirement", "rm", id]).done(),
        _ => return None,
    }])
}

/// `fune requirement add|set <ID> --statement … --quantity Mass --kind at_most --value "12 kg" …`
/// （旗は `fune_service` の `RequirementText` と 1 対 1）。
fn requirement_cmd(verb: &str, r: &Requirement) -> String {
    let q = |x: &Option<Quantity>| x.as_ref().map(quantity_to_text);
    // 量の出典（`from`）は量の文字列に書けないので、旗 `--<欄>-from` に JSON で渡す
    let from = |x: &Option<Quantity>| {
        x.as_ref()
            .and_then(|q| q.from.as_ref())
            .map(provenance_to_text)
    };
    let c = &r.constraint;
    let cases = (!r.quantify.cases.is_empty()).then(|| {
        r.quantify
            .cases
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>()
            .join(",")
    });
    let derives = (!r.derives_from.is_empty()).then(|| {
        r.derives_from
            .iter()
            .map(|d| d.as_str())
            .collect::<Vec<_>>()
            .join(",")
    });
    let all = r.quantify.all_cases.then_some("true");
    Cmd::new(&["fune", "requirement", verb, r.id.as_str()])
        .flag("statement", Some(&r.statement))
        .flag("statement-en", r.statement_en.as_deref())
        .flag("label", r.label.as_deref())
        .flag("quantity", Some(&r.quantity))
        .flag("source", r.source.as_ref().map(|s| s.as_str()))
        .flag("derives-from", derives.as_deref())
        .flag("kind", Some(c.kind.as_str()))
        .flag("value", q(&c.value).as_deref())
        .flag("value-from", from(&c.value).as_deref())
        .flag("tolerance", q(&c.tolerance).as_deref())
        .flag("tolerance-from", from(&c.tolerance).as_deref())
        .flag("min", q(&c.min).as_deref())
        .flag("min-from", from(&c.min).as_deref())
        .flag("max", q(&c.max).as_deref())
        .flag("max-from", from(&c.max).as_deref())
        .flag("cases", cases.as_deref())
        .flag("analysis", r.verify.analysis.as_deref())
        .flag("check", r.verify.check.as_deref())
        .flag("budget", r.verify.budget.map(|b| b.as_str()))
        .flag("input", r.input.map(|i| i.as_str()))
        .flag("all-cases", all)
        .done()
}
