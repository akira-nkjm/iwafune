//! 質量・電力・データ量のバジェット。**集計と判定は `sat_analysis::budget::budget_rollup` だけが行う。**
//! ここは部品や解析の結果を `BudgetItem`（1 個あたりの値・員数・成長余裕）に並べ、配分（`budget/allocation.toml`）の行に割り当てるだけ。
//! 成長余裕は `fune_projection::parts::growth`、表示名は `fune_model::builtin::enum_label("budget_kind", …)`。
//! 入力が足りなければ、解析（`analysis::run_analysis`）と同じく `missing` に並べて返す（エラーにしない）。
//! 質量の推薬（推進系の解析の積む推薬）と推薬込みの合計は [`propellant`]。

use crate::dto::{
    BudgetBasis, BudgetHeadline, BudgetKind, BudgetPropellant, BudgetRequest, BudgetRow,
    BudgetTotal, BudgetUncounted, BudgetView, FillRatio, QuantityView,
};
use crate::error::{Result, ServiceError};
use crate::session::Session;
use crate::units::quantity_auto;
use crate::workspace::{Snapshot, Workspace};
use fune_model::Target;
use fune_model::design::{Allocation, AnalysisSystem, Design, NodeRef};
use fune_model::id::Id;
use fune_model::path::{ParamPath, SettingPath};
use fune_projection::malformed::{checked, require_files};
use fune_projection::{Context, MissingInput, MissingInputs};
use sat_analysis::budget::{BudgetItem, BudgetRollup, budget_rollup};
use sat_analysis::spec::Verdict;
use sat_units::typed::{Information, Qty, Time};
use std::rc::Rc;

pub(crate) use power::{budget_mode, mode_items, mode_rollup};
mod data;
pub mod failure;
mod harness;
mod power;
mod propellant;
mod uncounted;

/// バジェット（`GET`・`POST /budgets/{kind}`）。`req.ops` があれば書き込まずに当てた設計で、`req.case` があればそのケースで数える。
/// 編集が通らなければ保存と同じエラー（検証なら診断付き）。入力が足りなければ `missing` に並べた表示を返す。
/// 設計は呼び出しごとに読む（1 つの依頼でバジェットや解析をいくつも回す呼び出し側は [`budget_cached`] を使う）。
pub fn budget(ws: &Workspace, kind: BudgetKind, req: &BudgetRequest) -> Result<BudgetView> {
    let s = crate::preview::snapshot_with(ws, &req.ops)?;
    budget_in(&s, kind, req.case.as_deref())
}

/// 開いた設計（実行の記憶）のバジェット。同じ種類・ケースは 1 回だけ数える（失敗も記憶する）。
pub(crate) fn budget_cached(
    session: &Session,
    kind: BudgetKind,
    case: Option<&str>,
) -> Result<Rc<BudgetView>> {
    session.cached_result(&(kind, case), || budget_in(session.snapshot(), kind, case))
}

/// 開いた設計の、合計と判定だけが要るバジェット（要求の適合表）。配分の行が読めなくても
/// （単位が合わないなど）、要求が持つ上限との比較は止めず、`rows` を空にして、行の誤りを `rows_error` に添えて返す。
/// 行の誤りを含めて確かめるときは [`budget_cached`] を使う。
pub(crate) fn budget_totals_cached(
    session: &Session,
    kind: BudgetKind,
    case: Option<&str>,
) -> Result<Rc<BudgetTotals>> {
    session.cached_result(&(kind, case, "totals"), || {
        let (view, rows_error) = budget_view(session.snapshot(), kind, case, Rows::Skippable)?;
        let known_violation = if view.missing.is_empty() {
            None
        } else {
            // 読めた値だけで数えられなければ、`view` の不足入力だけを返す
            known_violation(session.snapshot(), kind, case, &view.missing).unwrap_or_default()
        };
        Ok(BudgetTotals {
            view,
            rows_error,
            known_violation,
        })
    })
}

/// 合計と判定だけのバジェットと、読めなかった配分の行の誤り（読めれば None）。
pub(crate) struct BudgetTotals {
    pub view: BudgetView,
    pub rows_error: Option<String>,
    /// 入力が足りず合計は無いが、読めた値だけで上限を超えているとき（[`known_violation`]）
    pub known_violation: Option<KnownViolation>,
}

