//! 要求が指す自作の解析（`tools.<ID>`）の判定。解析とケースの組ごとに 1 回だけ調べる（動かすときも 1 回だけ動かす）。

use super::{Outcome, judge_analysis, unverified};
use crate::dto::{AnalysisRunStatus, CheckView, ComplianceCase, NotVerifiedReason};
use crate::tool::ToolRun;
use crate::tool::verify::{Evidence, evidence};
use crate::workspace::{Snapshot, Workspace};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;

/// 調べた結果。
enum Found {
    Run(Box<ToolRun>, Vec<CheckView>),
    Unverified(NotVerifiedReason, String),
}

/// 解析の ID とケース。
type Key = (String, Option<String>);

/// 1 つの適合表の中で使う、自作の解析の結果。
pub(super) struct Tools<'a> {
    ws: &'a Workspace,
    /// 動かしてよいときの、止める旗
    run: Option<&'a AtomicBool>,
    found: RefCell<BTreeMap<Key, Rc<Found>>>,
}

impl<'a> Tools<'a> {
    pub(super) fn new(ws: &'a Workspace, run: Option<&'a AtomicBool>) -> Self {
        Self {
            ws,
            run,
            found: RefCell::default(),
        }
    }

    /// 解析 `id` の結果から、`key` に当たる判定を選ぶ。
    pub(super) fn judge(
        &self,
        snapshot: &Snapshot,
        id: &str,
        key: Option<&str>,
        case: Option<String>,
    ) -> ComplianceCase {
        let wanted = (id.to_owned(), case.clone());
        let known = self.found.borrow().get(&wanted).cloned();
        let found = known.unwrap_or_else(|| {
            let found = Rc::new(self.look(snapshot, id, case.as_deref()));
            self.found.borrow_mut().insert(wanted, found.clone());
            found
        });
        match &*found {
            Found::Unverified(reason, detail) => unverified(case, *reason, Some(detail.clone())),
            Found::Run(run, checks) => {
                let outcome = Outcome {
                    case: run.case.as_deref(),
                    status: run.status,
                    missing: &run.missing,
                    error: run.error.as_deref(),
                    checks,
                };
                judge_analysis(outcome, key, case)
            }
        }
    }

    fn look(&self, snapshot: &Snapshot, id: &str, case: Option<&str>) -> Found {
        match evidence(self.ws, snapshot, id, case, self.run) {
            Ok(Evidence::Run(run)) => {
                debug_assert!(run.status == AnalysisRunStatus::Ok || run.checks.is_empty());
                let checks = run.checks.iter().enumerate();
                let checks = checks
                    .map(|(i, c)| CheckView::from_check(c.clone(), format!("/checks/{i}"), None))
                    .collect();
                Found::Run(run, checks)
            }
            Ok(Evidence::NotRun(why)) => Found::Unverified(NotVerifiedReason::NotRun, why),
            Err(e) if e.kind() == crate::ErrorKind::NotFound => {
                Found::Unverified(NotVerifiedReason::UnknownTarget, e.to_string())
            }
            Err(e) => Found::Unverified(NotVerifiedReason::Failed, e.to_string()),
        }
    }
}
