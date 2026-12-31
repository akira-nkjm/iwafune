//! 追加の解析の許可と実行の入口。

use super::approval::{self, Approval, Changes};
use super::cache::{Slot, Stored};
use super::folder::{Folder, Program};
use super::request::{InputQuantity, InputValue, Request, RequestContext};
use super::runner::{self, Failure};
use super::{TOOL_PREFIX, response};
use crate::dto::AnalysisRunStatus;
use crate::error::{Result, ServiceError};
use crate::preview::snapshot_with;
use crate::workspace::{Snapshot, Workspace};
use fune_model::design::{Tool, ToolOutput, UncertaintySide};
use fune_model::diagnostic::Severity;
use fune_projection::tool_inputs::{ToolInputs, ToolValue, tool_inputs};
use fune_projection::{Context, MissingInput, MissingInputs};
use sat_analysis::spec::{Check, Verdict};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// 時間制限の既定（`tool.toml` の `timeout` が無いとき）。
const DEFAULT_LIMIT: Duration = Duration::from_secs(60);

/// 実行の依頼。
#[derive(Debug, Clone, Default)]
pub struct ToolRunRequest {
    pub case: Option<String>,
    pub configuration: Option<String>,
    /// 保存していない編集（書き込まずに当てた設計から入力を集める）
    pub ops: Vec<fune_ops::Op>,
    /// 動かす前に、いまのコードを許可する
    pub approve: bool,
    /// 前の結果があっても動かす
    pub rerun: bool,
}

/// 実行の結果。
#[derive(Debug, Clone, Serialize)]
pub struct ToolRun {
    /// `tools.<ID>`
    pub id: String,
    pub case: Option<String>,
    pub configuration: Option<String>,
    /// 値を読んだ不確かさの側（ケースを選んでいなければ null）
    pub side: Option<UncertaintySide>,
    pub status: AnalysisRunStatus,
    /// 失敗の理由
    pub error: Option<String>,
    pub missing: Vec<MissingInput>,
    /// 入力についての注意
    pub notes: Vec<String>,
    /// コードに渡した値（SI）
    pub inputs: BTreeMap<String, InputValue>,
    /// 宣言した値は `{ value（SI）, unit, dimension }`、宣言していない値は返されたまま
    pub output: Map<String, Value>,
    /// `tool.toml` の出力の宣言（次元と表示名）
    pub outputs: BTreeMap<String, ToolOutput>,
    pub checks: Vec<Check>,
    pub verdict: Option<Verdict>,
    /// 入力もコードも同じ前の結果を使ったか（コードは動かしていない）
    pub cached: bool,
    /// 標準出力と標準エラーの末尾
    pub log: String,
    /// この依頼で許可したコード
    pub approved: Option<ApprovedTool>,
}

impl ToolRun {
    /// まだ何も集めていない実行。
    pub(super) fn new(tool: &Tool, case: Option<&str>) -> Self {
        Self {
            id: format!("{TOOL_PREFIX}{}", tool.id),
            case: case.map(str::to_owned),
            configuration: None,
            side: None,
            status: AnalysisRunStatus::Ok,
            error: None,
            missing: Vec::new(),
            notes: Vec::new(),
            inputs: BTreeMap::new(),
            output: Map::new(),
            outputs: tool.outputs.clone(),
            checks: Vec::new(),
            verdict: None,
            cached: false,
            log: String::new(),
            approved: None,
        }
    }

    /// 残っている結果があれば入れる。使える結果が無ければ false。
    pub(super) fn take_kept(&mut self, slot: &Slot, tool: &Tool) -> bool {
        let Some(stored) = slot.load() else {
            return false;
        };
        let Ok(result) = response::read(&stored.response, &tool.outputs) else {
            return false;
        };
        self.cached = true;
        accept(self, result, stored.log);
        true
    }

    /// 失敗か（組み込みの解析と同じ決まり: 実行が成功していないか、違反の判定がある）。
    pub fn fails(&self) -> bool {
        self.status != AnalysisRunStatus::Ok || self.verdict == Some(Verdict::Violation)
    }
}

/// 許可したコード。
#[derive(Debug, Clone, Serialize)]
pub struct ApprovedTool {
    /// `tools.<ID>`
    pub id: String,
    pub folder: PathBuf,
    /// 動かすファイル
    pub program: String,
    /// 許可したファイル（`program` を含む）
    pub files: Vec<String>,
    /// 前の許可との違い（初めての許可なら null）
    pub changes: Option<Changes>,
}

