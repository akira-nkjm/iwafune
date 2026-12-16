//! `fune mode view`（`POST /system_modes/{system}` と同じ DTO を表にする）。
//! 値・合計・判定は service が作ったものをそのまま並べる（CLI は計算しない）。

use super::analyze::{print_checks, print_missing};
use super::common::{value_with_mark, verdict_cell};
use crate::args::ModeViewOpts;
use crate::output::{C, Out};
use fune_service::dto::{
    AnalysisRunStatus, ModeSummaryField, ModeSummaryLabel, ModeSummaryScope, ModeValuesView,
    PowerBudgetView, QuantityView, SystemModeView, SystemModesRequest, SystemModesView,
};
use fune_service::{Workspace, system_modes};

fn dash(q: Option<&QuantityView>) -> C {
    q.map_or(C::Dim("—".into()), |q| C::Num(q.display.clone()))
}

fn supply(b: Option<&PowerBudgetView>) -> C {
    dash(b.map(|b| &b.supply))
}

/// `fune mode view <SYSTEM> [--ops ops.json] [--case ID] [--analyzed] [--totals-only]`。
pub fn mode_view(
    ws: &Workspace,
    system: &str,
    opts: &ModeViewOpts,
    out: &Out,
) -> anyhow::Result<u8> {
    let req = SystemModesRequest {
        ops: match &opts.ops {
            Some(path) => super::ops::ops_from_file(path)?,
            None => Vec::new(),
        },
        case: opts.case.clone(),
        analyzed: opts.analyzed,
        summary: if opts.totals_only {
            ModeSummaryScope::Totals
        } else {
            ModeSummaryScope::All
        },
    };
    let view = system_modes::system_modes(ws, system_modes::parse_system(system)?, &req)?;
    let failed = system_modes::fails(&view);
    if out.json {
        out.json(&view)?;
        return Ok(u8::from(failed));
    }
    for eclipse in [false, true] {
        print_values(&view, eclipse, out);
    }
    print_aocs(&view, out);
    print_power(&view, out);
    if !view.checks.is_empty() {
        out.heading("Power balance checks");
        print_checks(&view.checks, out);
    }
    print_missing(&view.missing, out);
    Ok(u8::from(failed))
}

fn label_text(label: ModeSummaryLabel) -> &'static str {
    match label {
        ModeSummaryLabel::Power => "Total (with growth margin)",
        ModeSummaryLabel::DataRate => "Generation rate (before compression and packetization)",
        ModeSummaryLabel::Heat => "Internal heat dissipation",
        ModeSummaryLabel::Available => "Available",
        ModeSummaryLabel::Margin => "Margin (after system reserve)",
    }
}

fn values_of(m: &SystemModeView, eclipse: bool) -> &ModeValuesView {
    if eclipse { &m.eclipse } else { &m.sunlit }
}

/// 部品 × モードの値の表と、足もとの合計・収支の行（日照中・蝕中のどちらか）。
fn print_values(view: &SystemModesView, eclipse: bool, out: &Out) {
    if view.summary.is_empty() {
        return;
    }
    out.heading(if eclipse { "Eclipse" } else { "Sunlit" });
    let mut headers = vec!["Part"];
    headers.extend(view.modes.iter().map(|m| m.id.as_str()));
    let numeric: Vec<usize> = (1..headers.len()).collect();
    let mut t = out.table(&headers).numeric(&numeric);
    let parts: std::collections::BTreeSet<&String> = view
        .modes
        .iter()
        .flat_map(|m| values_of(m, eclipse).parts.keys())
        .collect();
    for part in parts {
        let mut cells = vec![C::Strong(part.clone())];
        cells.extend(view.modes.iter().map(|m| {
            dash(
                values_of(m, eclipse)
                    .parts
                    .get(part)
                    .and_then(Option::as_ref),
            )
        }));
        t.row(cells);
    }
    for row in &view.summary {
        let mut cells = vec![C::Strong(label_text(row.label).to_owned())];
        cells.extend(view.modes.iter().map(|m| {
            let v = values_of(m, eclipse);
            let q = match row.field {
                ModeSummaryField::Total => &v.total,
                ModeSummaryField::Available => &v.available,
                ModeSummaryField::Margin => &v.margin,
            };
            match (row.verdict, v.verdict, q) {
                (true, Some(verdict), Some(q)) => C::Num(value_with_mark(&q.display, verdict)),
                _ => dash(q.as_ref()),
            }
        }));
        t.row(cells);
    }
    t.print();
}

/// AOCS のモードごとの姿勢則と、解析の状態。
fn print_aocs(view: &SystemModesView, out: &Out) {
    if view.modes.iter().all(|m| m.aocs.is_none()) {
        return;
    }
    let mut t = out.table(&["Mode", "Attitude law", "RW", "Unloading", "Sensor FOV"]);
    let state = |s: &fune_service::dto::AocsAnalysisState| match s.status {
        AnalysisRunStatus::Ok => s.verdict.map_or_else(
            || C::Verdict("ok".to_owned(), true),
            |v| super::common::verdict_styled(v, super::common::verdict_word(v).to_owned()),
        ),
        AnalysisRunStatus::MissingInputs => C::Verdict("missing inputs".to_owned(), false),
        AnalysisRunStatus::Failed => C::Verdict("failed".to_owned(), false),
    };
    for m in &view.modes {
        let Some(a) = &m.aocs else { continue };
        t.row(vec![
            C::Strong(m.id.clone()),
            C::Text(a.attitude.law.map_or("—", |l| l.as_str()).to_owned()),
            state(&a.rw),
            state(&a.unloading),
            state(&a.sensor_fov),
        ]);
    }
    t.print();
}

/// 電源のモードごとの電力（`--analyzed`）: 判定と、日照中・蝕中の供給。
fn print_power(view: &SystemModesView, out: &Out) {
    if view.modes.iter().all(|m| m.power.is_none()) {
        return;
    }
    out.heading("Power budget");
    let mut t = out
        .table(&["", "Mode", "Sunlit supply", "Eclipse supply"])
        .numeric(&[2, 3]);
    for m in &view.modes {
        let Some(p) = &m.power else { continue };
        t.row(vec![
            p.verdict.map_or(C::Dim(String::new()), verdict_cell),
            C::Strong(m.id.clone()),
            supply(p.sunlit.as_ref()),
            supply(p.eclipse.as_ref()),
        ]);
    }
    t.print();
}
