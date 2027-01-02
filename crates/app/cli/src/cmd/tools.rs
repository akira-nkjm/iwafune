//! `fune tool …`・`fune analyze tools.<ID>`（自作の解析）

use super::analyze::print_missing;
use super::common::{verdict_word, verdict_word_cell};
use super::interrupt;
use crate::args::{AnalyzeArgs, ToolCmd};
use crate::output::{C, Out};
use fune_service::dto::AnalysisRunStatus;
use fune_service::tool::{
    self, ApprovalState, ApprovedTool, CreatedTool, KeptResult, Language, TOOL_PREFIX, ToolRun,
    ToolRunRequest, ToolSummary,
};
use fune_service::units::quantity_auto;
use fune_service::{ServiceError, Workspace};
use serde_json::Value;

/// 宣言していない出力を表に出す長さ（続きは `--json`）。
const PLAIN_WIDTH: usize = 80;

/// 自作の解析の ID か。
pub(super) fn is_tool(id: &str) -> bool {
    id.starts_with(TOOL_PREFIX)
}

/// `fune tool …`
pub(super) fn tool(ws: &Workspace, command: &ToolCmd, out: &Out) -> anyhow::Result<u8> {
    match command {
        ToolCmd::Ls => ls(ws, out),
        ToolCmd::New { id, rust } => {
            let language = if *rust {
                Language::Rust
            } else {
                Language::Python
            };
            created(&tool::new_tool(ws, id, language)?, out)
        }
        ToolCmd::Add { file, id } => created(&tool::add_tool(ws, file, id.as_deref())?, out),
        ToolCmd::Approve { id } => approve(ws, id, out),
    }
}

/// `fune tool ls`
fn ls(ws: &Workspace, out: &Out) -> anyhow::Result<u8> {
    let tools = tool::list_tools(ws)?;
    if out.json {
        out.json(&tools)?;
        return Ok(0);
    }
    if tools.is_empty() {
        println!("No analyses of your own yet; fune tool new <ID> creates one");
        return Ok(0);
    }
    let mut t = out.table(&["ID", "Name", "Runs", "Code", "Results"]);
    for tool in &tools {
        t.row(vec![
            C::Strong(tool.id.clone()),
            C::Text(tool.label.clone().unwrap_or_default()),
            C::Dim(tool.program.clone().unwrap_or_default()),
            C::Text(code(tool)),
            C::Text(results(&tool.results)),
        ]);
    }
    t.print();
    Ok(0)
}

/// 許可の状態か、動かせない理由。
fn code(tool: &ToolSummary) -> String {
    match (&tool.problem, tool.approval) {
        (Some(problem), _) => problem.clone(),
        (None, Some(ApprovalState::Approved)) => "approved".to_owned(),
        (None, Some(ApprovalState::Changed)) => {
            let changes = tool.changes.as_ref().map(tool::Changes::summary);
            format!("needs approval again ({})", changes.unwrap_or_default())
        }
        (None, _) => "not approved".to_owned(),
    }
}

/// ケースごとの、残っている結果（`hot: ok, no case: outdated`）。
fn results(kept: &[KeptResult]) -> String {
    let one = |r: &KeptResult| {
        let state = match (r.current, r.verdict) {
            (false, _) => "outdated",
            (true, None) => "ok, no checks",
            (true, Some(verdict)) => verdict_word(verdict),
        };
        format!("{}: {state}", r.case.as_deref().unwrap_or("no case"))
    };
    kept.iter().map(one).collect::<Vec<_>>().join("; ")
}

/// `fune tool new`・`fune tool add` の結果。
fn created(c: &CreatedTool, out: &Out) -> anyhow::Result<u8> {
    if out.json {
        out.json(c)?;
        return Ok(0);
    }
    out.ok(format!("Created {}", c.folder));
    for file in &c.files {
        println!("  {}", out.dim(file));
    }
    for note in &c.notes {
        out.warn(note);
    }
    println!("Next:");
    for step in &c.next {
        println!("  {step}");
    }
    Ok(0)
}

/// `fune tool approve <ID>`
fn approve(ws: &Workspace, id: &str, out: &Out) -> anyhow::Result<u8> {
    let approved = tool::approve_tool(ws, id)?;
    if out.json {
        out.json(&approved)?;
    } else {
        print_approved(&approved, out);
        println!(
            "{}",
            out.dim(format!("Run it with fune analyze {}", approved.id))
        );
    }
    Ok(0)
}