/// 読めた値だけの合計と、上限までの余裕（負。実際の合計はこれ以上）。
pub(crate) struct KnownViolation {
    pub total: QuantityView,
    pub margin: Option<QuantityView>,
}

/// 書かれているのに読めない値があって合計が出ないとき、読めた値だけで上限を超えているか（読めない値がいくつでも違反）。
/// 超えていなければ何も言えないので None。この集計が読む設定のファイルが読めないとき（`missing` が名指しする）も、余裕や保持期間が既定値になり
/// 下限とは言えないので None。
fn known_violation(
    s: &Snapshot,
    kind: BudgetKind,
    case: Option<&str>,
    missing: &[MissingInput],
) -> Result<Option<KnownViolation>, Uncounted> {
    if missing.iter().any(|m| is_unread_setting(&s.design, m)) {
        return Ok(None);
    }
    let ctx = Context::new(&s.design, &s.resolved, case)?;
    let items = match kind {
        BudgetKind::Mass => readable_mass_items(s, &ctx)?,
        BudgetKind::Power => power::readable_items(&ctx)?,
        BudgetKind::Data => match data::count_readable(&ctx)? {
            Some(data) => vec![BudgetItem::counted("", data.total.value(), 1)],
            None => return Ok(None),
        },
    };
    let (limit, system_margin) = allocated(&s.design, kind);
    let r = rollup(&items, limit, system_margin)?;
    let q = |v: f64| quantity_auto(v, kind.dimension());
    Ok(
        (r.verdict == Some(Verdict::Violation)).then(|| KnownViolation {
            total: q(r.total_with_growth),
            margin: r.margin.map(q),
        }),
    )
}

/// 不足入力が、読めなかった設定のファイルを指すか（モードの順などを決める `fune.toml` も）。
fn is_unread_setting(design: &Design, m: &MissingInput) -> bool {
    match &m.target {
        Some(Target::Project) => true,
        Some(Target::Param(ParamPath::Setting(path))) => design.unread_setting(path).is_some(),
        _ => false,
    }
}

/// 配分の行を読めないとき、誤りにするか（直接のバジェット）、行を空にして合計だけ返すか（要求の適合表）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rows {
    Strict,
    Skippable,
}

/// 読み込み済みの設計 `s` のバジェット（[`budget`] と [`budget_cached`] の中身）。
fn budget_in(s: &Snapshot, kind: BudgetKind, case: Option<&str>) -> Result<BudgetView> {
    budget_view(s, kind, case, Rows::Strict).map(|(view, _)| view)
}

/// バジェットと、`Rows::Skippable` で読み飛ばした配分の行の誤り（入力が足りず合計が無いときは、どちらの指定でも誤りを返す）。
fn budget_view(
    s: &Snapshot,
    kind: BudgetKind,
    case: Option<&str>,
    rows: Rows,
) -> Result<(BudgetView, Option<String>)> {
    let mut view = header(&s.design, kind, case.map(str::to_owned));
    let rows_error = match count(s, kind, case) {
        Ok(counted) => fill(&s.design, &mut view, counted, rows)?,
        Err(Uncounted::Missing(m)) => {
            view.missing = crate::fixes::complete(s, m.into_vec());
            // 合計は無くても、質量を書いていない部品、ハーネスの記録の内訳、読めない配分の行は知らせる（部品の値によらず分かる）
            if kind == BudgetKind::Mass {
                view.uncounted = uncounted::mass(s);
                view.harness_records = harness::unused(&s.design)?;
            }
            self::rows(&s.design, kind, &[])
                .err()
                .map(|e| e.to_string())
        }
        Err(Uncounted::Failed(e)) => return Err(e),
    };
    Ok((view, rows_error))
}

/// `"mass"` などの文字列からバジェットの種類を読む。
pub fn parse_kind(text: &str) -> Result<BudgetKind> {
    text.parse()
        .map_err(|e: fune_model::enum_text::EnumTextError| {
            ServiceError::InvalidInput(e.to_string())
        })
}

