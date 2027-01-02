//! 時系列に蝕の境界と積分用のサンプルを足す。

use super::{TimelineSpec, sample_times};
use crate::AstroError;
use crate::ephem::{Body, CentralBody};
use crate::math::{Vec3, bisect, golden_section_min};
use crate::orbit::{OrbitTrack, Trajectory};
use crate::shadow::{
    SHADOW_EDGE_TOL_S, ShadowIntervals, ShadowModel, WINDOW_SCAN_STEP_S, body_shadow_factor,
    caster_position_m, shadow_intervals,
};
use std::ops::Range;

/// 日照として数える日照率の下限。電力の負荷の切り替わりにも使う。
pub const SUNLIT_THRESHOLD: f64 = 0.5;
/// 日照率がこれ以下なら本影とみなす。本影の端では、日照率の計算の丸めが 10⁻⁶ 程度あり、0 との比較では内と外を分けられない
/// （この値を横切るのは、本影の端から数ミリ秒のところ）。
pub const UMBRA_LIMIT: f64 = 1e-5;

/// 負荷を切り替えるしきい値を、日照率と比べる値に直す。0 は本影の端、1 は半影の外側の端を表すが、どちらの端でも日照率は
/// 丸めの分だけ揺れるので、[`UMBRA_LIMIT`] だけ内側の値と比べる。
#[must_use]
pub fn load_switch_level(threshold: f64) -> f64 {
    threshold.clamp(UMBRA_LIMIT, 1.0 - UMBRA_LIMIT)
}

/// 設定された負荷のしきい値では、切り替わりからこの時間 \[s\] だけ離れた両側にサンプルを置く。影の端の近くでは日照率の変化が
/// 緩く（毎秒 0.005 ほど）、[`SHADOW_EDGE_TOL_S`] だけ離しても、丸めのために両側がしきい値の同じ側に入ることがある。
const LOAD_SWITCH_INSET_S: f64 = 1e-3;
/// 半影の積分用に、接触間の区間をこの数に分ける。
const PENUMBRA_SUBDIVISIONS: u32 = 8;

/// 走査の刻みの上限。離心軌道では近点速度に合わせ、一度きりの弧でも内側の軌道を使う。
/// `nominal` は通常の走査の刻み [s]。近点の角速度で 1 周する時間の 1/100 を上限とする。
pub fn shadow_scan_step_s(orbit: &Trajectory, nominal: f64) -> f64 {
    match orbit {
        Trajectory::Elements(o) => {
            let e = o.elements.eccentricity;
            let peri = o.period_s() * (1.0 - e).powf(1.5) / (1.0 + e).sqrt();
            nominal.min(peri / 100.0)
        }
        Trajectory::Spanned { orbit, .. } => shadow_scan_step_s(orbit, nominal),
        Trajectory::Arcs(chain) => chain.arcs().iter().fold(nominal, |step, arc| {
            step.min(shadow_scan_step_s(arc, nominal))
        }),
        _ => nominal.min(orbit.table_step_s()),
    }
}

/// 影を作る天体 1 つ分の探索の入力: 天体とその位置（時刻 [s] → 機体・太陽・遮蔽天体の中心天体からの位置）。
struct Caster<'a> {
    body: CentralBody,
    positions: Box<dyn Fn(f64) -> (Vec3, Vec3, Vec3) + 'a>,
}

/// 軌道の影を作る天体: 中心天体（太陽を回る軌道は除く）、あれば中心天体のほかに日陰を作る天体
/// （月の周回の地球、地球の周回の月、回転座標系の軌跡の主天体）。**影を作る天体の選び方と位置はここだけ**（時系列の蝕の境界と [`eclipse_intervals`] が使う）。
fn casters<'a>(orbit: &'a Trajectory, track: &'a OrbitTrack) -> Vec<Caster<'a>> {
    let central = orbit.central();
    let mut out = Vec::new();
    if central != CentralBody::Sun {
        out.push(Caster {
            body: central,
            positions: Box::new(move |t| {
                let epoch = orbit.epoch().plus_seconds(t);
                (
                    track.state_at(t).r_eci,
                    central.relative_position_m(Body::Sun, epoch),
                    Vec3::ZERO,
                )
            }),
        });
    }
    if let Some(caster) = orbit.extra_shadow_caster() {
        out.push(Caster {
            body: caster,
            positions: Box::new(move |t| {
                let epoch = orbit.epoch().plus_seconds(t);
                (
                    track.state_at(t).r_eci,
                    central.relative_position_m(Body::Sun, epoch),
                    caster_position_m(central, caster, epoch),
                )
            }),
        });
    }
    out
}

