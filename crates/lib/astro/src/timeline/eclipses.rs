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
/// （月の周回の地球、回転座標系の軌跡の主天体）。**影を作る天体の選び方と位置はここだけ**（時系列の蝕の境界と [`eclipse_intervals`] が使う）。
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
    ) -> Result<Self, AstroError> {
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
                self.bracket(shadow.start, &span);
                self.bracket(shadow.end, &span);
            }
            for w in edges.windows(2) {
                let (a, b) = (w[0], w[1]);
                let mid = a.midpoint(b);
                if model == ShadowModel::Conical && !inner.iter().any(|u| u.contains(&mid)) {
                    self.penumbra(a, b, light, &span, inner.is_empty());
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
    ) {
        for i in 1..PENUMBRA_SUBDIVISIONS {
            self.samples
                .push(a + (b - a) * f64::from(i) / f64::from(PENUMBRA_SUBDIVISIONS));
        }
        let margin = |t| light(t) - SUNLIT_THRESHOLD;
        let min = if grazing {
            let (t, _) = golden_section_min(&light, a, b, SHADOW_EDGE_TOL_S, 100);
            self.samples.push(t);
            t
        } else {
            a
        };
        for (lo, hi) in [(a, min), (min, b)] {
            if lo < hi
                && let Some(t) = bisect(margin, lo, hi, SHADOW_EDGE_TOL_S, 100)
            {
                self.bracket(t, span);
            }
        }
    }

    fn bracket(&mut self, t: f64, span: &Range<f64>) {
        // 切り替わりの両側を置き、台形則で不連続を広い区間に引き延ばさない。
        let inset = SHADOW_EDGE_TOL_S.max(2.0 * t.abs() * f64::EPSILON);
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