/// 質量の部品 1 行（報告書の質量表。値は `Counted` の 1 個あたりの質量・員数・成長余裕と、割り当てた配分の行）。
#[derive(Debug, Clone)]
pub(crate) struct PartLine {
    pub part: String,
    /// 配分の行（`BudgetRow.node` と同じ。どれにも属さなければ None）
    pub row: Option<String>,
    pub value: f64,
    pub count: u32,
    pub growth: f64,
}

/// 質量の部品の行と、集計（`budget_rollup`）の合計。入力が足りなければ空（`budget` の `missing` が理由を持つ）。
pub(crate) fn mass_part_lines(s: &Snapshot) -> Result<(Vec<PartLine>, f64)> {
    let ctx = match Context::new(&s.design, &s.resolved, None) {
        Ok(ctx) => ctx,
        Err(_) => return Ok((Vec::new(), 0.0)),
    };
    let Ok(items) = require_budget_files(&ctx, BudgetKind::Mass).and_then(|()| mass_items(&ctx))
    else {
        return Ok((Vec::new(), 0.0));
    };
    let alloc = s.design.budget.allocation.get(BudgetKind::Mass);
    let (limit, margin) = allocated(&s.design, BudgetKind::Mass);
    let total = rollup(&items, limit, margin)?.total;
    let lines = items
        .iter()
        .map(|i| PartLine {
            part: i.id.clone(),
            row: row_of(&s.design, alloc, &i.id),
            value: i.value,
            count: i.count,
            growth: i.growth,
        })
        .collect();
    Ok((lines, total))
}

/// 数えた結果（配分の行に割り当てる前）。
struct Counted {
    items: Vec<BudgetItem>,
    /// 計算に使ったモード（電力のとき）
    mode: Option<String>,
    /// 電力のモードごとの行
    modes: Vec<BudgetRow>,
    /// 質量の推薬（質量のときだけ）
    propellant: Option<propellant::Load>,
    /// 記録したハーネス（質量のときだけ。記録が無ければ None）
    harness: Option<harness::Recorded>,
    /// データ解析が使った期間と全体の保持量。
    retained: Option<(Qty<Time>, Qty<Information>)>,
    uncounted: Vec<BudgetUncounted>,
}

/// 数えられなかった理由。入力の不足は表示に載せ、解析の誤りはエラーにする。
enum Uncounted {
    Missing(MissingInputs),
    Failed(ServiceError),
}

impl From<MissingInputs> for Uncounted {
    fn from(m: MissingInputs) -> Self {
        Self::Missing(m)
    }
}

impl From<ServiceError> for Uncounted {
    fn from(e: ServiceError) -> Self {
        Self::Failed(e)
    }
}

fn analysis_error(e: sat_analysis::spec::AnalysisError) -> ServiceError {
    ServiceError::Analysis(e.to_string())
}

/// 集計が読むファイル（上限の要求と配分。質量は方針とハーネスも）が読めているか。読めなければ、既定の余裕で合計と判定を出さずに不足入力にする。
/// 電力の成長余裕（方針）は射影が読む。
pub(crate) fn require_budget_files(
    ctx: &Context<'_>,
    kind: BudgetKind,
) -> Result<(), MissingInputs> {
    let mut files = ctx.design.unread_budget_limits(kind);
    files.push(SettingPath::budget(&[]).into());
    if kind == BudgetKind::Mass {
        files.push(SettingPath::budget(&["policy"]).into());
        files.extend(harness::files(ctx.design));
    }
    require_files(ctx, files)
}

/// 種類ごとの部品の値と、電力のモードごとの行。部品の値の不足と、集計の設定のファイルの不足は、まとめて返す。
fn count(s: &Snapshot, kind: BudgetKind, case: Option<&str>) -> Result<Counted, Uncounted> {
    let ctx = Context::new(&s.design, &s.resolved, case)?;
    let counted = count_items(s, &ctx, kind);
    match (require_budget_files(&ctx, kind), counted) {
        (Err(mut files), Err(Uncounted::Missing(items))) => {
            files.extend(items);
            Err(files.into())
        }
        (Err(files), Ok(_)) => Err(files.into()),
        (_, counted) => counted,
    }
}

