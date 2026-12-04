//! 軌道上の発電の、アルベド（中心天体が反射した太陽光。[`crate::power::solar::albedo`] の規則）による発電の内訳。
//! アルベドがオフのときは出さない（結果の欄ごと省く）。

use super::OrbitGenerationInput;
use crate::power::solar::SolarProfile;
use crate::spec::orbit_mean;
use sat_units::typed::{Energy, Power, Qty, Time};
use serde::{Deserialize, Serialize};

/// アルベドによる発電（`life` の時点。`orbit_average` などの合計に**含まれる**ぶん）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OrbitGenerationAlbedo {
    /// 軌道平均の発電のうち、アルベドのぶん
    pub orbit_average: Qty<Power>,
    /// 軌道平均の発電のうち、直達のぶん（`orbit_average` の合計 − アルベドのぶん）
    pub direct_orbit_average: Qty<Power>,
    /// 1 周あたりの発電量のうち、アルベドのぶん（アルベドの軌道平均 × 周期）
    pub energy_per_orbit: Qty<Energy>,
    /// アルベドのぶんの最大（合計の最大と同じ時刻とは限らない）
    pub peak: Qty<Power>,
    /// パネル別の、軌道平均の発電のうちアルベドのぶん（入力のパネルの順）。
    /// パネルの行（`panels[]`）の欄にしないのは、アルベドを足さない設計の表の欄を変えないため
    pub panels: Vec<OrbitGenerationAlbedoPanel>,
}

/// 1 パネルの、軌道平均の発電のうちアルベドのぶん。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OrbitGenerationAlbedoPanel {
    pub id: String,
    pub orbit_average: Qty<Power>,
}

/// アルベドの内訳。オフなら `None`。`orbit_average` は合計の軌道平均（`life`）。
pub(super) fn report(
    input: &OrbitGenerationInput,
    profile: &SolarProfile,
    ranges: &[std::ops::Range<usize>],
    orbit_average: f64,
    period_s: f64,
) -> Option<OrbitGenerationAlbedo> {
    let series = profile.total_albedo(input.life())?;
    let average = orbit_mean(&profile.t, &series, ranges);
    Some(OrbitGenerationAlbedo {
        orbit_average: Qty::from_raw(average),
        direct_orbit_average: Qty::from_raw(orbit_average - average),
        energy_per_orbit: Qty::<Power>::from_raw(average) * Qty::<Time>::from_raw(period_s),
        peak: Qty::from_raw(series.iter().fold(0.0, |a: f64, &p| a.max(p))),
        panels: input
            .array
            .panels
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let series = profile.panel_albedo(i, input.life())?;
                Some(OrbitGenerationAlbedoPanel {
                    id: p.id.clone(),
                    orbit_average: Qty::from_raw(orbit_mean(&profile.t, &series, ranges)),
                })
            })
            .collect::<Option<Vec<_>>>()?,
    })
}
