//! 要求適合表（`GET /requirements/compliance`・`fune requirement compliance`）。要求ごとに、確かめる先（解析の判定・バジェット）を
//! 量化したケースで実行し、判定を集める。**判定を出すのは解析とバジェットで、ここは選んで集めるだけ**（制約の値と比べ直さない）。
//!
//! 判定のキーは解析が実行のたびに作る文字列（`dod`・`margin:s_down@TOKYO_GS`）で、解析の出力を見るまで実在が分からない。
//! だから `fune check` では解析の ID だけを見て、キーの実在はここで確かめる（出なければ [`NotVerifiedReason::KeyNotProduced`]）。
//! 同じキーの判定が複数あれば（モードごとなど）最も悪いものを使い、同じ悪さの中では**余裕（`Check::margin`）が最も小さい**もの
//! （余裕を持たない判定は持つ判定より後。持たない同士は先に出たもの）。ケースごとの結果を集めた行の判定は、
//! 違反 > 確かめられない > 警告 > 良の順（1 つでも確かめられないケースがあれば「良」と言わない）で、同じ順位の中では余裕が最も小さいケース
//! （同じなら先のケース）。行は、文を決めた判定（`check`）とケース（`decisive_case`）を名指す。
//! 余裕の定義と比べ方は `sat_analysis::spec`（`Check::with_margin`・`margin_order`）だけにあり、ここは比べるだけ（値や文から作り直さない）。
//! 設計は 1 回だけ読み（[`Session`]）、解析とバジェットはケースごとに 1 回だけ実行する（同じ解析・ケースは要求をまたいで使い回す。
//! 要求を外した設計は下書きとして読み込み済みの設計から作り、同じ外し方の要求は同じ下書きを使う）。適合表の中で設計が編集されても、1 つの表に違う revision は混ざらない。
//!
//! 判定の基準は要求が持つ（`fune_model::design::criteria`）。同じ基準に効く要求が複数あれば、解析とバジェットは最も厳しいものを使うので、
//! **各要求の行は、その要求の制約だけを基準にして判定し直す**（同じ基準に効くほかの要求を外した設計で実行する。保存はしない）。
//! だから緩い要求は、厳しい要求が満たされていれば満たされ、厳しい要求が違反でもその要求自身の制約を満たしていれば良になる。
//! 自作の解析（`tools.<ID>`）の判定は `tools` が集める。頼まれなければコードを動かさず、使える結果が無い行は確かめられないままにする。
//! 判定のキーは、要求の `check` が接頭辞として当たるもの（`margin` は `margin:<回線>@<局>` のすべて。`key_covers`）を集める。

use crate::analysis::run_cached;
use crate::budget::failure::propellant_gap;
use crate::budget::{KnownViolation, budget_totals_cached};
use crate::dto::{
    AnalysisRunResult, AnalysisRunStatus, BudgetKind, BudgetPropellant, BudgetView, CheckView,
    ComplianceCase, ComplianceReport, ComplianceRow, ComplianceSummary, DecisiveCheck,
    NotVerifiedReason, QuantityView,
};
use crate::error::{Result, ServiceError};
use crate::query::requirements::constraint_view;
use crate::session::Session;
use crate::tool::TOOL_PREFIX;
use crate::workspace::Workspace;
use fune_model::Target;
use fune_model::design::unread::UnreadRequirement;
use fune_model::design::{Design, Requirement, Verification, declared_for_requirement, key_covers};
use fune_projection::MissingInput;
use fune_projection::unread::unread_reason;
use sat_analysis::spec::{Verdict, margin_order};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use tools::Tools;

/// 出た判定のキーを `detail` に並べる最大の数。
const KEYS_SHOWN: usize = 6;

/// 要求適合表を作る（保存済みの設計。ID 順）。自作の解析のコードは動かさず、残っている結果だけを使う。
pub fn compliance(ws: &Workspace) -> Result<ComplianceReport> {
    report(ws, None)
}

