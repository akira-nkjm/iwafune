//! 要求（`requirements/<ID>.toml`）の検査: 文・量の次元・制約の形と値の次元、量化のケースの参照、確かめる先（解析・バジェット）。
//! 出典の参照は `sources` が見る。解析の判定のキーは解析が実行のたびに作る文字列なので、ここでは見ず、適合表を作るときに確かめる。

use super::Ctx;
use super::values::check_quantity_dimension;
use crate::design::{
    ANALYSIS_IDS, Constraint, ConstraintKind, Design, EntityKey, Requirement, TOOL_PREFIX,
    Verification, declared_for_requirement,
};
use crate::target::Target;
use crate::value::units::parse_dimension_name;

pub(super) fn check_requirements(ctx: &mut Ctx) {
    let design = ctx.design;
    for r in design.requirements.values() {
        let entity = EntityKey::Requirement(r.id.to_string());
        if r.statement.trim().is_empty() {
            report(
                ctx,
                r,
                &entity,
                "statement",
                "requirement.statement",
                "The statement is empty",
            );
        }
        if parse_dimension_name(&r.quantity).is_err() {
            report(
                ctx,
                r,
                &entity,
                "quantity",
                "requirement.quantity",
                format!(
                    "`{}` is not a dimension name (e.g. Mass, Power, Temperature)",
                    r.quantity
                ),
            );
        }
        if r.source.is_none() {
            let target = Some(Target::requirement(r.id.as_str(), Some("source")));
            ctx.warning(
                "requirement.source_missing",
                &entity,
                &["source"],
                target,
                "A requirement should name its source (a source ID in sources/)",
            );
        }
        check_derives_from(ctx, r, &entity);
        check_constraint(ctx, r, &entity);
        check_quantify(ctx, r, &entity);
        check_verify(ctx, r, &entity);
        check_criterion(ctx, r, &entity);
        check_input(ctx, r, &entity);
    }
}

/// 要求の欄の誤り（error）を位置と対象付きで足す。
fn report(
    ctx: &mut Ctx,
    r: &Requirement,
    entity: &EntityKey,
    field: &str,
    code: &str,
    message: impl Into<String>,
) {
    let keys: Vec<&str> = field.split('.').collect();
    let target = Some(Target::requirement(r.id.as_str(), Some(field)));
    ctx.error(code, entity, &keys, target, message);
}

/// 親子（`derives_from`）: 自己参照・存在しない ID・重複・循環。循環は、辿って自分に戻る要求のそれぞれに 1 件ずつ出す。
fn check_derives_from(ctx: &mut Ctx, r: &Requirement, entity: &EntityKey) {
    let mut seen = std::collections::BTreeSet::new();
    for parent in &r.derives_from {
        let target = || Some(Target::requirement(r.id.as_str(), Some("derives_from")));
        let keys = ["derives_from"];
        if parent == &r.id {
            let msg = "A requirement cannot derive from itself";
            ctx.error("requirement.derives_self", entity, &keys, target(), msg);
        } else if !ctx.design.requirements.contains_key(parent.as_str()) {
            let msg = format!("Requirement `{parent}` is not defined");
            ctx.error("ref.requirement", entity, &keys, target(), msg);
        }
        if !seen.insert(parent.as_str()) {
            let msg = format!("`{parent}` is listed more than once");
            ctx.error(
                "requirement.derives_duplicate",
                entity,
                &keys,
                target(),
                msg,
            );
        }
    }
    if derives_cycle(ctx.design, r) {
        let target = Some(Target::requirement(r.id.as_str(), Some("derives_from")));
        let msg = "The derives_from chain leads back to this requirement";
        ctx.error(
            "requirement.derives_cycle",
            entity,
            &["derives_from"],
            target,
            msg,
        );
    }
}

/// `r` から親を辿って `r` に戻るか（存在しない ID・自己参照は別の検査が見るので辿らない）。
fn derives_cycle(design: &crate::design::Design, r: &Requirement) -> bool {
    let mut stack: Vec<&str> = r
        .derives_from
        .iter()
        .map(|p| p.as_str())
        .filter(|p| *p != r.id.as_str())
        .collect();
    let mut visited = std::collections::BTreeSet::new();
    while let Some(id) = stack.pop() {
        if id == r.id.as_str() {
            return true;
        }
        if !visited.insert(id) {
            continue;
        }
        if let Some(p) = design.requirements.get(id) {
            stack.extend(p.derives_from.iter().map(|x| x.as_str()));
        }
    }
    false
}