/// 解析 `id`（`tools.` は省ける）のいまのコードを許可する。動かさない。
pub fn approve_tool(ws: &Workspace, id: &str) -> Result<ApprovedTool> {
    let snapshot = ws.snapshot()?;
    approve(&Folder::read(ws.root(), find(&snapshot, id)?)?)
}

fn approve(folder: &Folder) -> Result<ApprovedTool> {
    let state = approval::state_dir()?;
    let changes = match approval::check(&state, folder) {
        Approval::Approved => Some(Changes::default()),
        Approval::Changed(changes) => Some(changes),
        Approval::Never => None,
    };
    approval::approve(&state, folder)?;
    let (Program::Python(program) | Program::Binary(program)) = &folder.program;
    Ok(ApprovedTool {
        id: format!("{TOOL_PREFIX}{}", folder.tool),
        folder: folder.dir.clone(),
        program: program.clone(),
        files: folder.contents.0.keys().cloned().collect(),
        changes,
    })
}

/// 解析 `id` を動かす。許可が無ければ `ToolNotApproved`。入力が足りなければ、許可によらず、動かさずに不足入力を返す。
/// `cancel` を立てると、動いているコードを止めて失敗として返す。
pub fn run_tool(
    ws: &Workspace,
    id: &str,
    req: &ToolRunRequest,
    cancel: &AtomicBool,
) -> Result<ToolRun> {
    let snapshot = snapshot_with(ws, &req.ops)?;
    let tool = find(&snapshot, id)?;
    crate::query::pose::require_configuration(&snapshot.design, req.configuration.as_deref())?;
    let folder = Folder::read(ws.root(), tool)?;
    let approved = req.approve.then(|| approve(&folder)).transpose()?;
    let mut run = ToolRun::new(tool, req.case.as_deref());
    run.approved = approved;
    let configuration = req.configuration.as_deref();
    let ready = match prepare(&snapshot, tool, req.case.as_deref(), configuration) {
        Ok(ready) => ready,
        Err(missing) => {
            run.status = AnalysisRunStatus::MissingInputs;
            run.missing = crate::fixes::complete(&snapshot, missing.into_vec());
            return Ok(run);
        }
    };
    ready.fill(&mut run);
    match approval::check(&approval::state_dir()?, &folder) {
        Approval::Approved => {}
        Approval::Never => return Err(not_approved(tool, "it has not been approved yet".into())),
        Approval::Changed(changes) => {
            let why = format!(
                "the folder differs from what was approved; {}",
                changes.summary()
            );
            return Err(not_approved(tool, why));
        }
    }
    let slot = ready.slot(ws.root(), &folder)?;
    execute(
        tool,
        &folder,
        &ready.request()?,
        &slot,
        req.rerun,
        cancel,
        &mut run,
    )?;
    Ok(run)
}

fn not_approved(tool: &Tool, reason: String) -> ServiceError {
    ServiceError::ToolNotApproved {
        tool: tool.id.to_string(),
        reason,
    }
}

/// 設計にある解析 `id`。設定ファイルに検査の誤りがあれば、動かさずにその誤りを返す。
pub(super) fn find<'a>(snapshot: &'a Snapshot, id: &str) -> Result<&'a Tool> {
    let name = id.strip_prefix(TOOL_PREFIX).unwrap_or(id);
    let file = fune_store::layout::tool_file(name);
    let problems: Vec<String> = snapshot
        .diagnostics
        .iter()
        .map(|d| &d.diagnostic)
        .filter(|d| d.severity == Severity::Error && d.file.as_deref() == Some(file.as_str()))
        .map(|d| format!("{} ({})", d.message, d.code))
        .collect();
    if !problems.is_empty() {
        let problems = problems.join("; ");
        return Err(ServiceError::Analysis(format!(
            "{file} has errors: {problems}"
        )));
    }
    snapshot
        .design
        .tools
        .get(name)
        .ok_or_else(|| ServiceError::not_found("analysis", format!("{TOOL_PREFIX}{name}")))
}

/// 集め終えた入力。コードに渡すものと、結果の置き場所がこれで決まる。
pub(super) struct Ready {
    id: String,
    context: RequestContext,
    inputs: BTreeMap<String, InputValue>,
    notes: Vec<String>,
}

impl Ready {
    /// 集めた条件と入力を、実行の結果に写す。
    pub(super) fn fill(&self, run: &mut ToolRun) {
        run.side = self.context.side;
        run.configuration.clone_from(&self.context.configuration);
        run.notes.clone_from(&self.notes);
        run.inputs.clone_from(&self.inputs);
    }

