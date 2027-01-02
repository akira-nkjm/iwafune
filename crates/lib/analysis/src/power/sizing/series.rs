//! 時系列の逆算: 電力収支（`power.energy_balance`）と同じ運用で、1 周の収支 ≥ 0 になる最小の面積を二分法で求め、
//! その面積での最深の放電から最小の容量を閉じた形で求める。
//!
//! - 時系列は季節の候補日（[`crate::orbit::EclipseSeasonOutput::candidates`]: 最長蝕・β の両端・|β| 最小・ほかの天体の影の蝕）ごとに
//!   日付と β を替えて回す。面積は候補日と運用のうち最大、容量は決めた面積で候補日と運用のうち最大。
//!   ほかの天体（月周回の地球、地球周回の月）の影の蝕は、複数周にわたるか年に数回しかなく、毎周くり返す収支にならないので、
//!   面積は決めず電池だけを決める。
//! - 姿勢則ごとの発電は [`ScaledBalance`] で 1 回だけ作り、面積の比（× 経年・固有の劣化）を倍率にかける。
//! - 運用はモードごとのケース（最長継続時間があれば基本のモードの上で 1 回）と、全モードを逆算するときはモードの並び。
//! - 容量は全体の必要面積（運用のうち最大）で、[`battery::required_capacity`] から求める。

use super::calculate::ModeLoads;
use super::{SizingInput, SizingMode, SizingUsed};
use crate::orbit::{SeasonCandidate, SeasonCandidateKind};
use crate::power::battery::EnergyBalanceBattery;
use crate::power::energy_balance::{
    EnergyBalanceEvaluation, EnergyBalanceInput, ScaledBalance, ScaledJudgement,
};
use crate::power::mode_load::ModeLoadOutput;
use crate::spec::AnalysisError;
use sat_astro::time::Epoch;
use sat_units::typed::{Angle, Area, Energy, Fraction, Qty, Time};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

/// 二分法を止める面積の相対誤差（区間の幅 / 上端）。
pub const AREA_TOLERANCE: f64 = 1e-4;
/// モードの並びの運用の ID（`power.energy_balance` の並びの結果と同じ）。
pub const SEQUENCE_TARGET: &str = "sequence";

/// 時系列の逆算の 1 つの運用（モードか、モードの並び）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SizingSeriesTarget {
    /// モードの ID（モードの並びは `sequence`）
    pub id: String,
    /// 電力収支の判定と同じ運用（最長継続時間で評価したか・並びか）
    pub evaluation: EnergyBalanceEvaluation,
    /// 1 周の収支 ≥ 0 になる最小の面積
    pub required_area: Qty<Area>,
    /// `required_area` での 1 周あたりのエネルギー余裕（電池の効率込み）
    pub energy_margin_per_orbit: Qty<Energy>,
    /// 全体の必要面積（[`SizingTimeSeries::required_area`]）で DoD が上限に収まる最小の容量
    pub required_capacity: Qty<Energy>,
    /// 二分法で収支を評価した回数（上端を探す分を含む。面積を決めた候補日の分）
    pub evaluations: u32,
}

/// 時系列の逆算の結果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SizingTimeSeries {
    /// 時系列を回した日付（最長蝕のサンプル）
    pub epoch: Epoch,
    /// 時系列を回した β（最長蝕のサンプル）
    pub beta: Qty<Angle>,
    /// 発電にかけた劣化（`used.life_factor × used.inherent_degradation`）
    pub degradation: Fraction,
    /// 二分法を止めた面積の相対誤差
    pub area_tolerance: Fraction,
    /// 必要面積（運用のうち最大）
    pub required_area: Qty<Area>,
    /// 必要面積を決めた運用
    pub area_target: String,
    /// 必要容量（運用のうち最大）
    pub required_capacity: Qty<Energy>,
    /// 必要容量を決めた運用
    pub capacity_target: String,
    /// 運用ごとの値（モードの順、並びがあれば最後）。面積と容量は候補日のうち最大
    pub targets: Vec<SizingSeriesTarget>,
    /// 評価した季節の候補日（先頭は最長蝕の日）と、面積・容量を決めた候補日の印
    pub candidates: Vec<SizingCandidate>,
}