/// [`compliance`] と同じ表を、要求が指す自作の解析のコードを**許可を求めずに**動かして作る（`--run-tools`）。
/// `cancel` を立てると、動いているコードを止めて誤りを返す。
pub fn compliance_running_tools(ws: &Workspace, cancel: &AtomicBool) -> Result<ComplianceReport> {
    let made = report(ws, Some(cancel))?;
    if cancel.load(Ordering::Relaxed) {
        return Err(ServiceError::Analysis("it was cancelled".to_owned()));
    }
    Ok(made)
}

fn report(ws: &Workspace, run_tools: Option<&AtomicBool>) -> Result<ComplianceReport> {
    let session = Session::open(ws, &[])?;
    let tools = Tools::new(ws, run_tools);
    let design = &session.snapshot().design;
    let read = design
        .requirements
        .values()
        .map(|r| row(&session, &tools, r));
    let unread = design.unread_requirements.iter();
    let mut rows: Vec<ComplianceRow> = read
        .chain(unread.map(|(id, r)| unread_row(design, id, r)))
        .collect();
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    let summary = summarize(&rows);
    Ok(ComplianceReport { rows, summary })
}

/// 適合表が「失敗」か（`fune requirement compliance` の終了コード）: 違反の行か、要求のファイルが読めない行がある
/// （何を求めていたかも分からないので、確かめた結果として扱わない）。`deny_unverified` なら確かめられない行も。
/// 警告は失敗にしない。`--json` でも表でも同じ判定を使う。
pub fn fails(report: &ComplianceReport, deny_unverified: bool) -> bool {
    let unreadable = |r: &ComplianceRow| r.reason == Some(NotVerifiedReason::UnreadableFile);
    report.summary.violation > 0
        || report.rows.iter().any(unreadable)
        || (deny_unverified && report.summary.not_verified > 0)
}

fn row(session: &Rc<Session>, tools: &Tools<'_>, r: &Requirement) -> ComplianceRow {
    let design = &session.snapshot().design;
    let mut cases: Vec<ComplianceCase> = if let (true, Some(input)) = (r.verify.is_empty(), r.input)
    {
        let detail = Some(format!("Gives the analysis input `{input}`"));
        vec![unverified(None, NotVerifiedReason::DesignInput, detail)]
    } else if r.verify.is_empty() {
        vec![unverified(None, NotVerifiedReason::NoLink, None)]
    } else {
        quantified_cases(design, r)
            .into_iter()
            .map(|case| judge(session, tools, r, case))
            .collect()
    };
    let decided = decisive_index(&cases).map(|i| {
        cases[i].decisive = true;
        cases[i].clone()
    });
    let decided = decided.unwrap_or_else(|| unverified(None, NotVerifiedReason::NoLink, None));
    let id = r.id.as_str();
    ComplianceRow {
        id: id.to_owned(),
        label: fune_model::display_name::name_or_id(r.label.as_deref(), id),
        statement: r.statement.clone(),
        statement_en: r.statement_en.clone(),
        quantity: r.quantity.clone(),
        constraint: Some(constraint_view(r)),
        source: r.source.as_ref().map(ToString::to_string),
        derives_from: r.derives_from.iter().map(ToString::to_string).collect(),
        verify: r.verify.clone(),
        input: r.input,
        verdict: decided.verdict,
        reason: decided.reason,
        detail: decided.detail,
        message: decided.message,
        message_en: decided.message_en,
        value: decided.value,
        check: decided.check,
        decisive_case: decided.case,
        margin: decided.margin,
        cases,
    }
}

