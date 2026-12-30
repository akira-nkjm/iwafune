//! ミッション幾何: フェーズごとの太陽距離・地球距離・太陽–地球–探査機の角（SEP）・太陽–探査機–地球の角（SPE）・光の伝搬時間。
//! 距離と角度の計算・極値の詰め方は `sat_astro::timeline::geometry`（ここは区間の決め方・サンプルの取り方・出力の形だけ）。
//!
//! 入力は区間（leg）の並び。1 区間 = 1 つのフェーズ（フェーズが無い設計は設計の軌道 1 つ）とそのフェーズで効いている軌道で、
//! 区間の期間は次の順に決める（どれを使ったかは出力の `span_basis`）: 軌道が 1 回限りの期間（[`Cycle::OneOff`]）を持てばそれ、
//! なければフェーズの `duration`、それも無ければ軌道の 1 周（[`Cycle::Periodic`]）。区間は元期から始まる。
//! サンプルは区間ごとに [`SAMPLES_PER_LEG`] 個に等分する（時系列の周回数ごとの刻みと違い、数日〜数年の区間でもサンプル数が一定）。
//! 極値はサンプルの前後を黄金分割で詰める（区間の中で単峰とみなすので、周回による速い変動は拾わない。幾何の量の変動は中心天体の軌道半径以下）。
//!
//! 後続の解析（回線・電源の最遠の条件）は、`legs[].earth_distance.max`（最遠の地球距離とその日付）と
//! `legs[].sun_distance.max`（太陽距離が最大の日付）を、フェーズの ID（`legs[].phase`）で引いて読む。
//! 判定・注記は付けない。

use crate::spec::{
    Analysis, AnalysisArea, AnalysisError, AnalysisKind, Channel, ChannelKind, ConditionTopic,
    Series, ensure_positive,
};
use sat_astro::ephem::{Body, CentralBody, Ephemeris, EphemerisSource};
use sat_astro::force::ForceConfig;
use sat_astro::orbit::{Cycle, Propagator, Trajectory};
use sat_astro::time::Epoch;
use sat_astro::timeline::geometry::{
    Extremum, GeometrySample, Metric, geometry_at, refined_extremes,
};
use sat_astro::timeline::sample_times;
use sat_units::typed::{Angle, Dimension, Length, Qty, Time};
use serde::{Deserialize, Serialize};

/// 区間ごとのサンプル数（等分）。
pub const SAMPLES_PER_LEG: usize = 720;

/// 区間の入力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GeometryLegInput {
    /// フェーズの ID（フェーズが無い設計の設計の軌道は `None`）
    pub phase: Option<String>,
    /// そのフェーズで効いている軌道
    pub orbit: Trajectory,
    /// フェーズの期間（書かれていれば）
    pub duration: Option<Qty<Time>>,
}

/// 幾何の入力。区間はフェーズの並びの順。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GeometryInput {
    pub legs: Vec<GeometryLegInput>,
}

/// 区間の期間をどこから決めたか。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum GeometrySpanBasis {
    /// 軌道の 1 回限りの期間（飛行時間など）
    OneOff,
    /// フェーズの `duration`
    PhaseDuration,
    /// 軌道の 1 周
    OneCycle,
}

/// 日付つきの値。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Dated<T> {
    pub epoch: Epoch,
    pub value: T,
}

/// 区間の中の最小と最大（それぞれの日付つき）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DatedRange<T> {
    pub min: Dated<T>,
    pub max: Dated<T>,
}

/// 区間 1 つの結果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GeometryLeg {
    /// フェーズの ID（設計の軌道は `None`）
    pub phase: Option<String>,
    /// 軌道の中心天体
    pub central: CentralBody,
    /// 区間の始め（軌道の元期）
    pub start: Epoch,
    pub span: Qty<Time>,
    /// 期間の決め方
    pub span_basis: GeometrySpanBasis,
    /// サンプルの刻み（期間 / サンプル数）
    pub sample_step: Qty<Time>,
    /// 太陽の中心までの距離の範囲
    pub sun_distance: DatedRange<Qty<Length>>,
    /// 地球の中心までの距離の範囲（地球を回る軌道では軌道半径）
    pub earth_distance: DatedRange<Qty<Length>>,
    /// 太陽–地球–探査機の角の最小（合に最も近い日）
    pub sep_min: Dated<Qty<Angle>>,
    /// 地球までの片道の光の伝搬時間の最大
    pub light_time_max: Dated<Qty<Time>>,
    /// 天体の位置の出所（区間の始めと終わりの両方が DE440 の範囲内なら DE440、そうでなければ解析式）
    pub ephemeris: EphemerisSource,
    /// 区間の始めからの経過に対する、太陽距離・地球距離・SEP・SPE
    pub series: Series,
}

/// 幾何の出力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GeometryOutput {
    pub legs: Vec<GeometryLeg>,
}

/// ミッション幾何の解析。
pub struct Geometry;