/// 許可した中身。
fn print_approved(a: &ApprovedTool, out: &Out) {
    out.ok(match &a.changes {
        None => format!("Approved {} for the first time", a.id),
        Some(c) if c.is_empty() => format!("{} was approved already; nothing has changed", a.id),
        Some(c) => format!("Approved {} again ({})", a.id, c.summary()),
    });
    println!("  {} runs {}", a.folder.display(), a.program);
    println!("  {}", out.dim(a.files.join(", ")));
}

/// `fune analyze tools.<ID> [--approve] [--rerun] [--case X] [--ops ops.json]`
pub(super) fn run(ws: &Workspace, a: &AnalyzeArgs, out: &Out) -> anyhow::Result<u8> {
    if a.input.is_some() || a.detail {
        let message = format!(
            "--input and --detail do not apply to your own analyses ({})",
            a.target
        );
        return Err(ServiceError::InvalidInput(message).into());
    }
    let req = ToolRunRequest {
        case: a.case.clone(),
        configuration: a.configuration.clone(),
        ops: match &a.ops {
            Some(path) => super::ops::ops_from_file(path)?,
            None => Vec::new(),
        },
        approve: a.approve,
        rerun: a.rerun,
    };
    let run = tool::run_tool(ws, &a.target, &req, interrupt::requested()?)?;
    if out.json {
        out.json(&run)?;
    } else {
        print(&run, out);
    }
    Ok(u8::from(run.fails()))
}

fn print(run: &ToolRun, out: &Out) {
    if let Some(approved) = &run.approved {
        print_approved(approved, out);
    }
    match run.status {
        AnalysisRunStatus::Ok if run.cached => out.ok(format!(
            "{}: the result of an earlier run with the same inputs and code (--rerun runs it again)",
            run.id
        )),
        AnalysisRunStatus::Ok => out.ok(format!("{} ran", run.id)),
        AnalysisRunStatus::MissingInputs => {
            out.fail(format!("{}: missing inputs ({})", run.id, run.missing.len()));
        }
        AnalysisRunStatus::Failed => {
            let error = run.error.as_deref().unwrap_or_default();
            out.fail(format!("{} failed: {error}", run.id));
            if !run.log.is_empty() {
                eprintln!("{}", out.dim("Log:"));
                eprintln!("{}", run.log.trim_end());
            }
        }
    }
    print_missing(&run.missing, out);
    for note in &run.notes {
        out.warn(note);
    }
    print_output(run, out);
    print_checks(run, out);
    if run.status == AnalysisRunStatus::Ok {
        println!("{}", out.dim("Use --json for the full result and the log"));
    }
}

fn print_output(run: &ToolRun, out: &Out) {
    if run.output.is_empty() {
        return;
    }
    let mut t = out.table(&["Output", "Value"]);
    for (name, value) in &run.output {
        let shown = match run.outputs.get(name) {
            Some(declared) => C::Text(quantity(&value["value"], &declared.dimension)),
            None => C::Dim(plain(value)),
        };
        let label = run.outputs.get(name).and_then(|o| o.label.as_ref());
        let name = label.map_or_else(|| name.clone(), |l| format!("{l} ({name})"));
        t.row(vec![C::Strong(name), shown]);
    }
    t.print();
}

/// SI の値（数・配列・`{ min, max }`）を、読みやすい単位で。
fn quantity(value: &Value, dimension: &str) -> String {
    match value {
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(|v| quantity(v, dimension)).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(ends) => {
            let end = |key: &str| {
                let value = ends.get(key).unwrap_or(&Value::Null);
                quantity(value, dimension)
            };
            format!("{} to {}", end("min"), end("max"))
        }
        value => value.as_f64().map_or_else(
            || value.to_string(),
            |v| quantity_auto(v, dimension).display,
        ),
    }
}

/// 宣言していない値（単位の無い、返されたままの形）。
fn plain(value: &Value) -> String {
    let text = match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let one_line = text.replace('\n', " ");
    if one_line.chars().count() <= PLAIN_WIDTH {
        return one_line;
    }
    let head: String = one_line.chars().take(PLAIN_WIDTH).collect();
    format!("{head}…")
}

fn print_checks(run: &ToolRun, out: &Out) {
    if run.checks.is_empty() {
        return;
    }
    let mut t = out.table(&["Verdict", "Item", "Detail"]);
    for c in &run.checks {
        t.row(vec![
            verdict_word_cell(c.verdict),
            C::Text(c.label.clone()),
            C::Dim(c.message.clone()),
        ]);
    }
    t.print();
}
