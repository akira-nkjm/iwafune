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
        let central = orbit.central();
        let span = spec.sampling.span.value();
        let step = shadow_scan_step_s(orbit, orbit.table_step_s().min(WINDOW_SCAN_STEP_S));
        let mut result = Self::default();
        if central != CentralBody::Sun {
            let positions = |t| {
                let epoch = orbit.epoch().plus_seconds(t);
                (
                    track.state_at(t).r_eci,
                    central.relative_position_m(Body::Sun, epoch),
                    Vec3::ZERO,
                )
            };
            result.add(
                spec.shadow,
                central.radius_m(),
                &grid(orbit, span, step)?,
                positions,
                base,
            );
        }
        if let Some(caster) = orbit.extra_shadow_caster() {
            let positions = |t| {
                let epoch = orbit.epoch().plus_seconds(t);
                (
                    track.state_at(t).r_eci,
                    central.relative_position_m(Body::Sun, epoch),
                    caster_position_m(central, caster, epoch),
                )
            };
            let times = grid(orbit, span, step)?;
            result.add(spec.shadow, caster.radius_m(), &times, positions, base);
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