/// 制約: 向きに合う欄だけが書かれていること、値が `quantity` の次元であること、幅が 0 以上、範囲の下限が上限以下。
fn check_constraint(ctx: &mut Ctx, r: &Requirement, entity: &EntityKey) {
    let c = &r.constraint;
    let written: Vec<&str> = c.quantities().iter().map(|(k, _)| *k).collect();
    for key in Constraint::required_keys(c.kind) {
        if !written.contains(key) {
            let field = format!("constraint.{key}");
            let msg = format!("A `{}` constraint needs `{key}`", c.kind);
            report(
                ctx,
                r,
                entity,
                &field,
                "requirement.constraint_missing",
                msg,
            );
        }
    }
    for key in &written {
        if !Constraint::allowed_keys(c.kind).contains(key) {
            let field = format!("constraint.{key}");
            let msg = format!("`{key}` is not used by a `{}` constraint", c.kind);
            report(ctx, r, entity, &field, "requirement.constraint_extra", msg);
        }
    }
    for (key, q) in c.quantities() {
        if !q.value.is_finite() {
            let field = format!("constraint.{key}");
            let msg = format!("`{key}` must be a finite number");
            report(ctx, r, entity, &field, "requirement.constraint_value", msg);
        }
    }
    if parse_dimension_name(&r.quantity).is_err() {
        return;
    }
    for (key, q) in c.quantities() {
        if let Some((sev, code, msg)) = check_quantity_dimension(q, &r.quantity) {
            let field = format!("constraint.{key}");
            let keys = ["constraint", key];
            let target = Some(Target::requirement(r.id.as_str(), Some(&field)));
            ctx.report(sev, code, entity, &keys, target, msg);
        }
    }
    check_bounds(ctx, r, entity);
}

/// 値が読めて次元が合っているときだけ、幅の符号と範囲の向きを見る。
fn check_bounds(ctx: &mut Ctx, r: &Requirement, entity: &EntityKey) {
    let c = &r.constraint;
    let si = |q: &crate::value::Quantity| q.si_as(&r.quantity).ok();
    // 許容幅は差なので、温度でも単位の目盛りの符号だけで決める（degC の -1 を絶対温度へ換算して正にしない。目盛りは常に正）
    if c.kind == ConstraintKind::Equal
        && let Some(t) = c.tolerance.as_ref()
        && si(t).is_some()
        && t.value < 0.0
    {
        let msg = "The tolerance must be 0 or greater";
        report(
            ctx,
            r,
            entity,
            "constraint.tolerance",
            "requirement.tolerance",
            msg,
        );
    }
    if c.kind == ConstraintKind::Range
        && let (Some(lo), Some(hi)) = (c.min.as_ref().and_then(si), c.max.as_ref().and_then(si))
        && lo > hi
    {
        let msg = "The range minimum is greater than its maximum";
        report(ctx, r, entity, "constraint.min", "requirement.range", msg);
    }
}

/// 量化: `all_cases` とケースの列挙は一緒に書かない。書いたケースは実在する。
fn check_quantify(ctx: &mut Ctx, r: &Requirement, entity: &EntityKey) {
    let q = &r.quantify;
    if q.all_cases && !q.cases.is_empty() {
        let msg = "`all_cases` and `cases` cannot be combined";
        report(
            ctx,
            r,
            entity,
            "quantify.cases",
            "requirement.quantify_conflict",
            msg,
        );
    }
    for case in &q.cases {
        if !ctx.design.cases.contains_key(case.as_str()) {
            let target = Some(Target::requirement(r.id.as_str(), Some("quantify.cases")));
            let msg = format!("Analysis case `{case}` is not defined");
            ctx.error("ref.case", entity, &["quantify", "cases"], target, msg);
        }
    }
}

/// 解析 `id` が組み込みにも `tools/` にも無ければ、その説明。
fn unknown_analysis(design: &Design, id: &str) -> Option<String> {
    let Some(tool) = id.strip_prefix(TOOL_PREFIX) else {
        return (!ANALYSIS_IDS.contains(&id))
            .then(|| format!("Analysis `{id}` does not exist (see `fune analyze ls`)"));
    };
    (!design.tools.contains_key(tool)).then(|| {
        format!("Analysis `{id}` does not exist: there is no tools/{tool}/tool.toml, or it cannot be read (see `fune tool ls`)")
    })
}

