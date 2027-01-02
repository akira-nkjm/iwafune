//! `fune analyze`・`fune budget`

use super::common::{verdict_cell, verdict_line, verdict_word_cell};
use crate::args::AnalyzeArgs;
use crate::output::{C, Out};
use fune_service::dto::{
    AnalysisInputSource, AnalysisKind, AnalysisRunStatus, BudgetPropellant, BudgetRequest,
    BudgetRow, BudgetUncounted, BudgetView, KpiView, MissingInput, QuantityView,
    RunAnalysisRequest,
};
use fune_service::{ServiceError, Workspace, analysis, budget, query};

/// `fune analyze <id> [--case X] [--input in.json] [--ops ops.json]`
pub fn run(ws: &Workspace, a: &AnalyzeArgs, out: &Out) -> anyhow::Result<u8> {
    if a.approve || a.rerun {
        let message = "--approve and --rerun are for your own analyses (`tools.<ID>`)";
        return Err(ServiceError::InvalidInput(message.to_owned()).into());
    }
    let source = match &a.input {
        Some(path) => AnalysisInputSource::Given {
            input: serde_json::from_str(&std::fs::read_to_string(path)?)?,
        },
        None => AnalysisInputSource::Design,
    };
    let ops = match &a.ops {
        Some(path) => super::ops::ops_from_file(path)?,
        None => Vec::new(),
    };
    let req = RunAnalysisRequest {
        case: a.case.clone(),
        configuration: a.configuration.clone(),
        source,
        ops,
        detail: a.detail,
    };
    let r = analysis::run_analysis(ws, &a.target, &req)?;
    if out.json {
        out.json(&r)?;
        return Ok(u8::from(analysis::fails(&r)));
    }
    match r.status {
        AnalysisRunStatus::Ok => out.ok(format!("{} ran", r.id)),
        AnalysisRunStatus::MissingInputs => {
            out.fail(format!("{}: missing inputs ({})", r.id, r.missing.len()))
        }
        AnalysisRunStatus::Failed => out.fail(format!(
            "{} failed: {}",
            r.id,
            r.error.clone().unwrap_or_default()
        )),
    }
    print_missing(&r.missing, out);
    print_kpis(&r.kpis, out);
    print_checks(&r.checks, out);
    if let Some(v) = &r.space_weather {
        let fetched = v.fetched_at.as_deref().unwrap_or("no fetch time recorded");
        println!(
            "{}",
            out.dim(format!(
                "Space weather table: {} to {} (fetched {fetched}, SHA-256 {})",
                v.first_date, v.last_date, v.sha256
            ))
        );
    }
    super::output_tables::print(&r, out);
    if r.status == AnalysisRunStatus::Ok {
        println!("{}", out.dim("Use --json for the full result"));
    }
    Ok(u8::from(analysis::fails(&r)))
}

/// 足りない入力の表（解析とバジェットで同じ形）。
pub(super) fn print_missing(missing: &[MissingInput], out: &Out) {
    if missing.is_empty() {
        return;
    }
    let mut t = out.table(&["Missing input", "Reason"]);
    for m in missing {
        t.row(vec![C::Strong(m.path.clone()), C::Text(m.reason.clone())]);
    }
    t.print();
    super::fix_hints::print_fixes(missing, out);
}

/// KPI（代表値・判定。選び方は service の `analysis::kpi`）を表にする。判定を数える KPI は数を出す。
fn print_kpis(kpis: &[KpiView], out: &Out) {
    if kpis.is_empty() {
        return;
    }
    let mut t = out.table(&["", "KPI", "Value"]).numeric(&[2]);
    for k in kpis {
        let value = match (&k.value, k.tally) {
            (Some(v), _) => C::Num(v.display.clone()),
            (None, Some(t)) => C::Text(tally_text(t)),
            (None, None) => C::Dim("—".into()),
        };
        let mark = k.verdict.map_or(C::Dim(String::new()), verdict_cell);
        t.row(vec![
            mark,
            C::Strong(query::english(&k.label, Some(&k.label_en)).to_owned()),
            value,
        ]);
    }
    t.print();
}

/// 判定を数える KPI の文（承知済みの所見があれば、その数も添える）。
fn tally_text(t: fune_service::dto::KpiTally) -> String {
    let main = if t.flagged == 0 {
        format!("All OK ({})", t.checked)
    } else {
        format!("{} / {} need review", t.flagged, t.checked)
    };
    match t.acknowledged {
        Some(n) if n > 0 => format!("{main}, {n} acknowledged"),
        _ => main,
    }
}

