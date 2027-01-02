//! 中心天体のほかに影を落とす天体（月の周回なら地球、地球の周回なら月）の影。**中心天体のほかに影を落とす天体の影の合成と、その影が届きうる期間の探索はここだけ。**
//!
//! - [`shadow_factors`] は、中心天体の影と、もう 1 つの天体（[`crate::orbit::Trajectory::extra_shadow_caster`]）の影を別々に返す
//!   （時系列の日照率は小さい方、季節解析はどちらの影かを知る）。
//! - [`extra_shadow_windows`] は、長い期間のなかで、その天体の影が中心天体の近くに届きうる期間を幾何だけで探す
//!   （月食も日食も年に数回で、1 周ずつ飛び飛びに見る解析は見落とすため）。

use super::{ShadowModel, body_shadow_factor, central_shadow_factor};
use crate::AstroError;
use crate::constants::R_SUN;
use crate::ephem::{Body, CentralBody};
use crate::math::Vec3;
use crate::time::Epoch;

/// 影の探索の走査の刻み [s]。月が地球の影を横切る速さ（約 1 km/s）で約 300 km。半影の幅（約 1 万 km）より十分に細かい。
pub const WINDOW_SCAN_STEP_S: f64 = 300.0;

/// 中心天体の影と、もう 1 つの天体の影（1 = 全日照、0 = 本影。もう 1 つの天体が無ければ 1）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowFactors {
    /// 中心天体による日照率
    pub central: f64,
    /// 中心天体以外の天体による日照率
    pub caster: f64,
}

impl ShadowFactors {
    /// 中心天体の影だけがあるとき（ほかの天体は影を落とさない）。
    pub fn central_only(central: f64) -> Self {
        Self {
            central,
            caster: 1.0,
        }
    }

    /// 合成した日照率（いちばん暗い方）。
    pub fn sunlit(self) -> f64 {
        self.central.min(self.caster)
    }
}

/// 中心天体 `central` から見た `caster` の位置 [m]（向きは ECI）。
pub fn caster_position_m(central: CentralBody, caster: CentralBody, epoch: Epoch) -> Vec3 {
    caster.position_eci_m(epoch) - central.position_eci_m(epoch)
}

/// 時刻 `epoch`、中心天体からの相対位置 `r_sat_m`・太陽 `r_sun_m` での、中心天体と `caster` の影。
pub fn shadow_factors(
    central: CentralBody,
    caster: Option<CentralBody>,
    epoch: Epoch,
    r_sat_m: Vec3,
    r_sun_m: Vec3,
    model: ShadowModel,
) -> ShadowFactors {
    let caster = caster.map_or(1.0, |c| {
        body_shadow_factor(
            r_sat_m,
            r_sun_m,
            caster_position_m(central, c, epoch),
            c.radius_m(),
            model,
        )
    });
    ShadowFactors {
        central: central_shadow_factor(central, r_sat_m, r_sun_m, model),
        caster,
    }
}

/// 太陽円盤と `caster` の円盤の、中心天体の中心から見た見かけの余裕 `g` [rad]
/// （`g` ≤ 0 で円盤が重なる = 影が中心天体の中心に届く）。`reach_m` は中心天体の中心から衛星までの最大距離で、
/// その分の視差（中心から見た向きとの差は最大 `asin(reach / d)`）と、近づいたときの円盤の広がりを引く。
/// 衛星が `caster` に届きうる距離なら、向きが決まらないので -∞（いつでも候補）。
fn gap_rad(central: CentralBody, caster: CentralBody, epoch: Epoch, reach_m: f64) -> f64 {
    let sun = central.relative_position_m(Body::Sun, epoch);
    let occ = caster_position_m(central, caster, epoch);
    let (d_sun, d_occ) = (sun.norm(), occ.norm());
    if d_occ - reach_m <= caster.radius_m() || d_sun - reach_m <= R_SUN {
        return f64::NEG_INFINITY;
    }
    let a = (R_SUN / (d_sun - reach_m)).asin();
    let b = (caster.radius_m() / (d_occ - reach_m)).asin();
    let c = (sun.dot(occ) / (d_sun * d_occ)).clamp(-1.0, 1.0).acos();
    c - (a + b) - (reach_m / d_occ).asin() - (reach_m / d_sun).asin()
}

/// 元期 `epoch` から `span_s` 秒のうち、`caster` の影（半影を含む）が、中心天体の中心から `reach_m` 以内の点に
/// 届きうる期間 `(開始, 終了)` [s]（昇順。隣り合う期間はつなぐ）。幾何だけで探し、軌道は伝播しない。
///
/// 刻み [`WINDOW_SCAN_STEP_S`] で中心天体の中心から見た余裕 `g` を調べ、隣り合う 2 点の
/// 小さい方が `|Δg|` 以下の区間を候補にする（走査の間で `g` が端点の最小より下がる量は、なめらかな `g` なら `|Δg|` より小さい）。
/// 影が届かない（`caster` が円盤で太陽に重ならない）期間は返さないので、**返されなかった期間は全日照が保証される**
/// （`g` がなめらかなかぎり）。費用は走査の点数（`span_s / 300` 回の暦の評価）。
pub fn extra_shadow_windows(
    central: CentralBody,
    caster: CentralBody,
    epoch: Epoch,
    span_s: f64,
    reach_m: f64,
) -> Result<Vec<(f64, f64)>, AstroError> {
    if !(span_s >= 0.0 && span_s.is_finite()) {
        return Err(AstroError::InvalidInput(format!(
            "Span must be a finite value of 0 or more ({span_s} s)"
        )));
    }
    let times = crate::ode::step_offsets(span_s, WINDOW_SCAN_STEP_S);
    let g: Vec<f64> = times
        .iter()
        .map(|&t| gap_rad(central, caster, epoch.plus_seconds(t), reach_m))
        .collect();
    let mut out: Vec<(f64, f64)> = Vec::new();
    for i in 0..times.len().saturating_sub(1) {
        let slack = (g[i + 1] - g[i]).abs();
        // 端点が -∞ のときは `slack` が無限大か NaN になり、どちらも候補に残る
        if g[i].min(g[i + 1]) > slack {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.1 >= times[i] => last.1 = times[i + 1],
            _ => out.push((times[i], times[i + 1])),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