fn count_items(s: &Snapshot, ctx: &Context<'_>, kind: BudgetKind) -> Result<Counted, Uncounted> {
    let plain = |items, uncounted| Counted {
        items,
        mode: None,
        modes: Vec::new(),
        propellant: None,
        harness: None,
        retained: None,
        uncounted,
    };
    Ok(match kind {
        BudgetKind::Mass => {
            let (items, harness) = mass_inputs(ctx)?;
            Counted {
                propellant: Some(propellant::load(s, ctx)),
                harness,
                ..plain(items, uncounted::mass(s))
            }
        }
        BudgetKind::Power => {
            let out = power::mode_load(ctx)?;
            let (items, mode) = power::items(ctx, &out);
            Counted {
                items,
                mode,
                modes: power::modes(&s.design, &out)?,
                propellant: None,
                harness: None,
                retained: None,
                uncounted: uncounted::power(s, &out),
            }
        }
        BudgetKind::Data => {
            let data = data::count(ctx)?;
            Counted {
                retained: Some((data.retention, data.total)),
                ..plain(data.items, Vec::new())
            }
        }
    })
}

/// 値を計算する解析の ID。
fn analysis_of(kind: BudgetKind) -> &'static str {
    match kind {
        BudgetKind::Mass => "budget",
        BudgetKind::Power => "power.mode_load",
        BudgetKind::Data => "cdh.data_budget",
    }
}

/// 部品 → 配分の行。部品・組立品の明示配分を優先し、無ければ部品の系（未所属は「その他」）。
fn row_of(design: &Design, alloc: Option<&Allocation>, part: &str) -> Option<String> {
    let allocated = |id: &str| alloc.is_some_and(|a| a.alloc.contains_key(id));
    if allocated(part) {
        return Some(part.to_owned());
    }
    let ancestors = design.ancestors(&NodeRef::Part(Id::new(part)));
    ancestors
        .iter()
        .find(|n| matches!(n, NodeRef::Part(_)) && allocated(n.id()))
        .map(|n| n.id().to_owned())
        .or_else(|| design.system_of(part).map(|s| s.to_string()))
}

/// 質量: 部品ごとの 1 個あたりの質量と員数。行は `fune_projection::parts::mass_budget_items`（`structure.launch_fit` と同じ行）。
/// `mass` が書かれているのに読めない部品があれば、その部品を除いた合計を出さずに不足入力にする（書かれていないだけの部品は
/// `uncounted` に並べる）。
fn mass_items(ctx: &Context<'_>) -> Result<Vec<BudgetItem>, MissingInputs> {
    checked(ctx, |ctx| {
        let mut unreadable = MissingInputs::new();
        let items = fune_projection::parts::mass_budget_items(ctx, &mut unreadable);
        unreadable.retain_parts(|id| {
            let part = ctx.resolved.parts.get(id);
            part.is_some_and(|p| p.is_written("mass"))
        });
        unreadable.finish(|| Some(items))
    })
}

/// 質量の部品の行と、記録したハーネス。不足は両方をまとめて返す。
fn mass_inputs(
    ctx: &Context<'_>,
) -> Result<(Vec<BudgetItem>, Option<harness::Recorded>), Uncounted> {
    match (mass_items(ctx), harness::require_recorded(ctx.design)) {
        (Ok(items), harness) => Ok((items, harness?)),
        (Err(mut parts), Err(Uncounted::Missing(harness))) => {
            parts.extend(harness);
            Err(parts.into())
        }
        (Err(_), Err(failed)) => Err(failed),
        (Err(parts), Ok(_)) => Err(parts.into()),
    }
}