/// 天体 1 つが作る影の連続区間（時刻は軌道の元期からの秒）。
#[derive(Debug, Clone)]
pub struct CasterShadow {
    /// 影を作る天体
    pub caster: CentralBody,
    /// 半影と本影を含む区間
    pub outer: Vec<Range<f64>>,
    /// 本影だけの区間（円柱影では `outer` と同じ）
    pub umbra: Vec<Range<f64>>,
}

/// 軌道の元期から `span_s` 秒の間の影の区間を、影を作る天体ごとに求める（時系列の蝕の境界と同じ走査の刻み・同じ探索）。
/// `track` は `orbit.track(span_s, …)` の表。区間の端は時系列のサンプルに入る蝕の境界と同じ。
pub fn eclipse_intervals(
    orbit: &Trajectory,
    track: &OrbitTrack,
    span_s: f64,
    model: ShadowModel,
) -> Result<Vec<CasterShadow>, AstroError> {
    let step = shadow_scan_step_s(orbit, orbit.table_step_s().min(WINDOW_SCAN_STEP_S));
    let times = grid(orbit, span_s, step)?;
    Ok(casters(orbit, track)
        .into_iter()
        .map(|c| {
            let ShadowIntervals { outer, umbra } =
                shadow_intervals(&times, c.body.radius_m(), model, &c.positions);
            CasterShadow {
                caster: c.body,
                outer,
                umbra,
            }
        })
        .collect())
}

/// 蝕の接触と、日照率やそのしきい値を積分する時刻。
#[derive(Default)]
pub(super) struct EclipseTimes {
    pub edges: Vec<f64>,
    pub samples: Vec<f64>,
}

impl EclipseTimes {
    pub fn search(
        spec: &TimelineSpec,
        orbit: &Trajectory,
        track: &OrbitTrack,
        base: &[f64],
        load_threshold: Option<f64>,
    ) -> Result<Self, AstroError> {
        // しきい値ごとに切り替わりの両側へサンプルを置く（同じ値は 1 回だけ）
        let mut thresholds = vec![SUNLIT_THRESHOLD];
        thresholds.extend(
            load_threshold
                .map(load_switch_level)
                .filter(|t| *t != SUNLIT_THRESHOLD),
        );
        let span = spec.sampling.span.value();
        let step = shadow_scan_step_s(orbit, orbit.table_step_s().min(WINDOW_SCAN_STEP_S));
        let mut result = Self::default();
        for caster in casters(orbit, track) {
            let times = grid(orbit, span, step)?;
            result.add(
                spec.shadow,
                caster.body.radius_m(),
                &times,
                &caster.positions,
                base,
                &thresholds,
            );
        }
        sort_unique(&mut result.edges);
        sort_unique(&mut result.samples);
        Ok(result)
    }

    fn add(
        &mut self,
        model: ShadowModel,
        radius: f64,
        grid: &[f64],
        positions: impl Fn(f64) -> (Vec3, Vec3, Vec3),
        base: &[f64],
        thresholds: &[f64],
    ) {
        let ShadowIntervals { outer, umbra } = shadow_intervals(grid, radius, model, &positions);
        let light = |t| {
            let (sat, sun, caster) = positions(t);
            body_shadow_factor(sat, sun, caster, radius, model)
        };
        let span = grid[0]..grid[grid.len() - 1];
        for shadow in outer {
            let mut edges = vec![shadow.start, shadow.end];
            let from = umbra.partition_point(|u| u.end <= shadow.start);
            let to = umbra.partition_point(|u| u.start < shadow.end);
            let inner = &umbra[from..to];
            for u in inner {
                edges.extend([u.start, u.end]);
            }
            sort_unique(&mut edges);
            self.edges.extend(&edges);
            self.samples.extend(&edges);
            if model == ShadowModel::Cylindrical {
                self.bracket(shadow.start, &span, SHADOW_EDGE_TOL_S);
                self.bracket(shadow.end, &span, SHADOW_EDGE_TOL_S);
            }
            for w in edges.windows(2) {
                let (a, b) = (w[0], w[1]);
                let mid = a.midpoint(b);
                if model == ShadowModel::Conical && !inner.iter().any(|u| u.contains(&mid)) {
                    self.penumbra(a, b, light, &span, inner.is_empty(), thresholds);
                } else if base
                    .get(base.partition_point(|t| *t <= a))
                    .is_none_or(|t| *t >= b)
                {
                    self.samples.push(mid);
                }
            }
        }
    }

