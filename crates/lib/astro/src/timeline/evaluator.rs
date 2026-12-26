//! 時系列のサンプルの間の任意の時刻で、時系列の 1 点（位置・太陽方向・日照・姿勢）を求める。
//! サンプルの時刻では [`build`](super::build) の点と同じ値になる。熱の積分のように、サンプルの間で入熱を連続に評価する解析が使う。

use super::eclipses::{EclipseTimes, shadow_scan_step_s, sort_unique};
use super::{MAX_SAMPLES, OrbitPoint, TimelineSample, TimelineSpec, sample};
use crate::AstroError;
use crate::orbit::{Cycle, OrbitTrack, Trajectory};

/// 任意の時刻の時系列の点を求める道具（軌道の伝播の表を 1 回だけ作る）。
pub struct TimelineEvaluator<'a> {
    spec: &'a TimelineSpec,
    orbit: Trajectory,
    track: OrbitTrack,
    times: Vec<f64>,
    edges: Vec<f64>,
}

impl<'a> TimelineEvaluator<'a> {
    /// `spec` の期間（元期から `sampling.span` まで）で使う道具を作る。β の当て込みと軌道の検査は [`build`](super::build) と同じ。
    pub fn new(spec: &'a TimelineSpec) -> Result<Self, AstroError> {
        Self::with_load_threshold(spec, None)
    }

    /// 負荷を切り替える日照率 `load_threshold` の前後にもサンプルを置く（切り替わりを台形則で引き延ばさない）。
    /// `None` か [`SUNLIT_THRESHOLD`](super::SUNLIT_THRESHOLD) なら [`TimelineEvaluator::new`] と同じ。
    pub(super) fn with_load_threshold(
        spec: &'a TimelineSpec,
        load_threshold: Option<f64>,
    ) -> Result<Self, AstroError> {
        let mut times = spec.sampling.times()?;
        let orbit = spec.resolved_orbit()?;
        let step = spec.sampling.step.value();
        let split = (step / shadow_scan_step_s(&orbit, orbit.table_step_s()))
            .ceil()
            .max(1.0);
        let track = orbit.track(spec.sampling.span.value(), step / split)?;
        let EclipseTimes { edges, samples } =
            EclipseTimes::search(spec, &orbit, &track, &times, load_threshold)?;
        times.extend(samples);
        sort_unique(&mut times);
        if times.len() > MAX_SAMPLES {
            return Err(AstroError::InvalidInput(
                "Too many samples after adding eclipse contacts".into(),
            ));
        }
        Ok(Self {
            spec,
            orbit,
            track,
            times,
            edges,
        })
    }

    /// 期間内の周回境界を共通のサンプル時刻列に足す。
    pub(super) fn with_orbit_boundaries(mut self) -> Result<Self, AstroError> {
        let Cycle::Periodic { period_s } = self.orbit.cycle() else {
            return Ok(self);
        };
        let span = self.spec.sampling.span.value();
        let count = (span / period_s).floor();
        if count > MAX_SAMPLES as f64 {
            return Err(AstroError::InvalidInput(
                "Too many orbit boundaries to sample".into(),
            ));
        }
        self.times.extend(
            (1..=count as usize)
                .map(|k| k as f64 * period_s)
                .take_while(|&t| t <= span),
        );
        sort_unique(&mut self.times);
        if self.times.len() > MAX_SAMPLES {
            return Err(AstroError::InvalidInput(
                "Too many samples after adding orbit boundaries".into(),
            ));
        }
        Ok(self)
    }

    /// 元期から `t_s` 秒後の時系列の点。
    pub fn at(&self, t_s: f64) -> TimelineSample {
        sample(
            self.spec,
            &OrbitPoint {
                t_s,
                epoch: self.orbit.epoch().plus_seconds(t_s),
                state: self.track.state_at(t_s),
            },
        )
    }

    /// 基本格子と蝕の境界付近のサンプル。構築済みの表から求める（基本格子の点は表の格子の点に重なるので、
    /// 軌道を伝播し直した状態と同じ。接触を足さないときに、もう一度積分しない）。
    pub fn samples(&self) -> Result<Vec<TimelineSample>, AstroError> {
        Ok(self.times.iter().map(|&t| self.at(t)).collect())
    }

    /// 区間 `[t0, t1]` にある各天体の影の接触時刻（昇順）。
    pub fn shadow_edges(&self, t0: f64, t1: f64) -> Vec<f64> {
        let a = self.edges.partition_point(|t| *t < t0);
        let b = self.edges.partition_point(|t| *t <= t1);
        self.edges[a..b.max(a)].to_vec()
    }
}