/// 読めない質量があって合計が出ないときの、読めた部品（とハーネス、求められれば推薬）だけの値。
fn readable_mass_items(s: &Snapshot, ctx: &Context<'_>) -> Result<Vec<BudgetItem>> {
    // 不足入力はバジェットの `missing` が持つ
    let mut items = fune_projection::parts::mass_budget_items(ctx, &mut MissingInputs::new());
    // ハーネスは暫定見積もりと記録の大きいほうなので、読めない記録があっても、読めた値で出した行は下限になる
    let recorded = harness::recorded(&s.design, &mut MissingInputs::new())?;
    items.extend(harness::row(&s.design, &items, recorded)?.item);
    if let propellant::Load::Loaded(kg, ..) = propellant::load(s, ctx) {
        items.push(propellant::item(kg));
    }
    Ok(items)
}

/// 配分の上限（SI。**上限は要求が持つ**: `verify.budget` がこの種類の要求のうち最も厳しいもの。`Design::budget_limit`）と
/// システム余裕（比。配分が無ければ 0）。
pub(crate) fn allocated(design: &Design, kind: BudgetKind) -> (Option<f64>, f64) {
    let alloc = design.budget.allocation.get(kind);
    (
        design.budget_limit(kind).map(|c| c.si),
        alloc.map_or(0.0, |a| a.system_margin),
    )
}

fn rollup(items: &[BudgetItem], limit: Option<f64>, margin: f64) -> Result<BudgetRollup> {
    budget_rollup(items, limit, margin).map_err(analysis_error)
}

/// 配分の行（配分のキーの順、そのあとに配分の無い行、最後に「その他」）。行ごとの判定も `budget_rollup` で行う。
fn rows(design: &Design, kind: BudgetKind, items: &[BudgetItem]) -> Result<Vec<BudgetRow>> {
    let alloc = design.budget.allocation.get(kind);
    let dim = kind.dimension();
    let q = |v: f64| quantity_auto(v, dim);
    let placed: Vec<(Option<String>, &BudgetItem)> = items
        .iter()
        .map(|i| (row_of(design, alloc, &i.id), i))
        .collect();
    let mut keys: Vec<Option<String>> = alloc
        .map(|a| a.alloc.keys().cloned().map(Some).collect())
        .unwrap_or_default();
    for (key, _) in &placed {
        if !keys.contains(key) {
            keys.push(key.clone());
        }
    }
    keys.sort_by_key(Option::is_none);
    let mut out = Vec::new();
    for key in keys {
        let group: Vec<BudgetItem> = placed
            .iter()
            .filter(|(k, _)| *k == key)
            .map(|(_, i)| (*i).clone())
            .collect();
        let written = key
            .as_ref()
            .zip(alloc)
            .and_then(|(node, a)| a.alloc.get(node).map(|q| (node, q)));
        let allocated = written
            .map(|(node, q)| {
                q.si_as(dim).map_err(|e| {
                    let path = SettingPath::budget(&[kind.as_str(), "alloc", node]);
                    ServiceError::InvalidInput(format!("{path}: {e}"))
                })
            })
            .transpose()?;
        let r = rollup(&group, allocated, 0.0)?;
        out.push(BudgetRow {
            label: key.as_ref().map(|k| {
                k.parse::<AnalysisSystem>()
                    .ok()
                    .and_then(|s| fune_model::builtin::labels().section.get(s.as_str()))
                    .map(|l| l.label.clone())
                    .or_else(|| design.parts.get(k.as_str()).and_then(|p| p.label.clone()))
                    .unwrap_or_else(|| k.clone())
            }),
            label_en: key
                .as_ref()
                .and_then(|k| k.parse::<AnalysisSystem>().ok())
                .and_then(|s| fune_model::builtin::labels().section.get(s.as_str()))
                .and_then(|l| l.label_en.clone()),
            system: key
                .as_ref()
                .and_then(|k| {
                    k.parse::<AnalysisSystem>()
                        .ok()
                        .or_else(|| design.system_of(k))
                })
                .map(fune_projection::system::to_analysis),
            node: key,
            current: q(r.total),
            with_growth: q(r.total_with_growth),
            allocated: allocated.map(q),
            margin: r.margin.map(q),
            verdict: r.verdict,
            fill: FillRatio::used_over_limit(r.total_with_growth, allocated),
        });
    }
    Ok(out)
}

