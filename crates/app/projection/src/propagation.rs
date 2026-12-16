//! 要素で書いた軌道が `propagator = "numerical"` のとき、解析がどう伝播したか（数値伝播・J2 への戻し・解析的なまま）の記録。
//! **数値伝播にするかの判断は `OrbitSpec::with_numerical_mean`（sat-astro）だけが持ち**、ここはその結果を `Context` の入口
//! （`Context::case_trajectory` が数値、`Context::record_analytic_orbit` が解析的）から記録して service に渡す。
//! 戻す軌道の `fune check` の警告は `propagation_check`。記録は入力の組み立てを変えない。
//! 何も記録されない（`propagator = "numerical"` でない・軌道を伝播しない解析）ときは結果に何も足さない。

use sat_astro::ephem::CentralBody;
use sat_astro::force::{ForceConfig, LeftOutForce};
use std::sync::{Mutex, PoisonError};

/// 解析が `propagator = "numerical"` の軌道をどう扱ったか。強さの順（数値 > 戻し > 解析的）に 1 つだけ残す。
#[derive(Debug, Clone, PartialEq)]
pub enum PropagationReport {
    /// 軌道を要素から読む解析（長い期間・季節・高度低下など）。書かれた平均要素を解析的に伝播する。
    Analytic,
    /// 数値伝播にしたかったが、換算できない軌道なので J2 のまま（理由は sat-astro の誤り）。
    FellBack { reason: String },
    /// 時系列の軌道を数値伝播した（力は `forces`。機体の値が足りず外した力は `left_out`）。
    Numerical {
        central: CentralBody,
        forces: ForceConfig,
        left_out: Vec<LeftOutForce>,
    },
}

impl PropagationReport {
    fn rank(&self) -> u8 {
        match self {
            Self::Analytic => 0,
            Self::FellBack { .. } => 1,
            Self::Numerical { .. } => 2,
        }
    }
}

/// 1 回の射影が記録した [`PropagationReport`]（強いものを 1 つ残す）。`Context::with_propagation` で文脈に渡す。
#[derive(Debug, Default)]
pub struct PropagationLog(Mutex<Option<PropagationReport>>);

impl PropagationLog {
    /// 空の記録。
    pub fn new() -> Self {
        Self::default()
    }

    /// 1 件記録する（今あるものより強いときだけ置き換える）。
    pub(crate) fn record(&self, report: PropagationReport) {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.as_ref().is_none_or(|old| old.rank() < report.rank()) {
            *slot = Some(report);
        }
    }

    /// 記録したもの（無ければ `None`）。
    pub fn report(&self) -> Option<PropagationReport> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