/// ファイルが読めなかった要求の行（拾えた文だけを出し、判定はしない）。
fn unread_row(design: &Design, id: &str, r: &UnreadRequirement) -> ComplianceRow {
    let detail = unread_reason(design, &Target::requirement(id, None));
    let case = unverified(None, NotVerifiedReason::UnreadableFile, detail);
    ComplianceRow {
        id: id.to_owned(),
        label: fune_model::display_name::name_or_id(r.label.as_deref(), id),
        statement: r.statement.clone().unwrap_or_default(),
        statement_en: r.statement_en.clone(),
        quantity: String::new(),
        constraint: None,
        source: None,
        derives_from: Vec::new(),
        verify: r.verify.to_known(),
        input: None,
        verdict: None,
        reason: case.reason,
        detail: case.detail.clone(),
        message: None,
        message_en: None,
        value: None,
        check: None,
        decisive_case: None,
        margin: None,
        cases: vec![ComplianceCase {
            decisive: true,
            ..case
        }],
    }
}

/// 行の文を決めるケース: 順位が最も悪いもの、同じ順位では余裕が最も小さいもの、それも同じなら先のケース（`min_by` は先を残す）。
fn decisive_index(cases: &[ComplianceCase]) -> Option<usize> {
    cases
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| rank(b).cmp(&rank(a)).then(margin_order(a.margin, b.margin)))
        .map(|(i, _)| i)
}

/// 行の判定を決める順位（高いほど悪い）。
fn rank(c: &ComplianceCase) -> u8 {
    match (c.verdict, c.reason) {
        (Some(Verdict::Violation), _) => 3,
        (None, _) => 2,
        (Some(Verdict::Warning), _) => 1,
        (Some(Verdict::Ok), _) => 0,
    }
}

/// 量化したケース（`None` はケースを指定せず、解析の既定に任せる）。`cases/` が無ければ `all_cases` も既定の 1 つだけ。
fn quantified_cases(design: &Design, r: &Requirement) -> Vec<Option<String>> {
    let q = &r.quantify;
    if q.all_cases {
        // 読めなかったケースも、確かめていないものとして並べる
        let unread = design.unread_files().filter_map(|(file, _)| match file {
            Target::Case { id, .. } => Some(id.clone()),
            _ => None,
        });
        let cases: BTreeSet<String> = design
            .cases
            .keys()
            .map(|c| c.to_string())
            .chain(unread)
            .collect();
        if !cases.is_empty() {
            return cases.into_iter().map(Some).collect();
        }
    }
    if !q.all_cases && !q.cases.is_empty() {
        return q.cases.iter().map(|c| Some(c.to_string())).collect();
    }
    vec![None]
}

fn unverified(
    case: Option<String>,
    reason: NotVerifiedReason,
    detail: Option<String>,
) -> ComplianceCase {
    ComplianceCase {
        case,
        verdict: None,
        reason: Some(reason),
        detail,
        message: None,
        message_en: None,
        value: None,
        check: None,
        margin: None,
        decisive: false,
    }
}