    /// コードに渡す JSON。
    pub(super) fn request(&self) -> Result<String> {
        let request = Request::new(self.id.clone(), self.context.clone(), self.inputs.clone());
        serde_json::to_string(&request).map_err(|e| ServiceError::Internal(e.to_string()))
    }

    /// この入力とコードの結果の置き場所。
    pub(super) fn slot(&self, root: &Path, folder: &Folder) -> Result<Slot> {
        let request = self.request()?;
        Ok(Slot::new(
            root,
            folder,
            self.context.case.as_deref(),
            &request,
        ))
    }
}

/// ケースと形態に合わせて入力を集める（コードも許可も見ない）。
pub(super) fn prepare(
    snapshot: &Snapshot,
    tool: &Tool,
    case: Option<&str>,
    configuration: Option<&str>,
) -> std::result::Result<Ready, MissingInputs> {
    let ctx = Context::new(&snapshot.design, &snapshot.resolved, case)?;
    let ToolInputs {
        values,
        configuration,
        uncounted,
    } = tool_inputs(&ctx, tool, configuration)?;
    let mut ready = Ready {
        id: format!("{TOOL_PREFIX}{}", tool.id),
        context: RequestContext {
            case: case.map(str::to_owned),
            configuration: configuration.map(|(id, _)| id),
            side: ctx.case.map(|c| c.side.unwrap_or(UncertaintySide::Nominal)),
        },
        inputs: BTreeMap::new(),
        notes: Vec::new(),
    };
    if !uncounted.is_empty() {
        ready.notes.push(format!(
            "The mass properties leave out the parts without a mass: {}",
            uncounted.join(", ")
        ));
    }
    let mut m = MissingInputs::new();
    for (name, value) in values {
        match input_value(value) {
            Ok(value) => {
                ready.inputs.insert(name, value);
            }
            Err(e) => m.push(
                fune_model::Target::Project,
                format!("Input `{name}` of {}: {e}", ready.id),
            ),
        }
    }
    m.finish(|| Some(ready))
}

fn input_value(value: ToolValue) -> std::result::Result<InputValue, sat_units::UnitError> {
    Ok(match value {
        ToolValue::Quantity { value, dimension } => {
            InputValue::Quantity(InputQuantity::si(value, &dimension)?)
        }
        ToolValue::Curve {
            at,
            at_dimension,
            values,
            dimension,
        } => InputValue::Curve {
            at: InputQuantity::si(at.into(), &at_dimension)?,
            values: InputQuantity::si(values.into(), &dimension)?,
        },
        ToolValue::Plain(value) => InputValue::Plain(value),
    })
}

/// 前の結果を使うか、コードを動かして、結果を `run` に入れる。
pub(super) fn execute(
    tool: &Tool,
    folder: &Folder,
    request: &str,
    slot: &Slot,
    rerun: bool,
    cancel: &AtomicBool,
    run: &mut ToolRun,
) -> Result<()> {
    let limit = limit(tool)?;
    if !rerun && run.take_kept(slot, tool) {
        return Ok(());
    }
    let done =
        runner::run(folder, request, limit, cancel).and_then(|written| {
            match response::read(&written.response, &tool.outputs) {
                Ok(result) => Ok((result, written)),
                Err(error) => Err(Failure {
                    error,
                    log: written.log,
                }),
            }
        });
    match done {
        Ok((result, written)) => {
            let stored = Stored {
                response: written.response,
                log: written.log,
            };
            if let Err(e) = slot.store(&stored) {
                run.notes.push(format!(
                    "The result could not be kept for the next run: {e}"
                ));
            }
            accept(run, result, stored.log);
        }
        Err(Failure { error, log }) => {
            run.status = AnalysisRunStatus::Failed;
            run.error = Some(error);
            run.log = log;
        }
    }
    Ok(())
}

fn accept(run: &mut ToolRun, result: response::ToolResult, log: String) {
    run.verdict = Verdict::worst(result.checks.iter().map(|c| c.verdict));
    run.output = result.output;
    run.checks = result.checks;
    run.log = log;
}

fn limit(tool: &Tool) -> Result<Duration> {
    let Some(timeout) = &tool.timeout else {
        return Ok(DEFAULT_LIMIT);
    };
    let wrong = |e: String| ServiceError::Analysis(format!("tools.{}: `timeout`: {e}", tool.id));
    let seconds = timeout.si_as("Time").map_err(|e| wrong(e.to_string()))?;
    Duration::try_from_secs_f64(seconds).map_err(|e| wrong(e.to_string()))
}
