//! 要素の軌道の `propagator = "numerical"` を時系列の軌道に当てる（[`Context::numerical_if_requested`]）。
//! 数値伝播の判断・換算・力の組は sat-astro（`OrbitSpec::with_numerical_mean`）が持ち、ここは結果を記録して軌道を返すだけ。

use super::Context;
use crate::propagation::PropagationReport;
use fune_model::design::{OrbitSource, PropagatorKind};
use sat_astro::orbit::{Propagator, Trajectory};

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

    /// 効いている軌道が要素で書かれ `propagator = "numerical"` なら、その軌道（ケースの `epoch` から始めたもの）を平均要素から数値伝播する軌道にする。
    /// 軌道の積分は軌道を使う側が 1 回の表（`Trajectory::track`・`states_at`）で行うので、ここでは積分しない。
    /// 換算できない軌道（赤道面に近い・臨界傾斜角・離心率 0.5 以上）は軌道を変えず（J2 のまま）、理由を記録する。
    /// ほかの出どころ・指定のない軌道・要素以外の軌道はそのまま返し、何も記録しない。
    pub(super) fn numerical_if_requested(&self, orbit: Trajectory) -> Trajectory {
        let requested = self.orbit_settings().is_some_and(|o| {
            o.source_kind() == OrbitSource::Elements
                && o.propagator == Some(PropagatorKind::Numerical)
        });
        let Trajectory::Elements(spec) = &orbit else {
            return orbit;
        };
        if !requested {
            return orbit;
        }
        match spec.with_numerical_mean() {
            Ok(numerical) => {
                if let Propagator::NumericalMean { forces } = &numerical.propagator {
                    self.record_propagation(PropagationReport::Numerical {
                        forces: (**forces).clone(),
                    });
                }
                Trajectory::Elements(numerical)
            }
            Err(e) => {
                self.record_propagation(PropagationReport::FellBack {
                    reason: e.to_string(),
                });
                orbit
            }
        }
    }
}