fn judge(
    session: &Rc<Session>,
    tools: &Tools<'_>,
    r: &Requirement,
    case: Option<String>,
) -> ComplianceCase {
    let design = &session.snapshot().design;
    if let Some(c) = case.as_deref()
        && !design.cases.contains_key(c)
    {
        let detail = unread_reason(design, &Target::case(c, None))
            .or_else(|| Some(format!("Analysis case `{c}` is not defined")));
        return unverified(case, NotVerifiedReason::UnknownTarget, detail);
    }
    // 自作の解析は要求を読まないので、基準の扱い（下）は要らない
    if let Some(id) = r.verify.analysis.as_deref()
        && id.starts_with(TOOL_PREFIX)
    {
        return tools.judge(session.snapshot(), id, r.verify.check.as_deref(), case);
    }
    // 同じ基準に効くほかの要求を外して、この要求の制約だけで判定する（外した設計は読み込み済みの設計から作る）
    // 読めない要求は自分の行を持つので、この要求と同じ基準に効くだけなら止めない。計算の入力として読まれる基準なら止める
    let draft = session
        .draft(&remove_ops(&design.criterion_siblings(r)))
        .map(|d| {
            if d.snapshot().design.unread_requirements.is_empty() {
                return d;
            }
            // 外すものが同じ要求どうしは、同じ設計と解析の結果を使う
            let own = Verification {
                check: r.verify.check.as_ref().map(|_| String::new()),
                ..r.verify.clone()
            };
            d.variant(&format!("judging {own:?}"), |design| design.judging(&own))
        });
    if let Some(kind) = r.verify.budget {
        return judge_budget(draft, kind, case);
    }
    let Some(analysis) = r.verify.analysis.as_deref() else {
        return unverified(case, NotVerifiedReason::NoLink, None);
    };
    // この要求が基準を取る判定なのに、要求が基準にならなかったとき（向き・次元が合わないなど）は、解析の既定やほかの下限の判定を
    // この要求の根拠にしない
    if let Ok(d) = &draft
        && let Some(gap) = criterion_gap(&d.snapshot().design, r, analysis)
    {
        return unverified(case, NotVerifiedReason::CriterionNotApplied, Some(gap));
    }
    match draft.and_then(|d| run_cached(&d, analysis, case.as_deref())) {
        Err(e) => unverified(case, NotVerifiedReason::UnknownTarget, Some(e.to_string())),
        Ok(result) => judge_analysis(&*result, r.verify.check.as_deref(), case),
    }
}

/// 要求 `r` が基準を取る判定（`declared_for_requirement`）を確かめるのに、`design`（同じ基準に効くほかの要求を外したもの）で
/// `r` が基準になっていなければ、その旨。軸なしの `frequency` のような族は、含まれる具体的な宣言のキーごとに確かめる。
fn criterion_gap(design: &Design, r: &Requirement, analysis: &str) -> Option<String> {
    let key = r.verify.check.as_deref()?;
    declared_for_requirement(r).into_iter().find_map(|decl| {
        let concrete = if key_covers(key, decl.check) {
            decl.check
        } else {
            key
        };
        match design.criterion(analysis, concrete) {
            Some(c) if c.requirement == r.id.as_str() => None,
            _ => Some(format!(
                "The constraint is not used as the {} limit of `{concrete}` (it must be {:?} with a value in {})",
                decl.quantity, decl.kind, decl.quantity
            )),
        }
    })
}

/// 要求を外す編集（保存しない。解析とバジェットの `ops`）。
fn remove_ops(ids: &[String]) -> Vec<fune_ops::Op> {
    ids.iter()
        .map(|id| fune_ops::Op::RemoveRequirement { id: id.clone() })
        .collect()
}

/// 解析の結果のうち、判定に使うもの（組み込みの解析と自作の解析で共通）。
struct Outcome<'a> {
    case: Option<&'a str>,
    status: AnalysisRunStatus,
    missing: &'a [MissingInput],
    error: Option<&'a str>,
    checks: &'a [CheckView],
}

impl<'a> From<&'a AnalysisRunResult> for Outcome<'a> {
    fn from(r: &'a AnalysisRunResult) -> Self {
        Self {
            case: r.case.as_deref(),
            status: r.status,
            missing: &r.missing,
            error: r.error.as_deref(),
            checks: &r.checks,
        }
    }
}

