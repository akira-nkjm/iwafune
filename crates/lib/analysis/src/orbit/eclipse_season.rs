//! β と蝕の季節変動。各サンプル日の1周では太陽位置を固定し、中心天体（地球・月・惑星。半径は `CentralBody::radius_m`）の
//! 円錐影を集計する（その表の蝕は中心天体の影だけ）。もう 1 つの天体（月周回なら地球、地球周回なら月）の影による蝕は、
//! 幾何で候補の期間を絞って別に探し、`parent_shadow` に連続した区間で出す。
//! 数値伝播のマヌーバがあれば、サンプル日の軌道はマヌーバの順の軌道の推移（`propulsion::orbit_history`）から引く。

mod candidates;
mod parent;

pub use candidates::{SeasonCandidate, SeasonCandidateKind};
pub use parent::{ParentEclipse, ParentShadowSearch};

use crate::propulsion::{OrbitHistory, PropulsionInput, orbit_history};
use crate::spec::{
    Analysis, AnalysisArea, AnalysisError, AnalysisKind, Channel, ChannelKind, ConditionTopic,
    Series, ensure_positive, time_fraction,
};
use sat_astro::ephem::{Body, CentralBody};
use sat_astro::math::Vec3;
use sat_astro::orbit::{OrbitSpec, Trajectory, beta_angle_rad};
pub use sat_astro::shadow::{MAX_SHADOW_STEPS_PER_ORBIT, SHADOW_STEP_S, shadow_step_s};
use sat_astro::shadow::{ShadowModel, shadow_intervals};
use sat_astro::time::Epoch;
use sat_astro::timeline::{sample_times, shadow_scan_step_s};
use sat_units::typed::{Angle, Qty, Time};
use serde::{Deserialize, Serialize};

/// 季節のサンプルの既定間隔 [s]（1 日）。
pub const DEFAULT_STEP_S: f64 = sat_astro::constants::SECONDS_PER_DAY;
/// 季節解析の入力。ケースの β 上書きは使わず、実軌道の季節変動を求める。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EclipseSeasonInput {
    pub orbit: OrbitSpec,
    pub duration: Qty<Time>,
    /// 省略時は1日。
    pub step: Option<Qty<Time>>,
    /// マヌーバ（数値伝播のマヌーバがあるときだけ projection が渡す）。あれば各サンプル日の軌道を
    /// マヌーバの順の軌道の推移（`propulsion::orbit_history`）から引く
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maneuvers: Option<PropulsionInput>,
}

impl EclipseSeasonInput {
    /// 軌道の推移（マヌーバが無ければ入力の軌道だけ）。
    fn history(&self) -> Result<OrbitHistory, AnalysisError> {
        match &self.maneuvers {
            Some(p) => orbit_history(p),
            None => Ok(OrbitHistory::constant(self.orbit.clone())),
        }
    }

    /// 季節の途中の時刻 `at` にいる軌道を、その `before_s` 秒前（その軌道の 1 周より短ければ 1 周前。軌道がその後に変わって今の軌道になったときは、変わった時刻）を元期に
    /// 付け替えたものと、元期から `at` までの時間 [s]。軌道の上の位置は季節の走査と同じ。
    pub fn orbit_before(
        &self,
        at: Epoch,
        before_s: f64,
    ) -> Result<(OrbitSpec, f64), AnalysisError> {
        orbit_before(
            &self.history()?,
            at,
            at.seconds_since(self.orbit.epoch),
            before_s,
        )
    }
}

/// [`EclipseSeasonInput::orbit_before`] の、軌道の推移を受ける形（`t` は季節の元期から `at` までの時間 [s]）。
fn orbit_before(
    history: &OrbitHistory,
    at: Epoch,
    t: f64,
    before_s: f64,
) -> Result<(OrbitSpec, f64), AnalysisError> {
    let (seg, since) = history.locate(t)?;
    // 区間の軌道は元期から先だけで決まる（数値伝播は前へ戻れない）
    let lead = before_s.max(seg.orbit.period_s()).min(since).max(0.0);
    Ok((seg.orbit.continued_at(at.plus_seconds(-lead))?, lead))
}

