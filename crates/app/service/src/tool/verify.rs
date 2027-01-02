//! 要求の適合表のための実行。ふだんはコードを動かさず、許可のあるコードの残っている結果だけを使う。
//! 明示して頼まれたとき（`--run-tools`）だけ動かす。このときは許可を求めず、許可の記録も作らない（その 1 回だけの指示）。

use super::approval::{self, Approval};
use super::folder::Folder;
use super::run::{ToolRun, execute, find, prepare};
use crate::dto::AnalysisRunStatus;
use crate::error::Result;
use crate::workspace::{Snapshot, Workspace};
use std::sync::atomic::{AtomicBool, Ordering};

/// 判定に使う結果。
pub(crate) enum Evidence {
    Run(Box<ToolRun>),
    /// 使える結果が無く、動かしてもいない（理由）
    NotRun(String),
}

/// 解析 `id` の、ケース `case` での結果。`run` があれば、残っている結果が使えないときに動かす（立てると止まる旗）。
///
/// 許可の無いコードの残っている結果は使わない。`.fune/` に置かれたものを、誰が作ったか分からないため。
pub(crate) fn evidence(
    ws: &Workspace,
    snapshot: &Snapshot,
    id: &str,
    case: Option<&str>,
    run: Option<&AtomicBool>,
) -> Result<Evidence> {
    let tool = find(snapshot, id)?;
    let mut result = ToolRun::new(tool, case);
    let ready = match prepare(snapshot, tool, case, None) {
        Ok(ready) => ready,
        Err(missing) => {
            result.status = AnalysisRunStatus::MissingInputs;
            result.missing = crate::fixes::complete(snapshot, missing.into_vec());
            return Ok(Evidence::Run(Box::new(result)));
        }
    };
    ready.fill(&mut result);
    let on_case = case.map_or_else(String::new, |c| format!(" --case {c}"));
    let command = format!("fune analyze {}{on_case}", result.id);
    let folder = match (Folder::read(ws.root(), tool), run) {
        (Ok(folder), _) => folder,
        (Err(e), Some(_)) => return Err(e),
        (Err(e), None) => return Ok(Evidence::NotRun(e.to_string())),
    };
    let approved = approval::state_dir()
        .is_ok_and(|state| approval::check(&state, &folder) == Approval::Approved);
    let slot = ready.slot(ws.root(), &folder)?;
    let Some(cancel) = run else {
        if !approved {
            let what = "its code is not approved on this computer; read it, then run";
            return Ok(Evidence::NotRun(format!("{what} `{command} --approve`")));
        }
        if !result.take_kept(&slot, tool) {
            let what = "there is no result for the present inputs and code; run";
            return Ok(Evidence::NotRun(format!("{what} `{command}`")));
        }
        return Ok(Evidence::Run(Box::new(result)));
    };
    if cancel.load(Ordering::Relaxed) {
        return Ok(Evidence::NotRun("the run was cancelled".to_owned()));
    }
    let request = ready.request()?;
    execute(
        tool,
        &folder,
        &request,
        &slot,
        !approved,
        cancel,
        &mut result,
    )?;
    Ok(Evidence::Run(Box::new(result)))
}