/// 解析の結果から、`check` のキーの判定（無ければ解析の判定全体）の最も悪いものを選ぶ。
fn judge_analysis<'a>(
    result: impl Into<Outcome<'a>>,
    key: Option<&str>,
    case: Option<String>,
) -> ComplianceCase {
    let result: Outcome<'a> = result.into();
    let evaluated = result.case.map(str::to_owned).or(case);
    match result.status {
        AnalysisRunStatus::MissingInputs => {
            let paths: Vec<&str> = result.missing.iter().map(|m| m.path.as_str()).collect();
            let detail = Some(paths.join(", "));
            return unverified(evaluated, NotVerifiedReason::MissingInputs, detail);
        }
        AnalysisRunStatus::Failed => {
            let detail = result.error.map(str::to_owned);
            return unverified(evaluated, NotVerifiedReason::Failed, detail);
        }
        AnalysisRunStatus::Ok => {}
    }
    let hits: Vec<&CheckView> = result
        .checks
        .iter()
        .filter(|c| key.is_none_or(|k| key_covers(k, &c.key)))
        .collect();
    let Some(verdict) = Verdict::worst(hits.iter().map(|c| c.verdict)) else {
        let mut keys: Vec<&str> = result.checks.iter().map(|c| c.key.as_str()).collect();
        keys.dedup();
        let shown: Vec<&str> = keys.iter().copied().take(KEYS_SHOWN).collect();
        let more = if keys.len() > KEYS_SHOWN { ", …" } else { "" };
        let detail = Some(if keys.is_empty() {
            "The analysis produced no checks".to_owned()
        } else {
            format!("Checks produced: {}{more}", shown.join(", "))
        });
        return unverified(evaluated, NotVerifiedReason::KeyNotProduced, detail);
    };
    // 最も悪い判定の中で余裕が最も小さいもの（余裕が同じ・無ければ先に出たもの）
    let decisive = hits
        .iter()
        .filter(|c| c.verdict == verdict)
        .min_by(|a, b| margin_order(a.margin, b.margin));
    ComplianceCase {
        case: evaluated,
        verdict: Some(verdict),
        reason: None,
        detail: None,
        message: decisive.map(|c| c.message.clone()),
        message_en: decisive.and_then(|c| c.message_en.clone()),
        value: None,
        check: decisive.map(|c| DecisiveCheck {
            key: c.key.clone(),
            label: c.label.clone(),
            label_en: c.label_en.clone(),
            scope: c.scope.clone(),
        }),
        margin: decisive.and_then(|c| c.margin),
        decisive: false,
    }
}

fn judge_budget(
    draft: Result<Rc<Session>>,
    kind: BudgetKind,
    case: Option<String>,
) -> ComplianceCase {
    let totals = match draft.and_then(|d| budget_totals_cached(&d, kind, case.as_deref())) {
        Err(e) => return unverified(case, NotVerifiedReason::Failed, Some(e.to_string())),
        Ok(t) => t,
    };
    let mut judged = match &totals.known_violation {
        Some(known) => known_violation(&totals.view, known, case),
        None => judge_budget_view(&totals.view, kind, case),
    };
    // 判定しても未検証に戻っても、読めなかった配分の行の誤りは添える（直すまで直接のバジェットは出ない）
    if let Some(e) = &totals.rows_error {
        let note = format!("Allocation rows not read: {e}");
        judged.detail = Some(match judged.detail.take() {
            Some(d) => format!("{d}; {note}"),
            None => note,
        });
    }
    judged
}

/// 足りない入力の対象の並び（`detail` に出す）。
fn missing_paths(b: &BudgetView) -> String {
    let paths: Vec<&str> = b.missing.iter().map(|m| m.path.as_str()).collect();
    paths.join(", ")
}

/// 読めない値があって合計は出ないが、読めた値だけで上限を超えている: 確かめられないではなく違反にする（足りない入力は添える）。
fn known_violation(b: &BudgetView, known: &KnownViolation, case: Option<String>) -> ComplianceCase {
    ComplianceCase {
        case,
        verdict: Some(Verdict::Violation),
        reason: None,
        detail: Some(format!("The total does not include {}", missing_paths(b))),
        message: b.limit.as_ref().map(|l| {
            format!(
                "The readable parts alone total {} against limit {}",
                known.total.display, l.display
            )
        }),
        message_en: None,
        value: Some(known.total.clone()),
        check: None,
        margin: known.margin.as_ref().map(|m| m.si),
        decisive: false,
    }
}