/// 出力の `checks`（どの解析も同じ形）を表にする。モードごとなど同じ項目が並ぶので、対象の列を付ける。
pub(super) fn print_checks(checks: &[fune_service::dto::CheckView], out: &Out) {
    if checks.is_empty() {
        return;
    }
    let mut t = out.table(&["Verdict", "Target", "Item", "Detail"]);
    for c in checks {
        t.row(vec![
            verdict_word_cell(c.verdict),
            C::Text(c.scope.clone().unwrap_or_default()),
            C::Text(query::english(&c.label, c.label_en.as_deref()).to_owned()),
            C::Dim(query::english(&c.message, c.message_en.as_deref()).to_owned()),
        ]);
    }
    t.print();
}

/// `fune analyze ls`（プロジェクトが無くても使える）。
pub fn ls(out: &Out) -> anyhow::Result<u8> {
    let entries = analysis::analysis_catalog()?;
    // 並びは解析の一覧（catalog）のまま: 系の決まった順、そのあとに前提条件の話題
    if out.json {
        out.json(&entries)?;
        return Ok(0);
    }
    let mut t = out.table(&["Area", "ID", "Name", "Kind", "Input"]);
    for e in &entries {
        let kind = kind_text(e.info.kind);
        t.row(vec![
            C::Text(fune_service::analysis::area_key(e.info.area).to_owned()),
            C::Strong(e.info.id.clone()),
            C::Text(query::english(&e.info.title, Some(&e.info.title_en)).to_owned()),
            C::Text(kind.to_owned()),
            C::Verdict(
                if e.projectable {
                    "built from design"
                } else {
                    "unsupported"
                }
                .to_owned(),
                e.projectable,
            ),
        ]);
    }
    t.print();
    Ok(0)
}

/// `fune budget mass|power|data [--case HOT] [--ops ops.json]`。入力が足りないか判定（質量は乾燥と推薬込み）が違反なら 1 で終わる。
pub fn budget(
    ws: &Workspace,
    kind: &str,
    case: Option<&str>,
    ops: Option<&std::path::Path>,
    out: &Out,
) -> anyhow::Result<u8> {
    let req = BudgetRequest {
        case: case.map(str::to_owned),
        ops: match ops {
            Some(path) => super::ops::ops_from_file(path)?,
            None => Vec::new(),
        },
    };
    let b = budget::budget(ws, budget::parse_kind(kind)?, &req)?;
    let failed = budget::failure::fails(&b);
    if out.json {
        out.json(&b)?;
        return Ok(u8::from(failed));
    }
    print_budget(&b, out);
    Ok(u8::from(failed))
}

/// 配分の行の名前（「その他」の行は service が null で返すので、ここで文言を付ける）。
fn row_name(r: &BudgetRow) -> String {
    r.label
        .as_deref()
        .map(|l| query::english(l, r.label_en.as_deref()).to_owned())
        .or_else(|| r.node.clone())
        .unwrap_or_else(|| "(other)".to_owned())
}

/// 解析の種類の言い方（`analyze ls`）。
pub(super) fn kind_text(kind: AnalysisKind) -> &'static str {
    match kind {
        AnalysisKind::Steady => "steady",
        AnalysisKind::TimeSeries => "time series",
    }
}

fn opt_cell(q: &Option<QuantityView>) -> C {
    q.as_ref()
        .map_or(C::Dim("—".into()), |q| C::Num(q.display.clone()))
}

fn opt_text(q: &Option<QuantityView>) -> String {
    q.as_ref().map_or("—".to_owned(), |q| q.display.clone())
}