/// 逆算で評価した季節の候補日 1 つ（[`crate::orbit::SeasonCandidate`]）と、その日の必要量。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SizingCandidate {
    /// この日が当たった種類
    pub kinds: Vec<SeasonCandidateKind>,
    pub epoch: Epoch,
    pub beta: Qty<Angle>,
    /// その日の蝕の長さ（ほかの天体の影の日は連続した蝕の長さ）
    pub eclipse_length: Qty<Time>,
    /// 時系列に使った期間（ほかの天体の影の日は蝕の前後を含む）
    pub span: Qty<Time>,
    /// その日に 1 周の収支 ≥ 0 になる最小の面積（運用のうち最大。面積を決めない候補日は None）
    pub required_area: Option<Qty<Area>>,
    /// `required_area` を決めた運用
    pub area_target: Option<String>,
    /// 全体の必要面積でその日に DoD が上限に収まる最小の容量（運用のうち最大）
    pub required_capacity: Qty<Energy>,
    /// `required_capacity` を決めた運用
    pub capacity_target: String,
    /// 全体の必要面積を決めた候補日
    pub governs_area: bool,
    /// 全体の必要容量を決めた候補日
    pub governs_capacity: bool,
}

/// 時系列の逆算に要る、入力の外の値。
pub(super) struct SeriesBasis<'a> {
    pub battery: &'a EnergyBalanceBattery,
    pub used: &'a SizingUsed,
    pub design_area: f64,
    /// 季節の候補日（[`crate::orbit::EclipseSeasonOutput::candidates`]。先頭は最長蝕の日）
    pub candidates: &'a [SeasonCandidate],
    pub loads: &'a [ModeLoads],
    /// 全モードの負荷の内訳（`power.mode_load` の出力）
    pub mode_loads: &'a ModeLoadOutput,
    /// SMAD の逆算（面積の初めの見積もりに使う）
    pub smad: &'a [SizingMode],
}

/// 時系列の逆算。判定できない（回り切った周回が無いなど）ときは理由を `Err` で返す（解析は SMAD で判定する）。
///
/// 候補日ごとに時系列を回す。面積は候補日と運用のうち最大（ほかの天体の影の候補日は、毎周くり返す 1 周の収支が
/// 成り立たないので面積を決めず、電池だけを決める）。容量は決めた面積で候補日と運用のうち最大。
pub(super) fn evaluate(
    input: &SizingInput,
    basis: &SeriesBasis,
) -> Result<Result<SizingTimeSeries, String>, AnalysisError> {
    let (inputs, searches): (Vec<_>, Vec<_>) = basis
        .candidates
        .iter()
        .map(|c| balance_input(input, basis, c))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .unzip();
    let shading = input.array.shading().map(Rc::new);
    let scaled = inputs
        .iter()
        .zip(searches)
        .map(|(i, search)| Ok(ScaledBalance::with_shading(i, shading.clone())?.searching(search)))
        .collect::<Result<Vec<_>, AnalysisError>>()?;
    let degradation = basis.used.life_factor.value() * basis.used.inherent_degradation;
    let per_area = degradation / basis.design_area;
    let mut found = Vec::with_capacity(scaled.len());
    for (i, (candidate, s)) in basis.candidates.iter().zip(&scaled).enumerate() {
        if candidate.parent.is_some() {
            found.push(Vec::new());
            continue;
        }
        let ops = Operations::new(basis, &inputs[i]);
        match areas(s, &ops, per_area)? {
            Ok(f) => found.push(f),
            Err(reason) if i == 0 => return Ok(Err(reason)),
            Err(reason) => return Ok(Err(format!("{reason} (candidate {})", i + 1))),
        }
    }
    capacities(&scaled, &inputs, basis, found, per_area, degradation)
}

/// 面積の初めの見積もり（SMAD の面積のうち最大）。
fn guess(basis: &SeriesBasis) -> f64 {
    basis
        .smad
        .iter()
        .map(|m| m.required_area.value())
        .fold(0.0, f64::max)
}

/// 運用（モードごとのケース、あればモードの並び）の ID の並び。
struct Operations<'a> {
    ids: Vec<&'a str>,
    start: Vec<f64>,
}

impl<'a> Operations<'a> {
    fn new(basis: &SeriesBasis<'a>, eb: &EnergyBalanceInput) -> Self {
        let mut ids: Vec<&str> = basis.loads.iter().map(|l| l.id.as_str()).collect();
        let guess = guess(basis);
        let mut start: Vec<f64> = (0..ids.len())
            .map(|i| basis.smad.get(i).map_or(guess, |m| m.required_area.value()))
            .collect();
        if !eb.sequence.is_empty() {
            ids.push(SEQUENCE_TARGET);
            start.push(guess);
        }
        Self { ids, start }
    }
}