/// 集計したバジェット `b` と要求の上限の比較（配分の行の誤りは呼び手が添える）。
fn judge_budget_view(b: &BudgetView, kind: BudgetKind, case: Option<String>) -> ComplianceCase {
    if !b.missing.is_empty() {
        let detail = Some(missing_paths(b));
        return unverified(case, NotVerifiedReason::MissingInputs, detail);
    }
    let candidates = budget_judgements(b);
    let verdict = Verdict::worst(candidates.iter().map(|c| c.0));
    if verdict != Some(Verdict::Violation)
        && let Some((reason, detail)) = budget_gap(b)
    {
        return unverified(case, reason, Some(detail));
    }
    let Some(verdict) = verdict else {
        let detail = Some(format!("No requirement sets the {kind} limit"));
        return unverified(case, NotVerifiedReason::MissingInputs, detail);
    };
    let decisive = candidates
        .iter()
        .filter(|c| c.0 == verdict)
        .min_by(|a, b| margin_order(a.1.map(|m| m.si), b.1.map(|m| m.si)));
    let total: Option<&QuantityView> = decisive.and_then(|c| c.2);
    let message = match (total, &b.limit) {
        (Some(t), Some(l)) => Some(format!("Total {} against limit {}", t.display, l.display)),
        _ => None,
    };
    ComplianceCase {
        case,
        verdict: Some(verdict),
        reason: None,
        detail: None,
        message,
        message_en: None,
        value: total.cloned(),
        check: None,
        margin: decisive.and_then(|c| c.1.map(|m| m.si)),
        decisive: false,
    }
}

/// 適合の根拠が足りない理由。電力はそのケースで数えたモードの部品だけを見る。
fn budget_gap(b: &BudgetView) -> Option<(NotVerifiedReason, String)> {
    let mut parts: Vec<_> = b
        .uncounted
        .iter()
        .filter(|u| u.modes.is_empty() || b.mode.as_ref().is_some_and(|m| u.modes.contains(m)))
        .map(|u| u.part.clone())
        .collect();
    let harnesses = b.harness_gap().iter();
    parts
        .extend(harnesses.map(|h| format!("harness {} (needs {})", h.harness, h.needs.join(", "))));
    let propellant = propellant_gap(b);
    if parts.is_empty() {
        return propellant;
    }
    let mut detail = format!("The budget did not count {}", parts.join(", "));
    if let Some((_, message)) = propellant {
        detail.push_str(". ");
        detail.push_str(&message);
    }
    Some((NotVerifiedReason::MissingInputs, detail))
}

/// バジェットの乾燥の合計と推薬込みの合計の判定（推薬込みを先に並べる: 同じなら推薬込みの値を出す）。余裕はバジェット自身の余裕（上限までの量）。
fn budget_judgements(b: &BudgetView) -> Vec<BudgetJudged<'_>> {
    let wet = match &b.propellant {
        Some(BudgetPropellant::Counted { wet, .. }) => Some(wet),
        _ => None,
    };
    [
        wet.and_then(|w| Some((w.verdict?, w.margin.as_ref(), Some(&w.total)))),
        b.verdict.map(|v| (v, b.margin.as_ref(), b.total.as_ref())),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// バジェットの判定 1 つ（判定・余裕・合計）。
type BudgetJudged<'a> = (Verdict, Option<&'a QuantityView>, Option<&'a QuantityView>);

/// 判定の数え方（行の判定ごと）。
fn summarize(rows: &[ComplianceRow]) -> ComplianceSummary {
    let mut s = ComplianceSummary {
        total: u32::try_from(rows.len()).unwrap_or(u32::MAX),
        ..ComplianceSummary::default()
    };
    for r in rows {
        match r.verdict {
            Some(Verdict::Ok) => s.ok += 1,
            Some(Verdict::Warning) => s.warning += 1,
            Some(Verdict::Violation) => s.violation += 1,
            None => s.not_verified += 1,
        }
    }
    s
}

mod tools;

#[cfg(test)]
mod tests;