fn print_budget(b: &BudgetView, out: &Out) {
    let case = b
        .case
        .as_ref()
        .map(|c| format!("  case {c}"))
        .unwrap_or_default();
    let mode = b
        .mode
        .as_ref()
        .map(|m| format!("  mode {m}"))
        .unwrap_or_default();
    out.heading(&format!(
        "{} budget",
        query::english(&b.label, b.label_en.as_deref())
    ));
    println!("{}", out.dim(format!("{}{case}{mode}", b.analysis)));
    if let Some(retention) = &b.retention {
        println!("{}", out.dim(format!("Retention {}", retention.display)));
    }
    let Some(total) = &b.total else {
        out.fail(format!("Missing inputs ({})", b.missing.len()));
        print_missing(&b.missing, out);
        return;
    };
    let mut t = out
        .table(&["", "Row", "Current", "With growth", "Allocated", "Margin"])
        .numeric(&[2, 3, 4, 5]);
    for r in &b.rows {
        t.row(vec![
            r.verdict.map_or(C::Dim(String::new()), verdict_cell),
            C::Strong(row_name(r)),
            C::Num(r.current.display.clone()),
            C::Num(r.with_growth.display.clone()),
            opt_cell(&r.allocated),
            opt_cell(&r.margin),
        ]);
    }
    let propellant = match &b.propellant {
        Some(BudgetPropellant::Counted { loaded, .. }) => Some(loaded),
        _ => None,
    };
    // ハーネス（暫定見積もりか記録の質量）と推薬は成長余裕を掛けず、配分の行でもない。
    for (name, mass) in [
        ("Harness allowance", b.harness_allowance.as_ref()),
        ("Harness", b.recorded_harness()),
        ("Propellant", propellant),
    ]
    .into_iter()
    .filter_map(|(name, mass)| Some((name, mass?)))
    {
        t.row(vec![
            C::Text(String::new()),
            C::Strong(name.into()),
            C::Num(mass.display.clone()),
            C::Num(mass.display.clone()),
            C::Dim("—".into()),
            C::Dim("—".into()),
        ]);
    }
    t.print();
    let name = if b.propellant.is_some() {
        "Dry total"
    } else {
        "Total"
    };
    let line = format!(
        "{name} {}  limit {} (system margin {})  margin {}",
        total.display,
        opt_text(&b.limit),
        b.system_margin.display,
        opt_text(&b.margin)
    );
    verdict_line(b.verdict, line, out);
    if let Some(p) = &b.propellant {
        print_propellant(p, out);
    }
    print_uncounted(&b.uncounted, out);
    print_harness(b, out);
    for n in &b.notes {
        out.warn(n);
    }
}

/// 値が無くて合計に数えなかった部品（0 とはみなしていない）。電力は数えなかったモードも添える。
fn print_uncounted(list: &[BudgetUncounted], out: &Out) {
    if list.is_empty() {
        return;
    }
    let names: Vec<String> = list
        .iter()
        .map(|u| {
            let name = fune_service::query::name_with_id(Some(&u.label), &u.part);
            if u.modes.is_empty() {
                name
            } else {
                format!("{name} [{}]", u.modes.join(", "))
            }
        })
        .collect();
    out.warn(format!(
        "Parts not counted in the total because they have no value ({}; not treated as 0): {}",
        list.len(),
        names.join(", ")
    ));
}

/// 記録したハーネスのうち、合計に使わなかった質量と、値が無くて数えられなかった線。
fn print_harness(b: &BudgetView, out: &Out) {
    let Some(records) = &b.harness_records else {
        return;
    };
    if b.harness_allowance.is_some() {
        println!(
            "{}",
            out.dim(format!(
                "Harness records with a known mass: {} in total. The larger harness allowance is used",
                records.mass.display
            ))
        );
    }
    if !records.uncounted.is_empty() {
        let names: Vec<String> = records
            .uncounted
            .iter()
            .map(|h| format!("{} (needs {})", h.harness, h.needs.join(", ")))
            .collect();
        out.warn(format!(
            "Harnesses whose mass is not known ({}; not treated as 0): {}",
            names.len(),
            names.join(", ")
        ));
    }
}

/// 推薬込みの合計か、推薬を数えなかった理由（文言はここで付ける）。
fn print_propellant(p: &BudgetPropellant, out: &Out) {
    match p {
        BudgetPropellant::Counted {
            analysis,
            wet,
            tanks,
            uncounted_unloading,
            ..
        } => {
            verdict_line(
                wet.verdict,
                format!(
                    "Total with propellant {}  margin {}  (propellant from {analysis})",
                    wet.total.display,
                    opt_text(&wet.margin)
                ),
                out,
            );
            // 複数のタンクがあるときは、タンクごとの積む推薬と容積の余裕
            if tanks.len() > 1 {
                for t in tanks {
                    println!(
                        "{}",
                        out.dim(format!(
                            "  Tank {}: loaded {}  volume margin {}",
                            t.id,
                            t.loaded.display,
                            opt_text(&t.margin)
                        ))
                    );
                }
            }
            if let Some(u) = uncounted_unloading {
                out.warn(u.message());
            }
        }
        BudgetPropellant::NoPropulsion => {
            println!(
                "{}",
                out.dim("Propellant not counted: no propulsion (maneuvers or propulsion parts)")
            );
        }
        BudgetPropellant::Missing { missing } => {
            out.warn(format!(
                "Propellant not counted: missing propulsion inputs ({})",
                missing.len()
            ));
            print_missing(missing, out);
        }
        BudgetPropellant::Failed { message } => {
            out.warn(format!(
                "Propellant not counted: the propulsion analysis failed: {message}"
            ));
        }
    }
}
