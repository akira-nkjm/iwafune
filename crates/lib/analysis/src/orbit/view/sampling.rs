//! 軌道のどの時刻を描く点にするか（[`draw_points`]）と、期間の全体での値の範囲（[`extent`]）。
//! 描く点は形を見せるための間引きなので、値の範囲は描く点からではなく、細かく走査した列から求める。

use super::{BASE_INTERVALS, MANY_TURN_DEG, MANY_TURN_MAX_POINTS, MAX_POINTS, MAX_TURN_DEG};
use crate::spec::AnalysisError;
use sat_astro::math::{Vec3, golden_section_min};
use sat_astro::timeline::sample_times;
use std::f64::consts::{PI, TAU};

/// 表の行の間を分ける数。行の間は 3 次の補間なので、中心からの距離の 2 乗は 6 次式で、山と谷は合わせて 5 つまで。
const ROW_PARTS: usize = 8;

/// 値の範囲（最小と最大）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    pub min: f64,
    pub max: f64,
}

/// 軌道を細かい刻みでたどった列（弧の境と表の行を含む）。
pub(super) struct Scan {
    /// 元期からの秒（昇順。先頭は 0、末尾は期間の終わり）
    t_s: Vec<f64>,
    /// 始めからの、中心から見た位置の向きの変わりの積算 [rad]（何周しても折り返さない）
    turned: Vec<f64>,
}

impl Scan {
    /// 期間 `span_s` を刻み `step_s` でたどり、時刻 `stops_s`（弧の境と表の行）も通る。刻みは、1 刻みの向きの変わりが半周に届かない細かさにする（呼ぶ側）。
    pub fn new(
        span_s: f64,
        step_s: f64,
        stops_s: &[f64],
        at: impl Fn(f64) -> Vec3,
    ) -> Result<Self, AnalysisError> {
        let t_s = with_breakpoints(sample_times(span_s, step_s)?, stops_s, span_s);
        let mut turned = Vec::with_capacity(t_s.len());
        let (mut angle, mut before) = (0.0, at(0.0));
        for &t in &t_s {
            let r = at(t);
            angle += turn_rad(before, r);
            turned.push(angle);
            before = r;
        }
        Ok(Self { t_s, turned })
    }

    /// たどった時刻に `times_s` を足した列（昇順、重なりなし）。
    pub fn times_with(&self, times_s: &[f64], span_s: f64) -> Vec<f64> {
        with_breakpoints(self.t_s.clone(), times_s, span_s)
    }

    /// 時刻 `t` までの向きの変わりの積算 [rad]（刻みの間は線形補間）。
    fn turned_at(&self, t: f64) -> f64 {
        interpolate(&self.t_s, &self.turned, t)
    }

    /// 期間 `span_s` の中で中心のまわりを 1 周する時間の平均 [s]（1 周に満たなければ `None`）。
    pub fn revolution_s(&self, span_s: f64) -> Option<f64> {
        let total = self.turned.last().copied().unwrap_or(0.0);
        (total >= TAU).then_some(span_s * TAU / total)
    }

    /// 各周回の始めの時刻 [s]（始めの向きから、向きの変わりの積算が 1 周ぶん進むごと。先頭は 0）。
    pub fn revolution_starts_s(&self) -> Vec<f64> {
        let total = self.turned.last().copied().unwrap_or(0.0);
        (0..)
            .map(|k| f64::from(k) * TAU)
            .take_while(|a| *a == 0.0 || *a < total)
            .map(|a| if a == 0.0 { 0.0 } else { self.time_of(a) })
            .collect()
    }

    /// 向きの変わりの積算が `angle` になる時刻 [s]（刻みの間は線形補間）。
    fn time_of(&self, angle: f64) -> f64 {
        interpolate(&self.turned, &self.t_s, angle)
    }
}

/// 描く点。
pub(super) struct DrawPoints {
    pub points: Vec<(f64, Vec3)>,
    /// 上限 [`MANY_TURN_MAX_POINTS`] のために点の間の角を [`MANY_TURN_DEG`] より広げたときの、その角 [rad]
    pub coarse_turn_rad: Option<f64>,
}

/// 描く点を選ぶ。期間の等分と弧の境に、向きの変わりが大きい所の点を足す（規則は [`super`] の説明）。
pub(super) fn draw_points(
    scan: &Scan,
    span_s: f64,
    breakpoints_s: &[f64],
    at: impl Fn(f64) -> Vec3,
) -> Result<DrawPoints, AnalysisError> {
    let base = with_breakpoints(
        sample_times(span_s, span_s / BASE_INTERVALS as f64)?,
        breakpoints_s,
        span_s,
    );
    let limit = MAX_TURN_DEG.to_radians();
    let turned: Vec<f64> = base.iter().map(|&t| scan.turned_at(t)).collect();
    let turns = || turned.windows(2).map(|w| w[1] - w[0]);
    let needed: f64 = 1.0 + turns().map(|a| (a / limit).ceil().max(1.0)).sum::<f64>();
    // 半周を超える区間は、両端の向きの角から回った角を読めない
    if needed <= MAX_POINTS as f64 && turns().all(|a| a < PI) {
        let mut points: Vec<(f64, Vec3)> = base.iter().map(|&t| (t, at(t))).collect();
        refine(&mut points, limit, at);
        return Ok(DrawPoints {
            points,
            coarse_turn_rad: None,
        });
    }
    let total = scan.turned.last().copied().unwrap_or(0.0);
    let room = MANY_TURN_MAX_POINTS.saturating_sub(base.len()).max(1);
    let finest = MANY_TURN_DEG.to_radians();
    let turn = finest.max(total / room as f64);
    let mut times = base;
    times.extend(
        (1..=room)
            .map(|k| k as f64 * turn)
            .take_while(|a| *a < total)
            .map(|a| scan.time_of(a)),
    );
    times.sort_unstable_by(f64::total_cmp);
    times.dedup();
    Ok(DrawPoints {
        points: times.into_iter().map(|t| (t, at(t))).collect(),
        coarse_turn_rad: (turn > finest).then_some(turn),
    })
}