/// 数える前に決まる欄（見出し・上限・システム余裕・配分の注記）。合計と行は `fill` が入れる。
fn header(design: &Design, kind: BudgetKind, case: Option<String>) -> BudgetView {
    let dim = kind.dimension();
    let (limit, system_margin) = allocated(design, kind);
    let key = kind.to_string();
    let label = fune_model::builtin::enum_label("budget_kind", &key);
    let mut notes = Vec::new();
    let unread = design.unread_setting(&SettingPath::budget(&[])).is_some();
    if design.budget.allocation.get(kind).is_none() && !unread {
        notes.push(format!("budget/allocation.toml has no [{key}]"));
    }
    if design.budget_limit(kind).is_none() && design.unread_budget_limits(kind).is_empty() {
        notes.push(format!(
            "No requirement sets the {key} limit (an at_most requirement with verify.budget = \"{key}\")"
        ));
    }
    BudgetView {
        kind,
        system: crate::query::settings::budget_system(kind),
        label: label.map_or_else(|| key.clone(), |l| l.label.clone()),
        label_en: label.and_then(|l| l.label_en.clone()),
        case,
        limit: limit.map(|v| quantity_auto(v, dim)),
        limit_requirement: design.budget_limit(kind).map(|c| c.requirement),
        system_margin: crate::units::percent(system_margin),
        total: None,
        margin: None,
        verdict: None,
        fill: None,
        headline: None,
        rows: Vec::new(),
        modes: Vec::new(),
        propellant: None,
        retention: None,
        harness_allowance: None,
        harness_records: None,
        analysis: analysis_of(kind).to_owned(),
        mode: None,
        missing: Vec::new(),
        uncounted: Vec::new(),
        notes,
    }
}

/// 数えた結果から合計・余裕・判定・行を入れる。`Rows::Skippable` で読めなかった配分の行の誤りを返す。
fn fill(
    design: &Design,
    view: &mut BudgetView,
    mut counted: Counted,
    mode: Rows,
) -> Result<Option<String>> {
    let dim = view.kind.dimension();
    let q = |v: f64| quantity_auto(v, dim);
    let (limit, system_margin) = allocated(design, view.kind);
    let mut rows_error = None;
    view.rows = match rows(design, view.kind, &counted.items) {
        Ok(rows) => rows,
        Err(e) if mode == Rows::Skippable => {
            rows_error = Some(e.to_string());
            Vec::new()
        }
        Err(e) => return Err(e),
    };
    if view.kind == BudgetKind::Mass {
        let row = harness::row(design, &counted.items, counted.harness.take())?;
        view.harness_allowance = row.allowance.map(q);
        view.harness_records = row.records;
        counted.items.extend(row.item);
    }
    if let Some((retention, stored)) = counted.retained {
        view.retention = Some(quantity_auto(retention.value(), "Time"));
        // 全体の保持量は解析の値を使う（部品行を足す順序による丸めの差を避ける）。
        counted.items = vec![BudgetItem::counted("", stored.value(), 1)];
    }
    let total = rollup(&counted.items, limit, system_margin)?;
    view.total = Some(q(total.total_with_growth));
    view.margin = total.margin.map(q);
    view.verdict = total.verdict;
    view.fill = FillRatio::used_over_limit(total.total_with_growth, limit);
    view.propellant = counted
        .propellant
        .map(|load| propellant::view(load, &counted.items, limit, system_margin))
        .transpose()?;
    view.headline = headline(view);
    view.modes = counted.modes;
    view.uncounted = counted.uncounted;
    view.mode = counted.mode;
    Ok(rows_error)
}

/// 見出しの合計: 推薬を数えたときは推薬込み、そうでなければ乾燥（質量以外はそのバジェットの合計）。合計が無ければ None。
fn headline(view: &BudgetView) -> Option<BudgetHeadline> {
    if let Some(BudgetPropellant::Counted { wet, .. }) = &view.propellant {
        return Some(BudgetHeadline {
            basis: BudgetBasis::Wet,
            total: (**wet).clone(),
        });
    }
    Some(BudgetHeadline {
        basis: BudgetBasis::Dry,
        total: BudgetTotal {
            total: view.total.clone()?,
            margin: view.margin.clone(),
            verdict: view.verdict,
            fill: view.fill,
        },
    })
}