impl Analysis for Geometry {
    const ID: &'static str = "orbit.geometry";
    const TITLE: &'static str = "ミッション幾何（太陽・地球との距離と角）";
    const TITLE_EN: &'static str = "Mission geometry";
    const AREA: AnalysisArea = AnalysisArea::Condition(ConditionTopic::Orbit);
    const KIND: AnalysisKind = AnalysisKind::TimeSeries;
    const DESCRIPTION: &'static str =
        "フェーズごとの太陽距離・地球距離・SEP・SPE・光の伝搬時間（最小・最大と日付、時系列）";
    const DESCRIPTION_EN: &'static str = "Sun and Earth distance, Sun-Earth-probe and Sun-probe-Earth angles and light time per phase: extremes with dates, and series";
    type Input = GeometryInput;
    type Output = GeometryOutput;

    fn run(input: &Self::Input) -> Result<Self::Output, AnalysisError> {
        if input.legs.is_empty() {
            return Err(AnalysisError::InvalidInput(
                "No orbit legs to evaluate".into(),
            ));
        }
        let legs = input.legs.iter().map(leg).collect::<Result<_, _>>()?;
        Ok(GeometryOutput { legs })
    }
}

/// 区間の期間 [s] とその決め方: 1 回限りの期間 → フェーズの期間 → 軌道の 1 周。
pub fn leg_span(cycle: Cycle, duration: Option<Qty<Time>>) -> (f64, GeometrySpanBasis) {
    match (cycle, duration) {
        (Cycle::OneOff { span_s }, _) => (span_s, GeometrySpanBasis::OneOff),
        (Cycle::Periodic { .. }, Some(d)) => (d.value(), GeometrySpanBasis::PhaseDuration),
        (Cycle::Periodic { period_s }, None) => (period_s, GeometrySpanBasis::OneCycle),
    }
}

/// 極値を日付つきの量にする（量の種類は受け取る側の型で決まる）。
fn dated_at<D: Dimension>(start: Epoch, e: Extremum) -> Dated<Qty<D>> {
    Dated {
        epoch: start.plus_seconds(e.t_s),
        value: Qty::from_raw(e.value),
    }
}

/// サンプルの時系列（太陽距離・地球距離・SEP・SPE）。
fn series(times: Vec<f64>, samples: &[GeometrySample]) -> Series {
    Series {
        t: times,
        channels: vec![
            Channel::of::<Length>(
                "sun_distance",
                ChannelKind::SunDistance,
                samples.iter().map(|s| s.sun_distance_m).collect(),
            ),
            Channel::of::<Length>(
                "earth_distance",
                ChannelKind::EarthDistance,
                samples.iter().map(|s| s.earth_distance_m).collect(),
            ),
            Channel::of::<Angle>(
                "sep",
                ChannelKind::SunEarthProbeAngle,
                samples.iter().map(|s| s.sep_rad).collect(),
            ),
            Channel::of::<Angle>(
                "spe",
                ChannelKind::SunProbeEarthAngle,
                samples.iter().map(|s| s.spe_rad).collect(),
            ),
        ],
        shadows: Vec::new(),
    }
}

fn leg(input: &GeometryLegInput) -> Result<GeometryLeg, AnalysisError> {
    let orbit = &input.orbit;
    let (span, span_basis) = leg_span(orbit.cycle(), input.duration);
    ensure_positive("span", span)?;
    let step = span / SAMPLES_PER_LEG as f64;
    let times = sample_times(span, step)?;
    let start = orbit.epoch();
    let samples = geometry_at(orbit, start, &times)?;
    let extremes = |metric| {
        refined_extremes(orbit, start, &samples, metric)?
            .ok_or_else(|| AnalysisError::InvalidInput("No samples".into()))
    };
    let (sun, earth) = (
        extremes(Metric::SunDistance)?,
        extremes(Metric::EarthDistance)?,
    );
    let eph = Ephemeris::registered();
    let reads = reads_of(orbit, start, start.plus_seconds(span), &|b, e| {
        eph.source_for(b, e)
    });
    let ephemeris = eph.source_for_reads(&reads);
    let series = series(times, &samples);
    Ok(GeometryLeg {
        phase: input.phase.clone(),
        central: orbit.central(),
        start,
        span: Qty::from_raw(span),
        span_basis,
        sample_step: Qty::from_raw(step),
        sun_distance: DatedRange {
            min: dated_at(start, sun.min),
            max: dated_at(start, sun.max),
        },
        earth_distance: DatedRange {
            min: dated_at(start, earth.min),
            max: dated_at(start, earth.max),
        },
        sep_min: dated_at(start, extremes(Metric::Sep)?.min),
        light_time_max: dated_at(start, extremes(Metric::LightTime)?.max),
        ephemeris,
        series,
    })
}

/// 天体と日時の暦の出所を引く関数（[`sat_astro::ephem::Ephemeris::source_for`]）。
type SourceFn<'a> = &'a dyn Fn(Body, Epoch) -> EphemerisSource;