/// 中心から見た向きの変わりが `limit` [rad] を超える区間に、等分の時刻の点を足す。
fn refine(points: &mut Vec<(f64, Vec3)>, limit: f64, at: impl Fn(f64) -> Vec3) {
    let mut added = Vec::new();
    for w in points.windows(2) {
        let n = ((turn_rad(w[0].1, w[1].1) / limit).ceil() as usize).saturating_sub(1);
        for k in 1..=n {
            let t = w[0].0 + (w[1].0 - w[0].0) * k as f64 / (n + 1) as f64;
            added.push((t, at(t)));
        }
    }
    points.extend(added);
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
}

/// 時刻の列に、期間の内側の弧の境を足す（昇順、重なりなし）。
fn with_breakpoints(mut t_s: Vec<f64>, breakpoints_s: &[f64], span_s: f64) -> Vec<f64> {
    t_s.extend(breakpoints_s.iter().filter(|t| **t > 0.0 && **t < span_s));
    t_s.sort_unstable_by(f64::total_cmp);
    t_s.dedup();
    t_s
}

/// 表の行の間を [`ROW_PARTS`] 等分する時刻。行の間隔が走査の刻みより細かいと、行の間の山と谷が走査に現れない。
pub(super) fn between_rows(rows_s: &[f64]) -> Vec<f64> {
    rows_s
        .windows(2)
        .flat_map(|w| {
            (1..ROW_PARTS).map(move |k| w[0] + (w[1] - w[0]) * k as f64 / ROW_PARTS as f64)
        })
        .collect()
}

/// 昇順の `x` と、同じ添字の `y` を線形補間して `at` の値を引く（範囲の外は端の値）。
fn interpolate(x: &[f64], y: &[f64], at: f64) -> f64 {
    let i = x.partition_point(|v| *v < at);
    if i == 0 {
        return y[0];
    }
    if i == x.len() {
        return y[i - 1];
    }
    y[i - 1] + (y[i] - y[i - 1]) * (at - x[i - 1]) / (x[i] - x[i - 1])
}

/// 中心から見た 2 つの位置の向きの角 [rad]。
fn turn_rad(a: Vec3, b: Vec3) -> f64 {
    let (na, nb) = (a.norm(), b.norm());
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    (a.dot(b) / (na * nb)).clamp(-1.0, 1.0).acos()
}

/// 昇順の時刻 `t_s` で取った滑らかな値 `f` の、期間の全体での範囲。列の最小・最大を、前後の時刻の間で詰める。
pub(super) fn extent(t_s: &[f64], f: impl Fn(f64) -> f64) -> Extent {
    let values: Vec<f64> = t_s.iter().map(|&t| f(t)).collect();
    let flipped: Vec<f64> = values.iter().map(|v| -v).collect();
    Extent {
        min: minimum(t_s, &values, &f),
        max: -minimum(t_s, &flipped, |t| -f(t)),
    }
}

/// 滑らかな `f` の最小の値。何周もする軌道では似た谷が周回の数だけあるので、谷ごとの底を前後の 3 点の放物線で見積もり、
/// いちばん低い谷を黄金分割で詰める。始めと終わりの刻みは 3 点で谷を見分けられないので、いつも詰める。
fn minimum(t: &[f64], v: &[f64], f: impl Fn(f64) -> f64) -> f64 {
    let sampled = v.iter().copied().fold(f64::INFINITY, f64::min);
    let deepest = (1..v.len().saturating_sub(1))
        .filter(|&i| v[i] <= v[i - 1] && v[i] <= v[i + 1])
        .map(|i| (i, valley_floor(&t[i - 1..=i + 1], &v[i - 1..=i + 1])))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let last = t.len().saturating_sub(1);
    let ends = [(0, 1.min(last)), (last.saturating_sub(1), last)];
    deepest
        .map(|(i, _)| (i - 1, i + 1))
        .into_iter()
        .chain(ends)
        .map(|(lo, hi)| (t[lo], t[hi]))
        .filter(|(lo, hi)| lo < hi)
        .map(|(lo, hi)| golden_section_min(&f, lo, hi, (hi - lo) * 1e-6, 60).1)
        .fold(sampled, f64::min)
}

/// 真ん中がいちばん低い 3 点を通る放物線の底の値。
fn valley_floor(t: &[f64], v: &[f64]) -> f64 {
    let (h0, h1) = (t[1] - t[0], t[2] - t[1]);
    let (d0, d1) = ((v[1] - v[0]) / h0, (v[2] - v[1]) / h1);
    let curvature = (d1 - d0) / (h0 + h1);
    if curvature <= 0.0 {
        return v[1];
    }
    let slope = (d0 * h1 + d1 * h0) / (h0 + h1);
    v[1] - slope * slope / (4.0 * curvature)
}