/// 日付付きのサンプル（半影は本影を含まない部分の時間）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EclipseSeasonPoint {
    pub epoch: Epoch,
    pub beta: Qty<Angle>,
    pub umbra: Qty<Time>,
    pub penumbra: Qty<Time>,
}

/// 季節解析の出力。極値の同値は最初のサンプルを選ぶ。判定・違反は付けない。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EclipseSeasonOutput {
    pub points: Vec<EclipseSeasonPoint>,
    /// 本影と半影の合計が最大のサンプル。
    pub longest: EclipseSeasonPoint,
    pub max_eclipse_duration: Qty<Time>,
    pub beta_min: EclipseSeasonPoint,
    pub beta_max: EclipseSeasonPoint,
    /// 蝕が無いと判定したサンプルの数（端数の最終サンプルも含む。日数ではない）。
    pub eclipse_free_samples: usize,
    /// 季節のサンプルの蝕なしフラグを台形則で積算した期間（推定）。
    pub eclipse_free_duration: Qty<Time>,
    pub step: Qty<Time>,
    /// 1 周内の影のサンプル間隔（入力の軌道の周期から。マヌーバで周期が変わるサンプル日はその軌道の周期から）
    pub shadow_step: Qty<Time>,
    /// 1 周中の太陽位置をサンプル日の位置に固定する近似。
    pub fixed_sun_per_orbit: bool,
    /// サンプル日の軌道を変えたマヌーバ（実行の順。マヌーバの推移を使わなければ空）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub maneuvers: Vec<String>,
    pub series: Series,
    /// もう 1 つの天体（月周回なら地球、地球周回なら月）の影を含む蝕の探索の結果。中心天体しか影を落とさない軌道（地球以外の惑星の周回）では出さない
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_shadow: Option<ParentShadowSearch>,
}

/// 軌道条件の季節解析。
pub struct EclipseSeason;

impl Analysis for EclipseSeason {
    const ID: &'static str = "orbit.eclipse_season";
    const TITLE: &'static str = "β と蝕の季節変動";
    const TITLE_EN: &'static str = "Beta angle and eclipse seasons";
    const AREA: AnalysisArea = AnalysisArea::Condition(ConditionTopic::Orbit);
    const KIND: AnalysisKind = AnalysisKind::TimeSeries;
    const DESCRIPTION: &'static str =
        "ミッション期間の β と1周の本影・半影（1周中の太陽位置は固定）";
    const DESCRIPTION_EN: &'static str =
        "Mission beta angle and umbra/penumbra per orbit, holding the Sun fixed within each orbit";
    type Input = EclipseSeasonInput;
    type Output = EclipseSeasonOutput;

    fn run(input: &Self::Input) -> Result<Self::Output, AnalysisError> {
        if input.orbit.central == CentralBody::Sun {
            return Err(AnalysisError::InvalidInput(
                "An orbit around the Sun has no β or eclipse seasons".into(),
            ));
        }
        ensure_positive("duration", input.duration.value())?;
        let step = input.step.map_or(DEFAULT_STEP_S, |q| q.value());
        let times = sample_times(input.duration.value(), step)?;
        // 日ごとの1周を積み上げる。時刻格子・伝播・太陽・影は既存の正本を使う。
        let history = input.history()?;
        let mut used = Vec::new();
        let mut points = Vec::with_capacity(times.len());
        for &t in &times {
            let (seg, dt) = history.locate(t)?;
            if let Some(id) = &seg.maneuver
                && !used.contains(id)
            {
                used.push(id.clone());
            }
            points.push(point(&seg.orbit, dt)?);
        }
        let shadow_step = orbit_shadow_step_s(&input.orbit);
        let mut out = summarize(points, times, step, shadow_step)?;
        out.maneuvers = used;
        out.parent_shadow = parent::search(&history, input.duration.value())?;
        Ok(out)
    }
}

