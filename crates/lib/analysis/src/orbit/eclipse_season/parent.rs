//! 中心天体の親の天体（月の周回なら地球）の影による蝕（月食）の探索。軌道 1 周ずつ飛び飛びの季節の走査では
//! 年に数回の月食を見落とすので、幾何から候補の期間を絞り（`sat_astro::shadow::extra_shadow_windows`）、
//! その期間だけ軌道を細かく伝播して蝕の連続した区間を数える。影の合成は時系列と同じ `sat_astro::shadow::shadow_factors`。

use super::shadow_step_s;
use crate::propulsion::OrbitHistory;
use crate::spec::AnalysisError;
use sat_astro::ephem::{Body, CentralBody};
use sat_astro::orbit::{OrbitSpec, Trajectory};
use sat_astro::shadow::{
    ShadowFactors, ShadowModel, WINDOW_SCAN_STEP_S, extra_shadow_windows, shadow_factors,
};
use sat_astro::time::Epoch;
use sat_astro::timeline::sample_times;
use sat_units::typed::{Qty, Time};
use serde::{Deserialize, Serialize};

/// 親の天体の影を含む蝕の連続した 1 区間（日照率が 1 を下回り続けた間。中心天体の影の蝕が前後でつながれば含む。
/// 1 周より長くなりうる）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ParentEclipse {
    pub start: Epoch,
    pub end: Epoch,
    /// 区間の長さ（本影 + 半影）
    pub duration: Qty<Time>,
    /// 区間のうち日照率が 0 の時間
    pub umbra: Qty<Time>,
    /// 区間のうち 0 を超えて 1 未満の時間
    pub penumbra: Qty<Time>,
    /// 区間のうち、親の天体の影（半影を含む）の中にいた時間
    pub parent_shadow: Qty<Time>,
    /// 区間のうち、親の天体の本影の中にいた時間
    pub parent_umbra: Qty<Time>,
    /// 影を落とした天体（中心天体、親の天体の順。区間のどこかで影を落としたもの）
    pub shadowed_by: Vec<CentralBody>,
}

/// 親の天体の影の探索の結果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ParentShadowSearch {
    /// 影を落とす親の天体
    pub body: CentralBody,
    /// 候補を探した走査の刻み
    pub scan_step: Qty<Time>,
    /// 影が届きうる期間の数（前後を 1 周ずつ広げて重なるものはつないだ後）
    pub windows: usize,
    /// 親の天体の影を含む蝕（時刻の順）
    pub events: Vec<ParentEclipse>,
    /// `events` のうち最も長いもの（同じ長さは最初）
    pub longest: Option<ParentEclipse>,
}

/// `orbit` の元期から `span_s` 秒の間の、親の天体の影を含む蝕を探す。親の天体が影を落とさない軌道（地球・惑星の周回）は `None`。
/// マヌーバで軌道が変わる場合、各期間は期間の始めの軌道で伝播する（期間の中で変わる軌道は追わない）。
pub(super) fn search(
    history: &OrbitHistory,
    orbit: &OrbitSpec,
    span_s: f64,
) -> Result<Option<ParentShadowSearch>, AnalysisError> {
    let Some(body) = Trajectory::Elements(orbit.clone()).extra_shadow_caster() else {
        return Ok(None);
    };
    let central = orbit.central;
    let e = &orbit.elements;
    let reach = e.semi_major_axis.value() * (1.0 + e.eccentricity);
    let period = orbit.period_s();
    let pad = period + WINDOW_SCAN_STEP_S;
    let candidates = extra_shadow_windows(central, body, orbit.epoch, span_s, reach)?;
    let windows = widen(&candidates, pad, span_s);
    let mut events = Vec::new();
    for &(from, to) in &windows {
        events.extend(window_events(history, central, body, from, to)?);
    }
    let longest = events
        .iter()
        .fold(None::<&ParentEclipse>, |best, e| match best {
            Some(b) if b.duration.value() >= e.duration.value() => Some(b),
            _ => Some(e),
        });
    Ok(Some(ParentShadowSearch {
        body,
        scan_step: Qty::from_raw(WINDOW_SCAN_STEP_S),
        windows: windows.len(),
        longest: longest.cloned(),
        events,
    }))
}

/// 期間の前後を `pad` 広げて `[0, span]` に収め、重なるものをつなぐ。
fn widen(windows: &[(f64, f64)], pad: f64, span_s: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for &(a, b) in windows {
        let (a, b) = ((a - pad).max(0.0), (b + pad).min(span_s));
        match out.last_mut() {
            Some(last) if last.1 >= a => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// 1 つの期間 `[from, to]`（季節の元期からの秒）の蝕の連続した区間のうち、親の天体の影を含むもの。
fn window_events(
    history: &OrbitHistory,
    central: CentralBody,
    body: CentralBody,
    from: f64,
    to: f64,
) -> Result<Vec<ParentEclipse>, AnalysisError> {
    let (seg, dt0) = history.locate(from)?;
    let step = shadow_step_s(seg.orbit.period_s());
    let times = sample_times(to - from, step)?;
    let offsets: Vec<f64> = times.iter().map(|t| dt0 + t).collect();
    let states = seg.orbit.states_at(&offsets)?;
    let factors: Vec<(Epoch, ShadowFactors)> = states
        .iter()
        .zip(&offsets)
        .map(|(s, &o)| {
            let epoch = seg.orbit.epoch.plus_seconds(o);
            let sun = central.relative_position_m(Body::Sun, epoch);
            (
                epoch,
                shadow_factors(
                    central,
                    Some(body),
                    epoch,
                    s.r_eci,
                    sun,
                    ShadowModel::Conical,
                ),
            )
        })
        .collect();
    let mut events = Vec::new();
    let mut i = 0;
    while i < factors.len() {
        if factors[i].1.sunlit() >= 1.0 {
            i += 1;
            continue;
        }
        let j = (i..factors.len())
            .find(|&k| factors[k].1.sunlit() >= 1.0)
            .unwrap_or(factors.len());
        if factors[i..j].iter().any(|(_, f)| f.caster < 1.0) {
            events.push(event(&factors[i..j], &times[i..j], step, body, central));
        }
        i = j;
    }
    Ok(events)
}

/// サンプルの連続した列（各サンプルは `step` の長さを代表する）から蝕の区間を作る。
fn event(
    run: &[(Epoch, ShadowFactors)],
    times: &[f64],
    step: f64,
    body: CentralBody,
    central: CentralBody,
) -> ParentEclipse {
    let time_of = |pred: &dyn Fn(&ShadowFactors) -> bool| {
        Qty::from_raw(step * run.iter().filter(|(_, f)| pred(f)).count() as f64)
    };
    let mut shadowed_by = Vec::new();
    if run.iter().any(|(_, f)| f.central < 1.0) {
        shadowed_by.push(central);
    }
    shadowed_by.push(body);
    let (start, end) = (run[0].0, run[run.len() - 1].0.plus_seconds(step));
    let duration = times[times.len() - 1] - times[0] + step;
    ParentEclipse {
        start,
        end,
        duration: Qty::from_raw(duration),
        umbra: time_of(&|f| f.sunlit() <= 0.0),
        penumbra: time_of(&|f| f.sunlit() > 0.0 && f.sunlit() < 1.0),
        parent_shadow: time_of(&|f| f.caster < 1.0),
        parent_umbra: time_of(&|f| f.caster <= 0.0),
        shadowed_by,
    }
}
