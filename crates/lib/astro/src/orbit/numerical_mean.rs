//! 要素を J2 の平均要素として読む数値伝播（[`Propagator::NumericalMean`]）。要素の軌道を力モデルで積分する軌道にする判断と、
//! 元期の状態の作り方。平均 → 接触の換算と表の積分は [`StateSpec::from_mean_elements`]（`state_spec`）に任せ、ここで二重に持たない。

use super::{OrbitSpec, OrbitState, Propagator, StateSpec};
use crate::AstroError;
use crate::force::ForceConfig;

impl OrbitSpec {
    /// 要素を J2 の平均要素として読み、力モデル `forces` を数値伝播する軌道にした同じ軌道（[`Propagator::NumericalMean`]）。
    /// 力の組は呼ぶ側が [`ForceConfig::element_orbit_with_craft`]（機体の値があれば抗力・太陽輻射圧つき）で作って渡す。
    /// 平均 → 接触の換算（[`StateSpec::from_mean_elements`]）が受けない軌道（赤道面に近い・臨界傾斜角・離心率 0.5 以上など）と、
    /// 力の設定が中心天体で使えないときは、理由を `Err` で返す（呼ぶ側が J2 に戻す）。**数値伝播にするかどうかの判定はここだけ。**
    /// 元期を変えたときの平均要素の持ち越し（`Trajectory::starting_at`）は J2 の永年項だけで、抗力による高度の低下は持ち越さない。
    pub fn with_numerical_mean(&self, forces: ForceConfig) -> Result<Self, AstroError> {
        // 換算できるかを、期間 1 s の状態ベクトルの軌道を作って確かめる（積分はしない）
        StateSpec::from_mean_elements(self, Some(forces.clone()), 1.0)?;
        let mut spec = self.clone();
        spec.propagator = Propagator::NumericalMean {
            forces: Box::new(forces),
        };
        Ok(spec)
    }

    /// [`Propagator::NumericalMean`] の時刻列 `times_s`（昇順・非負）での状態。元期の接触の状態は
    /// [`StateSpec::from_mean_elements`] が作り、積分は 1 回（密出力）。
    pub(super) fn mean_numerical_states_at(
        &self,
        forces: &ForceConfig,
        times_s: &[f64],
    ) -> Result<Vec<OrbitState>, AstroError> {
        let span_s = times_s.last().copied().filter(|t| *t > 0.0).unwrap_or(1.0);
        StateSpec::from_mean_elements(self, Some(forces.clone()), span_s)?.states_at(times_s)
    }
}

#[cfg(test)]
mod tests;