/// 1 つの候補日の、運用ごとの 1 周の収支 ≥ 0 になる最小の面積。
fn areas(
    scaled: &ScaledBalance,
    ops: &Operations,
    per_area: f64,
) -> Result<Result<Vec<(String, Found)>, String>, AnalysisError> {
    let mut found = Vec::with_capacity(ops.ids.len());
    for (i, id) in ops.ids.iter().enumerate() {
        let min = if i < scaled.case_count() {
            minimum_area(|a| scaled.case(i, a * per_area, None), ops.start[i])?
        } else {
            minimum_area(|a| sequence(scaled, a * per_area, None), ops.start[i])?
        };
        match min {
            Ok(f) => found.push(((*id).to_owned(), f)),
            Err(reason) if i < scaled.case_count() => {
                return Ok(Err(format!("Mode {id}: {reason}")));
            }
            Err(reason) => return Ok(Err(format!("Mode sequence: {reason}"))),
        }
    }
    Ok(Ok(found))
}

/// 全体の必要面積で各候補日・各運用の容量を求め、結果をまとめる。
fn capacities(
    scaled: &[ScaledBalance],
    inputs: &[EnergyBalanceInput],
    basis: &SeriesBasis,
    found: Vec<Vec<(String, Found)>>,
    per_area: f64,
    degradation: f64,
) -> Result<Result<SizingTimeSeries, String>, AnalysisError> {
    // 面積を決める候補日・運用（値が最大。同じ値なら先のもの）
    let mut governing_area: Option<(usize, usize, f64)> = None;
    for (c, list) in found.iter().enumerate() {
        for (o, (_, f)) in list.iter().enumerate() {
            if governing_area.is_none_or(|(_, _, best)| f.area > best) {
                governing_area = Some((c, o, f.area));
            }
        }
    }
    let Some((area_candidate, area_op, area)) = governing_area else {
        return Ok(Err("No operation to size against".into()));
    };
    let area_target = found[area_candidate][area_op].0.clone();
    let grid = match capacity_grid(scaled, inputs, basis, area * per_area)? {
        Ok(grid) => grid,
        Err(reason) => return Ok(Err(reason)),
    };
    let targets = targets(basis, &inputs[0], &found, &grid);
    let capacity = governing(
        targets
            .iter()
            .map(|t| (t.id.as_str(), t.required_capacity.value())),
    );
    let (capacity_target, capacity) = capacity.unwrap_or((area_target.clone(), 0.0));
    let candidates = candidates(basis, inputs, &found, &grid, (area_candidate, capacity));
    let governing_candidate = &candidates[area_candidate];
    Ok(Ok(SizingTimeSeries {
        epoch: governing_candidate.epoch,
        beta: governing_candidate.beta,
        degradation: Fraction::new(degradation),
        area_tolerance: Fraction::new(AREA_TOLERANCE),
        required_area: Qty::from_raw(area),
        area_target,
        required_capacity: Qty::from_raw(capacity),
        capacity_target,
        targets,
        candidates,
    }))
}

/// 候補日ごと・運用ごとの必要容量（発電の倍率 `scale` = 決めた面積の分）。
fn capacity_grid(
    scaled: &[ScaledBalance],
    inputs: &[EnergyBalanceInput],
    basis: &SeriesBasis,
    scale: f64,
) -> Result<Result<Vec<Vec<Capacity>>, String>, AnalysisError> {
    let limits = Some((basis.battery.start_soc(), basis.used.dod_max.value()));
    let mut grid: Vec<Vec<Capacity>> = Vec::with_capacity(scaled.len());
    for (c, s) in scaled.iter().enumerate() {
        let ops = Operations::new(basis, &inputs[c]);
        let mut row = Vec::with_capacity(ops.ids.len());
        for (o, id) in ops.ids.iter().enumerate() {
            let judged = if o >= s.case_count() {
                sequence(s, scale, limits)?
            } else {
                s.case(o, scale, limits)?
            };
            let Some(capacity) = judged.required_capacity else {
                let reason = judged
                    .duration_unavailable
                    .as_deref()
                    .unwrap_or("The initial SOC leaves insufficient room within the DoD limit");
                return Ok(Err(format!("{id}: {reason}")));
            };
            row.push(Capacity {
                capacity,
                evaluation: judged.evaluation,
            });
        }
        grid.push(row);
    }
    Ok(Ok(grid))
}