/// 区間（`start` から `end`）の計算が暦から実際に読む（天体, 日時）の組（出所の判定に使う）。太陽（幾何の基準）を区間の両端で読み、
/// 軌道は、その軌道が伝播する期間の両端で自分が読む天体を読む（連鎖は弧ごと。後の弧だけが使う天体を前の弧の端では読まない）。
fn reads_of(orbit: &Trajectory, start: Epoch, end: Epoch, source: SourceFn) -> Vec<(Body, Epoch)> {
    let mut reads = Vec::new();
    for t in [start, end] {
        add_read(&mut reads, Body::Sun, t);
    }
    orbit_reads(orbit, (start, end), source, &mut reads);
    reads
}

fn add_read(out: &mut Vec<(Body, Epoch)>, body: Body, at: Epoch) {
    if !out.contains(&(body, at)) {
        out.push((body, at));
    }
}

/// 軌道が期間 `window`（始め, 終わり）に読む（天体, 日時）の組。連鎖は弧ごとに、その弧の期間と窓の重なりで見る
/// （最後の弧は窓の終わりまで延長する）。期間つきの軌道は中身を見る。
fn orbit_reads(
    orbit: &Trajectory,
    window: (Epoch, Epoch),
    source: SourceFn,
    out: &mut Vec<(Body, Epoch)>,
) {
    match orbit {
        Trajectory::Spanned { orbit, .. } => orbit_reads(orbit, window, source, out),
        Trajectory::Arcs(chain) => arcs_reads(chain.arcs(), window, source, out),
        Trajectory::Elements(spec) => {
            let mut bodies: Vec<Body> = spec.central.as_body().into_iter().collect();
            match &spec.propagator {
                Propagator::Numerical { forces } => {
                    bodies.extend(forces_bodies(spec.central, forces));
                }
                Propagator::NumericalMean { forces } => {
                    bodies.extend(forces_bodies(spec.central, forces));
                }
                _ => {}
            }
            add_bodies(out, &bodies, window);
        }
        Trajectory::State(spec) => {
            let mut bodies: Vec<Body> = spec.central.as_body().into_iter().collect();
            bodies.extend(forces_bodies(spec.central, &spec.forces));
            add_bodies(out, &bodies, window);
        }
        // 表の軌道は、位置を暦から読まない（原点の天体の位置だけ）
        Trajectory::Table(spec) => {
            let bodies: Vec<Body> = spec.central.as_body().into_iter().collect();
            add_bodies(out, &bodies, window);
        }
        Trajectory::Synodic(spec) => {
            // 位相の基準元期（元期を付け替えると窓の外に残る）と窓の両端で、副天体の主天体まわりの状態を取る。
            // 状態は位置と速度の差分（前後の位置）を暦から読むので、それも含める（[`CentralBody::state_about_parent_reads`]）。
            let pair: Vec<Body> = [spec.primary, spec.secondary]
                .into_iter()
                .filter_map(CentralBody::as_body)
                .collect();
            add_bodies(out, &pair, window);
            let reference = spec.phase_reference_epoch();
            for b in [spec.primary, spec.secondary]
                .into_iter()
                .filter_map(CentralBody::as_body)
            {
                add_read(out, b, reference);
            }
            for t in [window.0, window.1, reference] {
                for (b, at) in spec.secondary.state_about_parent_reads(t, source) {
                    add_read(out, b, at);
                }
            }
        }
    }
}

/// 連鎖の弧ごとに、その弧の期間と窓の重なりで読む組を集める（最後の弧は窓の終わりまで延長する）。
fn arcs_reads(
    arcs: &[Trajectory],
    window: (Epoch, Epoch),
    source: SourceFn,
    out: &mut Vec<(Body, Epoch)>,
) {
    for (i, arc) in arcs.iter().enumerate() {
        let lo = if arc.epoch().seconds_since(window.0) > 0.0 {
            arc.epoch()
        } else {
            window.0
        };
        let own_end = arc.epoch().plus_seconds(arc.span_s().unwrap_or(0.0));
        let hi = if i + 1 == arcs.len() || own_end.seconds_since(window.1) > 0.0 {
            window.1
        } else {
            own_end
        };
        if hi.seconds_since(lo) >= 0.0 {
            orbit_reads(arc, (lo, hi), source, out);
        }
    }
}

/// 天体を、窓の両端で読む組にする。
fn add_bodies(out: &mut Vec<(Body, Epoch)>, bodies: &[Body], window: (Epoch, Epoch)) {
    for b in bodies {
        for t in [window.0, window.1] {
            add_read(out, *b, t);
        }
    }
}

/// 数値伝播の力モデルが読む天体（第三体は中心天体自身を除く。固体潮汐は太陽と月の位置を使う）。
fn forces_bodies(central: CentralBody, forces: &ForceConfig) -> Vec<Body> {
    let tide = forces.solid_tide.then_some(Body::Moon);
    forces
        .third_bodies
        .iter()
        .copied()
        .chain(tide)
        .filter(|b| Some(*b) != central.as_body())
        .collect()
}

#[cfg(test)]
mod tests;
