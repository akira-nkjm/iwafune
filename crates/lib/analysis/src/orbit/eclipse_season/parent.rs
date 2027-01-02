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
    SHADOW_EDGE_TOL_S, ShadowIntervals, ShadowModel, WINDOW_SCAN_STEP_S, caster_position_m,
    extra_shadow_windows, shadow_intervals,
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
    /// 探した影を落とす天体（月の周回なら地球、地球の周回なら月。途中で回る天体が変われば、その順に並ぶ）
    pub bodies: Vec<CentralBody>,
    /// 候補を探した走査の刻み
    pub scan_step: Qty<Time>,
    /// 影が届きうる期間の数（前後を 1 周ずつ広げて重なるものはつないだ後）
    pub windows: usize,
    /// 親の天体の影を含む蝕（時刻の順）
    pub events: Vec<ParentEclipse>,
    /// `events` のうち最も長いもの（同じ長さは最初）
    pub longest: Option<ParentEclipse>,
}

/// 最初の軌道の元期から `span_s` 秒の間の、親の天体の影を含む蝕を探す。中心天体しか影を落とさない軌道（地球以外の惑星の周回）だけなら `None`。
/// 軌道は時刻ごとに推移 `history` から引く。中心天体が変わるときは、その前後で中心天体と影を落とす天体を引き直して別々に探す。
/// 影が届くかは、同じ天体を回る間の軌道のうち最も遠くまで届くもので調べる（軌道を上げたあとだけ届く影を落とさない）。
pub(super) fn search(
    history: &OrbitHistory,
    span_s: f64,
) -> Result<Option<ParentShadowSearch>, AnalysisError> {
    let mut bodies = Vec::new();
    let mut windows = 0;
    let mut events = Vec::new();
    let legs = legs(history, span_s);
    for stay in legs.chunk_by(|a, b| a.orbit.central == b.orbit.central) {
        let (Some(first), Some(last)) = (stay.first(), stay.last()) else {
            continue;
        };
        let central = first.orbit.central;
        let Some(body) = Trajectory::Elements(first.orbit.clone()).extra_shadow_caster() else {
            continue;
        };
        if !bodies.contains(&body) {
            bodies.push(body);
        }
        let (from, to) = (first.from, last.to);
        let (reach, period) = stay
            .iter()
            .fold((0.0_f64, 0.0_f64), |(reach, period), leg| {
                let e = &leg.orbit.elements;
                let apoapsis = e.semi_major_axis.value() * (1.0 + e.eccentricity);
                (reach.max(apoapsis), period.max(leg.orbit.period_s()))
            });
        let candidates: Vec<_> =
            extra_shadow_windows(central, body, first.epoch(from), to - from, reach)?
                .into_iter()
                .map(|(a, b)| (from + a, from + b))
                .collect();
        let widened = widen(&candidates, period + WINDOW_SCAN_STEP_S, from..to);
        windows += widened.len();
        for window in &widened {
            events.extend(window_events(stay, central, body, window)?);
        }
    }
    if bodies.is_empty() {
        return Ok(None);
    }
    let longest = events
        .iter()
        .fold(None::<&ParentEclipse>, |best, e| match best {
            Some(b) if b.duration.value() >= e.duration.value() => Some(b),
            _ => Some(e),
        });
    Ok(Some(ParentShadowSearch {
        bodies,
        scan_step: Qty::from_raw(WINDOW_SCAN_STEP_S),
        windows,
        longest: longest.cloned(),
        events,
    }))
}

/// 推移の 1 区間のうち、季節の中にある部分（`from`・`to` は季節の元期からの秒）。
struct Leg<'a> {
    orbit: &'a OrbitSpec,
    /// 軌道の元期（季節の元期からの秒）
    origin: f64,
    from: f64,
    to: f64,
}

impl Leg<'_> {
    /// 季節の元期から `t` 秒の時刻。
    fn epoch(&self, t: f64) -> Epoch {
        self.orbit.epoch.plus_seconds(t - self.origin)
    }
}

/// 季節 `[0, span_s]` を推移の区間で分けたもの（長さが 0 の区間は除く）。
fn legs(history: &OrbitHistory, span_s: f64) -> Vec<Leg<'_>> {
    let segments = &history.segments;
    segments
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let origin = s.start.value();
            let to = segments
                .get(i + 1)
                .map_or(span_s, |next| next.start.value().min(span_s));
            (to - origin > SHADOW_EDGE_TOL_S).then_some(Leg {
                orbit: &s.orbit,
                origin,
                from: origin,
                to,
            })
        })
        .collect()
}

/// 期間の前後を `pad` 広げて `within` に収め、重なるものをつなぐ。
fn widen(windows: &[(f64, f64)], pad: f64, within: Range<f64>) -> Vec<Range<f64>> {
    let wide: Vec<_> = windows
        .iter()
        .map(|&(a, b)| (a - pad).max(within.start)..(b + pad).min(within.end))
        .collect();
    union(wide.iter())
}

/// 1 つの期間 `window`（季節の元期からの秒）の蝕の連続した区間のうち、親の天体の影を含むもの。
/// 途中で軌道が変われば、区間ごとの軌道で影の境界を探してからつなぐ。
fn window_events(
    stay: &[Leg<'_>],
    central: CentralBody,
    body: CentralBody,
    window: &Range<f64>,
) -> Result<Vec<ParentEclipse>, AnalysisError> {
    let (mut local, mut parent) = (ShadowIntervals::default(), ShadowIntervals::default());
    for leg in stay {
        let (from, to) = (leg.from.max(window.start), leg.to.min(window.end));
        if to - from <= SHADOW_EDGE_TOL_S {
            continue;
        }
        let step = orbit_shadow_step_s(leg.orbit).min(WINDOW_SCAN_STEP_S);
        let times: Vec<_> = sample_times(to - from, step)?
            .into_iter()
            .map(|t| from + t)
            .collect();
        let track = leg
            .orbit
            .track_over(from - leg.origin..to - leg.origin, step)?;
        let positions = |t: f64| {
            let epoch = leg.epoch(t);
            (
                track.state_at(t - leg.origin).r_eci,
                central.relative_position_m(Body::Sun, epoch),
                epoch,
            )
        };
        let found = shadow_intervals(&times, central.radius_m(), ShadowModel::Conical, |t| {
            let (r, sun, _) = positions(t);
            (r, sun, Vec3::ZERO)
        });
        local.outer.extend(found.outer);
        local.umbra.extend(found.umbra);
        let found = shadow_intervals(&times, body.radius_m(), ShadowModel::Conical, |t| {
            let (r, sun, epoch) = positions(t);
            (r, sun, caster_position_m(central, body, epoch))
        });
        parent.outer.extend(found.outer);
        parent.umbra.extend(found.umbra);
    }
    let Some(first) = stay.first() else {
        return Ok(Vec::new());
    };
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
                start: first.epoch(event.start),
                end: first.epoch(event.end),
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

/// 重なるか隣り合う区間をつなぎ、始めの順に並べる。
fn union<'a>(ranges: impl Iterator<Item = &'a Range<f64>>) -> Vec<Range<f64>> {
    let mut sorted: Vec<_> = ranges.cloned().collect();
    sorted.sort_unstable_by(|a, b| a.start.total_cmp(&b.start));
    let mut out: Vec<Range<f64>> = Vec::new();
    for r in sorted {
        match out.last_mut() {
            Some(last) if last.end + SHADOW_EDGE_TOL_S >= r.start => last.end = last.end.max(r.end),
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
