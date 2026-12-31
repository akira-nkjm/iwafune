//! 追加の解析の一覧と、許可・残っている結果の状態。コードは動かさない。

use super::approval::{self, Approval, Changes};
use super::cache;
use super::folder::Folder;
use super::run::{find, prepare};
use super::{TOOL_PREFIX, response};
use crate::error::{Result, ServiceError};
use crate::workspace::{Snapshot, Workspace};
use fune_model::design::Tool;
use fune_store::layout::{TOOLS_DIR, tool_file};
use sat_analysis::spec::Verdict;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;

/// 一覧の 1 行。
#[derive(Debug, Clone, Serialize)]
pub struct ToolSummary {
    /// `tools.<ID>`
    pub id: String,
    pub label: Option<String>,
    /// 動かすファイル
    pub program: Option<String>,
    /// 許可の状態（`problem` があれば、許可できないので null）
    pub approval: Option<ApprovalState>,
    /// 許可した後に変わったファイル
    pub changes: Option<Changes>,
    /// 動かせない理由（設定ファイルの誤り、無いファイル）
    pub problem: Option<String>,
    /// 残っている結果（ケースごと）
    pub results: Vec<KeptResult>,
}

/// 許可の状態。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalState {
    Approved,
    /// 許可した後に中身が変わった
    Changed,
    NotApproved,
}

/// あるケースで残っている結果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeptResult {
    /// ケースを選ばない実行なら null
    pub case: Option<String>,
    /// いまの入力とコードの結果か（ケースの形態で動かした場合）。false なら、前の入力かコードの結果しか無い
    pub current: bool,
    /// いまの結果の判定
    pub verdict: Option<Verdict>,
}

/// 設計にある追加の解析を、ID の順に。
pub fn list_tools(ws: &Workspace) -> Result<Vec<ToolSummary>> {
    let snapshot = ws.snapshot()?;
    let state = approval::state_dir()?;
    let mut ids: BTreeSet<String> = snapshot
        .design
        .tools
        .keys()
        .map(ToString::to_string)
        .collect();
    // 設定ファイルを読めなかったものは設計に無いので、フォルダからも拾う
    if let Ok(entries) = std::fs::read_dir(ws.root().join(TOOLS_DIR)) {
        ids.extend(
            entries
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .filter(|id| ws.root().join(tool_file(id)).is_file()),
        );
    }
    Ok(ids
        .iter()
        .map(|id| summary(ws, &snapshot, &state, id))
        .collect())
}

fn summary(ws: &Workspace, snapshot: &Snapshot, state: &Path, id: &str) -> ToolSummary {
    let tool = snapshot.design.tools.get(id);
    let mut row = ToolSummary {
        id: format!("{TOOL_PREFIX}{id}"),
        label: tool.and_then(|t| t.label.clone()),
        program: tool.and_then(|t| t.script.clone().or_else(|| t.bin.clone())),
        approval: None,
        changes: None,
        problem: None,
        results: Vec::new(),
    };
    let read = find(snapshot, id).and_then(|tool| Ok((tool, Folder::read(ws.root(), tool)?)));
    let current = match read {
        Ok((tool, folder)) => {
            let (approval, changes) = match approval::check(state, &folder) {
                Approval::Approved => (ApprovalState::Approved, None),
                Approval::Changed(changes) => (ApprovalState::Changed, Some(changes)),
                Approval::Never => (ApprovalState::NotApproved, None),
            };
            row.approval = Some(approval);
            row.changes = changes;
            Some((tool, folder))
        }
        Err(e) => {
            row.problem = Some(problem(&row.id, e));
            None
        }
    };
    row.results = cache::cases(ws.root(), id)
        .into_iter()
        .map(|case| {
            let kept = current.as_ref().and_then(|(tool, folder)| {
                verdict_now(ws, snapshot, tool, folder, case.as_deref())
            });
            KeptResult {
                case,
                current: kept.is_some(),
                verdict: kept.flatten(),
            }
        })
        .collect();
    row
}

/// 動かせない理由（一覧の行に ID があるので、頭の決まり文句と ID は除く）。
fn problem(id: &str, e: ServiceError) -> String {
    let ServiceError::Analysis(reason) = e else {
        return e.to_string();
    };
    let own = reason.strip_prefix(id).and_then(|r| r.strip_prefix(": "));
    own.map_or_else(|| reason.clone(), str::to_owned)
}

/// いまの入力とコードの結果が残っていれば、その判定（判定の無い結果なら `Some(None)`）。
fn verdict_now(
    ws: &Workspace,
    snapshot: &Snapshot,
    tool: &Tool,
    folder: &Folder,
    case: Option<&str>,
) -> Option<Option<Verdict>> {
    let ready = prepare(snapshot, tool, case, None).ok()?;
    let stored = ready.slot(ws.root(), folder).ok()?.load()?;
    let result = response::read(&stored.response, &tool.outputs).ok()?;
    Some(Verdict::worst(result.checks.iter().map(|c| c.verdict)))
}
