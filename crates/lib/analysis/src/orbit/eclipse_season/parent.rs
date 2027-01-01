//! 中心天体のほかに影を落とす天体（月の周回なら地球、地球の周回なら月。下の「親の天体」はこの天体で、名前は月の周回から）の
//! 影による蝕の探索。軌道 1 周ずつ飛び飛びの季節の走査では年に数回の蝕を見落とすので、幾何から候補の期間を絞り（`sat_astro::shadow::extra_shadow_windows`）、
//! その期間だけ軌道を細かく伝播して蝕の連続した区間を数える。影の合成は時系列と同じ `sat_astro::shadow::shadow_factors`。

use super::orbit_shadow_step_s;
use crate::propulsion::OrbitHistory;
use crate::spec::AnalysisError;
use sat_astro::ephem::{Body, CentralBody};
use sat_astro::math::Vec3;
use sat_astro::orbit::{OrbitSpec, Trajectory};
use sat_astro::shadow::{
    ShadowModel, WINDOW_SCAN_STEP_S, caster_position_m, extra_shadow_windows, shadow_intervals,
};
use sat_astro::time::Epoch;
use sat_astro::timeline::sample_times;
use sat_units::typed::{Qty, Time};
use serde::{Deserialize, Serialize};
use std::ops::Range;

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
    /// 影を落とす天体（月の周回なら地球、地球の周回なら月）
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

/// `orbit` の元期から `span_s` 秒の間の、親の天体の影を含む蝕を探す。中心天体しか影を落とさない軌道（地球以外の惑星の周回）は `None`。
/// マヌーバで軌道が変わる場合、各期間は期間の始めの軌道で伝播する（期間の中で変わる軌道は追わない）。
/// 影が届くかは、季節の間にいる軌道のうち最も遠くまで届くもので調べる（軌道を上げたあとだけ届く影を落とさない）。
pub(super) fn search(
    history: &OrbitHistory,
    orbit: &OrbitSpec,
    span_s: f64,
) -> Result<Option<ParentShadowSearch>, AnalysisError> {
    let Some(body) = Trajectory::Elements(orbit.clone()).extra_shadow_caster() else {
        return Ok(None);
    };
    let central = orbit.central;
    let (reach, period) = history
        .segments
        .iter()
        .filter(|s| s.start.value() <= span_s && s.orbit.central == central)
        .map(|s| &s.orbit)
        .chain([orbit])
        .map(|o| {
            let e = &o.elements;
            let apoapsis = e.semi_major_axis.value() * (1.0 + e.eccentricity);
            (apoapsis, o.period_s())
        })
        .fold((0.0, 0.0), |(r, p): (f64, f64), (ri, pi)| {
            (r.max(ri), p.max(pi))
        });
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
    let step = orbit_shadow_step_s(&seg.orbit).min(WINDOW_SCAN_STEP_S);
    let span = dt0..dt0 + (to - from);
    let times: Vec<_> = sample_times(to - from, step)?
        .into_iter()
        .map(|t| dt0 + t)
        .collect();
    let track = seg.orbit.track_over(span, step)?;
    let positions = |t| {
        let epoch = seg.orbit.epoch.plus_seconds(t);
        (
            track.state_at(t).r_eci,
            central.relative_position_m(Body::Sun, epoch),
            epoch,
        )
    };
    let local = shadow_intervals(&times, central.radius_m(), ShadowModel::Conical, |t| {
        let (r, sun, _) = positions(t);
        (r, sun, Vec3::ZERO)
    });
    let parent = shadow_intervals(&times, body.radius_m(), ShadowModel::Conical, |t| {
        let (r, sun, epoch) = positions(t);
        (r, sun, caster_position_m(central, body, epoch))
    });
    let events = union(local.outer.iter().chain(&parent.outer))
        .into_iter()
        .filter_map(|event| {
            let parent_shadow = overlap(&parent.outer, &event);
            if parent_shadow <= 0.0 {
                return None;
            }
            let umbra = overlap(&union(local.umbra.iter().chain(&parent.umbra)), &event);
            let duration = event.end - event.start;
            let mut shadowed_by = Vec::new();
            if overlap(&local.outer, &event) > 0.0 {
                shadowed_by.push(central);
            }
            shadowed_by.push(body);
            Some(ParentEclipse {
                start: seg.orbit.epoch.plus_seconds(event.start),
                end: seg.orbit.epoch.plus_seconds(event.end),
                duration: Qty::from_raw(duration),
                umbra: Qty::from_raw(umbra),
                penumbra: Qty::from_raw(duration - umbra),
                parent_shadow: Qty::from_raw(parent_shadow),
                parent_umbra: Qty::from_raw(overlap(&parent.umbra, &event)),
                shadowed_by,
            })
        })
        .collect();
    Ok(events)
}

/// 両天体の影を合わせ、連続する区間にする。
fn union<'a>(ranges: impl Iterator<Item = &'a Range<f64>>) -> Vec<Range<f64>> {
    let mut sorted: Vec<_> = ranges.cloned().collect();
    sorted.sort_unstable_by(|a, b| a.start.total_cmp(&b.start));
    let mut out: Vec<Range<f64>> = Vec::new();
    for r in sorted {
        match out.last_mut() {
            Some(last) if last.end >= r.start => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// 連続した蝕の中の、指定された影の区間の長さ。
fn overlap(ranges: &[Range<f64>], event: &Range<f64>) -> f64 {
    ranges
        .iter()
        .map(|r| (r.end.min(event.end) - r.start.max(event.start)).max(0.0))
        // 空の `sum()` は -0.0 なので、0 から足す
        .fold(0.0, |total, part| total + part)
}
