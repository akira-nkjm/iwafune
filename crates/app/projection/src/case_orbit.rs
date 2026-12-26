//! 時系列の解析がサンプルを取る軌道（[`Context::case_trajectory`]）と、要素の軌道の `propagator = "numerical"` の適用（[`Context::numerical_if_requested`]）。
//! 数値伝播の判断・換算は sat-astro（`OrbitSpec::with_numerical_mean`）、力の組は sat-astro（`ForceConfig::element_orbit_with_craft`）が持ち、
//! ここは設計の機体の値（`craft_forces`）を渡して結果を記録し、軌道を返すだけ。
//! `context` の外に置くのは、機体の値を読む（質量・面積）射影の部分が `context` を使うため（`context` から呼ぶと循環する）。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::propagation::PropagationReport;
use fune_model::design::{OrbitSource, PropagatorKind};
use sat_astro::orbit::{Propagator, Trajectory};

impl Context<'_> {
    /// 解析ケースの時刻から始まる軌道。**時系列の解析がサンプルを取る軌道は、これだけ**（`timeline.rs`）。
    /// 要素の軌道が `propagator = "numerical"` なら、ここで数値伝播の軌道にする（[`Context::numerical_if_requested`]。解析の実行ごとに 1 回）。ケースに `epoch` があれば、
    /// [`Context::trajectory`] の軌道をその時刻から始まる同じ軌道にし（`Trajectory::starting_at`）、無ければ [`Context::trajectory`] そのもの。
    /// ケースの `beta`・`sun_distance` は軌道の要素に当てる指定なので、`epoch` より先に効く（β は始めの時刻での値を指す）。
    /// 1 回限りの期間を持つ軌道では、`epoch` が期間の外（または終わり）なら不足入力としてケースの `epoch` を指す。
    /// 距離の最悪値を取る解析（回線の距離）は期間全体を見るので、これを使わず [`Context::trajectory`] を使う。
    pub fn case_trajectory(&self, m: &mut MissingInputs) -> Option<Trajectory> {
        let orbit = self.start_at_case_epoch(m)?;
        Some(self.numerical_if_requested(orbit))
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
        if !requested || self.is_inputs_only() {
            return orbit;
        }
        let built = crate::craft_forces::element_orbit_forces(self, spec.central).and_then(|f| {
            spec.with_numerical_mean(f.forces)
                .map(|numerical| (numerical, f.left_out))
        });
        match built {
            Ok((numerical, left_out)) => {
                if let Propagator::NumericalMean { forces } = &numerical.propagator {
                    self.record_propagation(PropagationReport::Numerical {
                        central: numerical.central,
                        forces: (**forces).clone(),
                        left_out,
                        fell_back: Vec::new(),
                    });
                }
                Trajectory::Elements(numerical)
            }
            Err(e) => {
                self.record_propagation(PropagationReport::FellBack {
                    reasons: vec![e.to_string()],
                });
                orbit
            }
        }
    }
}