    fn penumbra(
        &mut self,
        a: f64,
        b: f64,
        light: impl Fn(f64) -> f64,
        span: &Range<f64>,
        grazing: bool,
        thresholds: &[f64],
    ) {
        for i in 1..PENUMBRA_SUBDIVISIONS {
            self.samples
                .push(a + (b - a) * f64::from(i) / f64::from(PENUMBRA_SUBDIVISIONS));
        }
        for &threshold in thresholds {
            self.crossings((a, b), &light, span, grazing, threshold);
        }
    }

    /// 半影の区間 `(a, b)` で日照率が `threshold` を横切る時刻の両側に、サンプルを置く。
    fn crossings(
        &mut self,
        (a, b): (f64, f64),
        light: &impl Fn(f64) -> f64,
        span: &Range<f64>,
        grazing: bool,
        threshold: f64,
    ) {
        let margin = |t| light(t) - threshold;
        // 区間の内側で日照率が閾値を越える・下回る向きに折り返す点（両端の符号が同じとき、その間にも切り替わりがある）
        let turn = if grazing {
            // 両端が日照（外側の接触に接する半影）: 日照率の極小で分ける
            let (t, _) = golden_section_min(light, a, b, SHADOW_EDGE_TOL_S, 100);
            Some(t)
        } else if margin(a) < 0.0 && margin(b) < 0.0 {
            // 両端が暗い（本影に挟まれた半影）: 日照率の極大が閾値を超えるなら、その点で分ける
            let (t, _) = golden_section_min(|t| -light(t), a, b, SHADOW_EDGE_TOL_S, 100);
            (margin(t) > 0.0).then_some(t)
        } else {
            None
        };
        if let Some(t) = turn {
            self.samples.push(t);
        }
        let inset = if threshold == SUNLIT_THRESHOLD {
            SHADOW_EDGE_TOL_S
        } else {
            LOAD_SWITCH_INSET_S
        };
        let split = turn.unwrap_or(a);
        for (lo, hi) in [(a, split), (split, b)] {
            if lo < hi
                && let Some(t) = bisect(margin, lo, hi, SHADOW_EDGE_TOL_S, 100)
            {
                self.bracket(t, span, inset);
            }
        }
    }

    fn bracket(&mut self, t: f64, span: &Range<f64>, inset: f64) {
        // 切り替わりの両側を置き、台形則で不連続を広い区間に引き延ばさない。
        let inset = inset.max(2.0 * t.abs() * f64::EPSILON);
        self.samples
            .extend([(t - inset).max(span.start), (t + inset).min(span.end)]);
    }
}

fn grid(orbit: &Trajectory, span: f64, step: f64) -> Result<Vec<f64>, AstroError> {
    let mut times = sample_times(span, step)?;
    times.extend(
        orbit
            .breakpoints_s()
            .into_iter()
            .filter(|t| *t > 0.0 && *t < span),
    );
    sort_unique(&mut times);
    Ok(times)
}

pub(super) fn sort_unique(times: &mut Vec<f64>) {
    times.sort_unstable_by(f64::total_cmp);
    times.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 両端が暗く（日照率 0）、内側で日照率が閾値 0.5 を越える山（本影に挟まれた半影）: 山の前後の閾値の切り替わりに標本を置く。
    /// 日照率 `0.9 sin²(π u)`（`u` は区間の割合）は、`sin²(π u) = 0.5/0.9` の 2 点で 0.5 を横切る。
    #[test]
    fn a_penumbra_between_two_umbras_is_split_at_the_light_maximum() {
        let (a, b) = (1000.0, 1200.0);
        let light = |t: f64| 0.9 * (core::f64::consts::PI * (t - a) / (b - a)).sin().powi(2);
        let mut times = EclipseTimes::default();
        times.penumbra(a, b, light, &(0.0..2000.0), false, &[SUNLIT_THRESHOLD]);
        // 閾値を横切る 2 点（手計算: u = asin(√(0.5/0.9)) / π と 1 − u）
        let u = (0.5_f64 / 0.9).sqrt().asin() / core::f64::consts::PI;
        for cross in [a + (b - a) * u, a + (b - a) * (1.0 - u)] {
            assert!(
                times.samples.iter().any(|t| (t - cross).abs() < 1.0),
                "no sample near the crossing {cross}: {:?}",
                times.samples
            );
        }
        // 山が閾値に届かない（最大 0.4）なら、切り替わりは無く、標本は等分の点だけ
        let low = |t: f64| 0.4 * (core::f64::consts::PI * (t - a) / (b - a)).sin().powi(2);
        let mut none = EclipseTimes::default();
        none.penumbra(a, b, low, &(0.0..2000.0), false, &[SUNLIT_THRESHOLD]);
        assert_eq!(none.samples.len(), (PENUMBRA_SUBDIVISIONS - 1) as usize);
    }
}