/// 決めた面積での、ある候補日・運用の必要容量。
struct Capacity {
    capacity: f64,
    evaluation: EnergyBalanceEvaluation,
}

/// 運用ごとの値（候補日のうち最大）。運用の順は先頭の候補日（最長蝕の日）と同じ。
fn targets(
    basis: &SeriesBasis,
    first: &EnergyBalanceInput,
    found: &[Vec<(String, Found)>],
    grid: &[Vec<Capacity>],
) -> Vec<SizingSeriesTarget> {
    let ops = Operations::new(basis, first);
    ops.ids
        .iter()
        .enumerate()
        .map(|(o, id)| {
            // 面積: 運用を持つ候補日のうち最大
            let area = found
                .iter()
                .filter_map(|list| list.get(o).map(|(_, f)| f))
                .fold(None::<&Found>, |best, f| match best {
                    Some(b) if f.area <= b.area => best,
                    _ => Some(f),
                });
            let cap =
                grid.iter()
                    .filter_map(|row| row.get(o))
                    .fold(None::<&Capacity>, |best, c| match best {
                        Some(b) if c.capacity <= b.capacity => best,
                        _ => Some(c),
                    });
            SizingSeriesTarget {
                id: (*id).to_owned(),
                evaluation: area
                    .map(|f| f.evaluation)
                    .or(cap.map(|c| c.evaluation))
                    .unwrap_or(EnergyBalanceEvaluation::Continuous),
                required_area: Qty::from_raw(area.map_or(0.0, |f| f.area)),
                energy_margin_per_orbit: Qty::from_raw(area.map_or(0.0, |f| f.margin)),
                required_capacity: Qty::from_raw(cap.map_or(0.0, |c| c.capacity)),
                evaluations: area.map_or(0, |f| f.evaluations),
            }
        })
        .collect()
}

/// 候補日ごとの結果。`(面積を決めた候補日の番号, 全体の必要容量)` で、決めた候補日に印を付ける。
fn candidates(
    basis: &SeriesBasis,
    inputs: &[EnergyBalanceInput],
    found: &[Vec<(String, Found)>],
    grid: &[Vec<Capacity>],
    (area_candidate, capacity): (usize, f64),
) -> Vec<SizingCandidate> {
    let by_capacity = grid
        .iter()
        .map(|row| row.iter().map(|c| c.capacity).fold(0.0, f64::max))
        .collect::<Vec<_>>();
    // 容量を決める候補日（同じ値なら先のもの）
    let capacity_candidate = by_capacity
        .iter()
        .position(|c| (*c - capacity).abs() <= f64::EPSILON * capacity.abs())
        .unwrap_or(0);
    basis
        .candidates
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let ops = Operations::new(basis, &inputs[i]);
            let area = governing(found[i].iter().map(|(id, f)| (id.as_str(), f.area)));
            let cap = governing(
                ops.ids
                    .iter()
                    .copied()
                    .zip(grid[i].iter().map(|g| g.capacity)),
            );
            SizingCandidate {
                kinds: c.kinds.clone(),
                epoch: c.epoch,
                beta: c.beta,
                eclipse_length: c.eclipse,
                span: inputs[i].timeline.sampling.span,
                required_area: area.as_ref().map(|(_, a)| Qty::from_raw(*a)),
                area_target: area.map(|(id, _)| id),
                required_capacity: Qty::from_raw(by_capacity[i]),
                capacity_target: cap.map(|(id, _)| id).unwrap_or_default(),
                governs_area: i == area_candidate,
                governs_capacity: i == capacity_candidate,
            }
        })
        .collect()
}

/// 値が最大の運用（同じ値なら先のもの）。空なら None。
fn governing<'a>(values: impl Iterator<Item = (&'a str, f64)>) -> Option<(String, f64)> {
    values
        .fold(None, |best: Option<(&str, f64)>, (id, v)| match best {
            Some((_, b)) if v <= b => best,
            _ => Some((id, v)),
        })
        .map(|(id, v)| (id.to_owned(), v))
}

fn sequence(
    scaled: &ScaledBalance,
    scale: f64,
    capacity_limits: Option<(f64, f64)>,
) -> Result<ScaledJudgement, AnalysisError> {
    scaled
        .sequence(scale, capacity_limits)?
        .ok_or_else(|| AnalysisError::InvalidInput("No mode sequence".into()))
}

mod search;
mod timeline;
use search::{Found, minimum_area};
use timeline::balance_input;
pub use timeline::worst_season;
