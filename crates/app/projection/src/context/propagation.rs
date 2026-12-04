//! 長い期間の解析が「軌道を要素から解析的に伝播する」ことを記録する（[`Context::record_analytic_orbit`]）。
//! 数値伝播を当てる側（`Context::numerical_if_requested`）は `case_orbit`。

use super::Context;
use crate::propagation::PropagationReport;
use fune_model::design::{OrbitSource, PropagatorKind};

impl Context<'_> {
    /// 長い期間を要素から解析的に伝播する解析（季節・高度低下・太陽距離・ミッション幾何）が呼ぶ。効いている軌道が要素で書かれ
    /// `propagator = "numerical"` なら、「この解析は解析的なまま」を記録する（結果の注意になる。それ以外は何もしない）。
    pub(crate) fn record_analytic_orbit(&self) {
        let requested = self.orbit_settings().is_some_and(|o| {
            o.source_kind() == OrbitSource::Elements
                && o.propagator == Some(PropagatorKind::Numerical)
        });
        if requested {
            self.record_propagation(PropagationReport::Analytic);
        }
    }
}
