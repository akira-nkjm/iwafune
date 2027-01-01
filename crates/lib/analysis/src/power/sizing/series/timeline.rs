//! 候補日ごとの時系列と、時系列の逆算に渡す電力収支の入力。

use super::SeriesBasis;
use crate::orbit::{EclipseSeasonPoint, SeasonCandidate};
use crate::power::energy_balance::{
    EnergyBalanceCase, EnergyBalanceInput, EnergyBalanceLoad, LoadGrowth,
};
use crate::power::sizing::SizingInput;
use crate::power::solar::SolarLife;
use crate::spec::AnalysisError;
use sat_astro::time::Epoch;
use sat_astro::timeline::TimelineSpec;
use sat_units::typed::{Angle, Qty};

/// 時系列の逆算に渡す電力収支の入力。電池は満充電から始め、空にならない大きさにする
/// （容量は増分から閉じた形で求め、最長継続時間の最悪の開始は満充電からの下がり幅で選ぶため）。
pub(super) fn balance_input(
    input: &SizingInput,
    basis: &SeriesBasis,
    candidate: &SeasonCandidate,
) -> Result<EnergyBalanceInput, AnalysisError> {
    let timeline = candidate_timeline(input, candidate)?;
    let peak_load = basis
        .mode_loads
        .modes
        .iter()
        .map(|m| {
            m.total_with_growth
                .value()
                .abs()
                .max(m.total_eclipse_with_growth.value().abs())
        })
        .fold(0.0, f64::max);
    let span = timeline.sampling.span.value();
    let mut probe = basis.battery.clone();
    probe.capacity = Qty::from_raw(2.0 * peak_load * span / probe.discharge_eff() + 1.0);
    probe.initial_soc = Some(1.0);
    let cases = basis
        .loads
        .iter()
        .map(|l| EnergyBalanceCase {
            id: l.id.clone(),
            label: String::new(),
            load: EnergyBalanceLoad::Mode { mode: l.id.clone() },
            attitude: input.mode_laws.get(&l.id).cloned(),
            max_duration: input.max_durations.get(&l.id).copied(),
            timing: input.mode_timings.get(&l.id).copied().unwrap_or_default(),
        })
        .collect();
    Ok(EnergyBalanceInput {
        timeline,
        array: input.array.clone(),
        life: Some(SolarLife::Eol),
        batteries: vec![probe],
        loads: input.loads.clone(),
        load_growth: Some(LoadGrowth::Included),
        eclipse_load_threshold: input.eclipse_load_threshold,
        cases,
        sequence: if input.mode.is_none() {
            input.sequence.clone()
        } else {
            Vec::new()
        },
        sequence_timing: input.sequence_timing.clone(),
        // 並びを使わないときも、基本のモードは電力収支と同じ（設定、無ければ並びの最初）
        base_mode: input
            .base_mode
            .clone()
            .or_else(|| input.sequence.first().map(|s| s.mode.clone())),
        mode_attitudes: input.mode_laws.clone(),
        mode_joint_laws: input.mode_joint_laws.clone(),
    })
}

/// 時系列の日付と β を最長蝕のサンプルに替える（姿勢則・期間・刻みはそのまま）。
pub fn worst_season(timeline: &TimelineSpec, longest: &EclipseSeasonPoint) -> TimelineSpec {
    season_timeline(timeline, longest.epoch, longest.beta)
}

/// 時系列の日付と β を `epoch` と `beta` に替える（姿勢則・期間・刻みはそのまま）。
fn season_timeline(timeline: &TimelineSpec, epoch: Epoch, beta: Qty<Angle>) -> TimelineSpec {
    let mut t = timeline.clone();
    // 季節変化（β と日付）は要素で書かれた軌道だけの機能（`power.sizing` の入力は `OrbitSpec` から作る）。
    if let Some(orbit) = t.sampling.orbit.elements_mut() {
        orbit.epoch = epoch;
    }
    t.sampling.beta = Some(beta);
    t
}

/// 候補日の時系列。サンプル日の候補は日付と β を替えるだけ（期間は入力のまま）。
/// 中心天体のほかの天体の影を含む蝕の候補は、蝕の 1 周前から始め、蝕の長さと蝕のあとの 1 周を含む整数周回の期間にする
/// （入力の期間のほうが長ければそちら）。季節の元期より前には始めない（季節の軌道は元期からしか決まらず、数値伝播は前へ戻れない）。始めの 1 周で電池が満充電から始まり、蝕のあとの 1 周で蝕の終わりが
/// 時系列に収まる（蝕の中の最深の放電は、満充電からの下がり幅で決まる）。軌道は季節の軌道をその時刻まで進めたもの
/// （β を当てると軌道の上の位置が変わり、地球の近くで幅が数千 km しかない月の影には入らなくなるため）。
fn candidate_timeline(
    input: &SizingInput,
    candidate: &SeasonCandidate,
) -> Result<TimelineSpec, AnalysisError> {
    let timeline = &input.timeline;
    let Some(event) = &candidate.parent else {
        return Ok(season_timeline(timeline, candidate.epoch, candidate.beta));
    };
    let period = input.season.orbit_at(event.start)?.period_s();
    // 蝕の始めまでの時間。季節の元期で切る
    let lead = event
        .start
        .seconds_since(input.season.orbit.epoch)
        .clamp(0.0, period);
    let orbit = input.season.orbit_at(event.start.plus_seconds(-lead))?;
    let mut t = timeline.clone();
    t.sampling.orbit = orbit.into();
    t.sampling.beta = None;
    let orbits = ((lead + event.duration.value() + period) / period).ceil();
    t.sampling.span = Qty::from_raw(t.sampling.span.value().max(orbits * period));
    Ok(t)
}