/// 確かめる先: 解析かバジェットのどちらか 1 つ。解析は実在し、判定のキーは解析がなければ書けない。
/// バジェットの次元は要求の量と合う。
fn check_verify(ctx: &mut Ctx, r: &Requirement, entity: &EntityKey) {
    let v: &Verification = &r.verify;
    if v.budget.is_some() && (v.analysis.is_some() || v.check.is_some()) {
        let msg = "`budget` cannot be combined with `analysis`/`check` (a requirement is verified by one of them)";
        report(
            ctx,
            r,
            entity,
            "verify.budget",
            "requirement.verify_conflict",
            msg,
        );
    }
    if v.check.is_some() && v.analysis.is_none() {
        let msg = "`check` needs the `analysis` that produces it";
        report(
            ctx,
            r,
            entity,
            "verify.check",
            "requirement.verify_incomplete",
            msg,
        );
    }
    if let Some(a) = &v.analysis
        && let Some(msg) = unknown_analysis(ctx.design, a)
    {
        report(ctx, r, entity, "verify.analysis", "ref.analysis", msg);
    }
    if let Some(kind) = v.budget
        && let (Ok(want), Ok(have)) = (
            parse_dimension_name(&r.quantity),
            parse_dimension_name(kind.dimension()),
        )
        && !want.is_compatible_with(have)
    {
        let msg = format!(
            "The {kind} budget is {}, but the requirement constrains {}",
            kind.dimension(),
            r.quantity
        );
        report(
            ctx,
            r,
            entity,
            "verify.budget",
            "requirement.verify_dimension",
            msg,
        );
    }
}

/// 基準を持つ要求（バジェットの上限・基準を要求から取る判定。`design::criteria`）の向きと次元。
/// 解析やバジェットがその値を基準として読むので、向きか次元が合わない要求は基準にならない。
fn check_criterion(ctx: &mut Ctx, r: &Requirement, entity: &EntityKey) {
    let (want_kind, want_dim, what) = if let Some(kind) = r.verify.budget {
        (
            ConstraintKind::AtMost,
            kind.dimension(),
            format!("The {kind} budget limit"),
        )
    } else if let Some(d) = declared_for_requirement(r).first() {
        let what = format!(
            "The criterion of `{}` / `{}`",
            d.analysis,
            r.verify.check.as_deref().unwrap_or_default()
        );
        (d.kind, d.quantity, what)
    } else {
        return;
    };
    if r.constraint.kind != want_kind {
        let msg = format!(
            "{what} is read from a `{want_kind}` constraint, but this requirement is `{}`",
            r.constraint.kind
        );
        report(
            ctx,
            r,
            entity,
            "constraint.kind",
            "requirement.criterion_kind",
            msg,
        );
    }
    // バジェットの次元は `check_verify` が見る（同じ誤りを 2 度出さない）
    if r.verify.budget.is_none()
        && let (Ok(have), Ok(want)) = (
            parse_dimension_name(&r.quantity),
            parse_dimension_name(want_dim),
        )
        && !have.is_compatible_with(want)
    {
        let msg = format!(
            "{what} is {want_dim}, but the requirement constrains {}",
            r.quantity
        );
        report(
            ctx,
            r,
            entity,
            "quantity",
            "requirement.criterion_dimension",
            msg,
        );
    }
}

/// 解析の入力として与える要求（`input`）: 向きと次元が入力に合い、同じ入力を与える要求は 1 つ（ID の先頭のもの以外を誤りにする）。
fn check_input(ctx: &mut Ctx, r: &Requirement, entity: &EntityKey) {
    let Some(input) = r.input else {
        return;
    };
    if r.constraint.kind != input.kind() {
        let msg = format!(
            "The input `{input}` is read from a `{}` constraint, but this requirement is `{}`",
            input.kind(),
            r.constraint.kind
        );
        report(
            ctx,
            r,
            entity,
            "constraint.kind",
            "requirement.input_kind",
            msg,
        );
    }
    if let (Ok(have), Ok(want)) = (
        parse_dimension_name(&r.quantity),
        parse_dimension_name(input.quantity()),
    ) && !have.is_compatible_with(want)
    {
        let msg = format!(
            "The input `{input}` is {}, but the requirement constrains {}",
            input.quantity(),
            r.quantity
        );
        report(
            ctx,
            r,
            entity,
            "quantity",
            "requirement.input_dimension",
            msg,
        );
    }
    let first = ctx
        .design
        .requirements
        .values()
        .find(|o| o.input == Some(input));
    if let Some(first) = first
        && first.id != r.id
    {
        let msg = format!(
            "The input `{input}` is already given by requirement `{}`; only one requirement can give it",
            first.id
        );
        report(ctx, r, entity, "input", "requirement.input_duplicate", msg);
    }
}