/// 軌道 `orbit` の元期から `t` 秒後のサンプル日（時刻は区間の軌道の元期から）。
fn point(orbit: &OrbitSpec, t: f64) -> Result<EclipseSeasonPoint, AnalysisError> {
    let epoch = orbit.epoch.plus_seconds(t);
    let sun = orbit.central.relative_position_m(Body::Sun, epoch);
    let (umbra, penumbra) = shadow_durations(orbit, t, sun, ShadowModel::Conical)?;
    Ok(EclipseSeasonPoint {
        epoch,
        beta: Qty::from_raw(beta_angle_rad(orbit, epoch)?),
        umbra: Qty::from_raw(umbra),
        penumbra: Qty::from_raw(penumbra),
    })
}

fn orbit_shadow_step_s(orbit: &OrbitSpec) -> f64 {
    shadow_scan_step_s(
        &Trajectory::Elements(orbit.clone()),
        shadow_step_s(orbit.period_s()),
    )
}

fn shadow_durations(
    orbit: &OrbitSpec,
    start: f64,
    sun: sat_astro::math::Vec3,
    model: ShadowModel,
) -> Result<(f64, f64), AnalysisError> {
    // 積分窓はケプラー周期。J2 を含む平均近点角の 1 周とは、低軌道で数秒ずれる。
    let period = orbit.period_s();
    ensure_positive("period", period)?;
    let step = orbit_shadow_step_s(orbit);
    let span = start..start + period;
    let track = orbit.track_over(span.clone(), step)?;
    let times: Vec<_> = sample_times(period, step)?
        .into_iter()
        .map(|t| start + t)
        .collect();
    let shadows = shadow_intervals(&times, orbit.central.radius_m(), model, |t| {
        (track.state_at(t).r_eci, sun, Vec3::ZERO)
    });
    let duration =
        |ranges: &[std::ops::Range<f64>]| ranges.iter().map(|r| r.end - r.start).sum::<f64>();
    let umbra = duration(&shadows.umbra);
    Ok((umbra, (duration(&shadows.outer) - umbra).max(0.0)))
}

fn eclipse(p: &EclipseSeasonPoint) -> f64 {
    p.umbra.value() + p.penumbra.value()
}

fn summarize(
    points: Vec<EclipseSeasonPoint>,
    times: Vec<f64>,
    step: f64,
    shadow_step: f64,
) -> Result<EclipseSeasonOutput, AnalysisError> {
    let first = points
        .first()
        .ok_or_else(|| AnalysisError::InvalidInput("No samples".into()))?;
    let (mut longest, mut beta_min, mut beta_max) = (first, first, first);
    for p in &points {
        if eclipse(p) > eclipse(longest) {
            longest = p;
        }
        if p.beta.value() < beta_min.beta.value() {
            beta_min = p;
        }
        if p.beta.value() > beta_max.beta.value() {
            beta_max = p;
        }
    }
    let free: Vec<_> = points.iter().map(|p| eclipse(p) == 0.0).collect();
    let eclipse_free_duration = Qty::from_raw(
        time_fraction(&times, &free, &[]).value() * times.last().copied().unwrap_or(0.0),
    );
    let channels = season_channels(&points);
    Ok(EclipseSeasonOutput {
        longest: longest.clone(),
        max_eclipse_duration: Qty::from_raw(eclipse(longest)),
        beta_min: beta_min.clone(),
        beta_max: beta_max.clone(),
        eclipse_free_samples: free.iter().filter(|&&f| f).count(),
        eclipse_free_duration,
        step: Qty::from_raw(step),
        shadow_step: Qty::from_raw(shadow_step),
        fixed_sun_per_orbit: true,
        maneuvers: Vec::new(),
        series: Series {
            t: times,
            channels,
            shadows: Vec::new(),
        },
        parent_shadow: None,
        points,
    })
}

fn season_channels(points: &[EclipseSeasonPoint]) -> Vec<Channel> {
    vec![
        Channel::of::<Angle>(
            "beta",
            ChannelKind::Beta,
            points.iter().map(|p| p.beta.value()).collect(),
        ),
        Channel::of::<Time>(
            "umbra",
            ChannelKind::UmbraDuration,
            points.iter().map(|p| p.umbra.value()).collect(),
        ),
        Channel::of::<Time>(
            "penumbra",
            ChannelKind::PenumbraDuration,
            points.iter().map(|p| p.penumbra.value()).collect(),
        ),
    ]
}

#[cfg(test)]
mod tests;
