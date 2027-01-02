//! 軌道ビューア向けの間引きサンプル: 区間（フェーズで効いている軌道）の位置の列・地上軌跡・蝕の区間と、天体の位置の列。
//! 伝播は `sat_astro::orbit::Trajectory`、蝕の区間は `sat_astro::timeline::eclipse_intervals`、地上軌跡の換算は
//! `sat_astro::ground::ground_track_of`、天体の位置は `sat_astro::ephem` が持つ（ここは**どの時刻を取るか**と、表示のための区切りだけ）。
//!
//! サンプルの取り方:
//! - 周期的な軌道（要素・ラグランジュ点）は**代表の 1 周**（元期から周期まで）。繰り返しはビューアが回す（[`SampledPath::repeats`]）。
//! - 1 回限りの軌道（遷移・状態ベクトル・弧の連鎖）は期間の全体。弧の境（通過の日）は必ず点にする。
//! - どちらも、まず期間を [`BASE_INTERVALS`] 等分し、中心から見た向きの変わりが [`MAX_TURN_DEG`] を超える区間（離心軌道の近点など）に
//!   点を足す。これが [`MAX_POINTS`] に収まる軌道（周期的な軌道はほぼすべて）は、ここまで。
//! - 収まらない軌道（何周もする 1 回限りの軌道）は、等分の点に、細かくたどって積算した向きの変わりが [`MANY_TURN_DEG`] 進むごとの点を
//!   足す。上限は [`MANY_TURN_MAX_POINTS`] で、収まらなければ角を広げ、その角を [`SampledPath::coarse_turn_rad`] に残す。
//! - 地上軌跡は、軌道の点の間隔が長い所だけ点を足す（[`TRACK_SPIN_DEG`]）。
//! - 距離の範囲（[`LegView::radius_m`]・[`LegView::earth_distance_m`]）は描く点からではなく、細かくたどった列から求める。
//!
//! 時刻はすべて軌道の元期からの秒（天体の位置の列は呼び手が決めた原点から）。天体の位置の列の点の数は [`body_path_points`]（下限 [`BODY_PATH_POINTS`]、上限 [`MAX_POINTS`]）。

mod rotating;
mod sampling;
mod visibility;

pub use sampling::Extent;
pub use visibility::viewer_visibility;

pub use rotating::{
    EARTH_MOON_REACH_FRACTION, RotatingPair, rotating_body_path, rotating_pairs, to_rotating,
};

use crate::spec::{AnalysisError, ensure_positive};
use sampling::{Scan, between_rows, draw_points, extent};
use sat_astro::constants::OMEGA_EARTH;
use sat_astro::ephem::CentralBody;
use sat_astro::ground::{GroundTrackPoint, ground_track_of};
use sat_astro::math::Vec3;
use sat_astro::orbit::{OrbitTrack, Trajectory, measures_range_from_earth};
use sat_astro::shadow::{ShadowModel, occultation_intervals};
use sat_astro::time::Epoch;
use sat_astro::timeline::geometry::body_distance_from_position_m;
use sat_astro::timeline::{check_sampling, eclipse_intervals, sample_times, shadow_scan_step_s};

/// 最初に期間を等分する区間の数。
pub const BASE_INTERVALS: usize = 180;
/// 1 区間の位置の向きの変わりの上限 [deg]（中心から見た 2 点の位置ベクトルの角）。超える区間に点を足す。
pub const MAX_TURN_DEG: f64 = 3.0;
/// [`MAX_TURN_DEG`] ごとに描く軌道の点の数の上限（弧の境の点を含む）。天体の位置の列の上限でもある。
pub const MAX_POINTS: usize = 720;
/// [`MAX_POINTS`] に収まらない軌道の、点の間の向きの変わり [deg]。
pub const MANY_TURN_DEG: f64 = 6.0;
/// [`MAX_POINTS`] に収まらない軌道の点の数の上限。
pub const MANY_TURN_MAX_POINTS: usize = 8000;
/// 地上軌跡の点の間に地球が自転する角の上限 [deg]。軌道の点の間隔がこれより長い所は、地上軌跡だけ点を足す（間隔が半回転に近づくと、
/// 日付変更線をまたぐ向きを読めない）。
pub const TRACK_SPIN_DEG: f64 = 45.0;
/// 天体の位置の列の点の数の下限（公転 1 周あたりの点の数で増やす）。
pub const BODY_PATH_POINTS: usize = 120;
/// 天体の位置の列の、公転 1 周あたりの点の数。
pub const BODY_POINTS_PER_ORBIT: f64 = 48.0;

/// 間引いた軌道の位置の列。
#[derive(Debug, Clone)]
pub struct SampledPath {
    /// 元期からの経過 [s]（昇順。先頭は 0、末尾は `span_s`）
    pub t_s: Vec<f64>,
    /// 中心天体からの位置 [m]（向きは ECI）
    pub r_m: Vec<Vec3>,
    /// 取った期間の長さ [s]（周期的な軌道は周期、1 回限りの軌道は期間）
    pub span_s: f64,
    /// 周期的な軌道か（真なら、この列がフェーズの期間の中で繰り返す）
    pub repeats: bool,
    /// 点の数の上限のために点の間の向きの変わりを [`MANY_TURN_DEG`] より広げたときの、その角 [rad]（広げていなければ `None`）
    pub coarse_turn_rad: Option<f64>,
    /// 1 周の長さの目安 [s]: 周期的な軌道は周期、1 回限りの軌道は中心のまわりを 1 周する時間の平均（1 周に満たなければ `None`）
    pub revolution_s: Option<f64>,
    /// 列の中の、各周回の始めの時刻 [s]（昇順。先頭は 0）。向きの変わりの積算が 1 周ぶん進むごとに 1 つで、最後の周回は途中で終わりうる
    pub revolution_starts_s: Vec<f64>,
}

/// 蝕の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EclipseKind {
    /// 本影
    Umbra,
    /// 半影（本影を除いた区間）
    Penumbra,
}

/// 蝕の区間 1 つ。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EclipseWindow {
    /// 影を作る天体
    pub caster: CentralBody,
    pub kind: EclipseKind,
    /// 元期からの経過 [s]
    pub start_s: f64,
    pub end_s: f64,
}

/// 区間の表示用のサンプル。
#[derive(Debug, Clone)]
pub struct LegView {
    pub path: SampledPath,
    /// 取った期間の全体での、中心天体の中心からの距離の範囲 [m]（描く点の間の近点・遠点も入る）
    pub radius_m: Extent,
    /// 同じ期間での、地球の中心までの距離の範囲 [m]（地球からの距離を測る軌道だけ。[`measures_range_from_earth`]）
    pub earth_distance_m: Option<Extent>,
    /// 地上軌跡（地球・月のまわりだけ。ほかは `None`）。`path.t_s` の時刻をすべて含み、間隔が長い所は点を足す（[`TRACK_SPIN_DEG`]）。
    /// `path` と同じ添字で引くときは [`LegView::track_at_samples`]
    pub ground_track: Option<Vec<GroundTrackPoint>>,
    /// 取った期間の中の蝕の区間（影を作る天体ごと、時刻の順）
    pub eclipses: Vec<EclipseWindow>,
    /// 日心の軌道で、地球の中心が太陽に隠れて見えない区間（元期からの秒。ほかの中心天体では `None`）
    pub earth_hidden: Option<Vec<std::ops::Range<f64>>>,
}

impl LegView {
    /// 地上軌跡の点のうち、軌道の点（`path.t_s`）と同じ時刻のもの（`path` と同じ添字の並び。地上軌跡が無ければ空）。
    pub fn track_at_samples(&self) -> impl Iterator<Item = &GroundTrackPoint> {
        let mut samples = self.path.t_s.iter().peekable();
        self.ground_track
            .iter()
            .flatten()
            .filter(move |p| samples.next_if(|t| **t == p.t_s).is_some())
    }
}

/// 軌道 `orbit` の表示用のサンプルを作る（軌道の伝播は 1 回の表 [`Trajectory::track`] で、位置・蝕とも同じ表から取る）。
pub fn leg_view(orbit: &Trajectory) -> Result<LegView, AnalysisError> {
    let cycle = orbit.cycle();
    let span_s = cycle.length_s();
    ensure_positive("span", span_s)?;
    // 期間を持たせた軌道の表の刻みは期間から決まるので、内側の軌道の周期から決まる走査の刻みを使う
    let step_s = shadow_scan_step_s(orbit, orbit.table_step_s());
    // 数値伝播は刻みごとの表を作るので、多すぎる刻みはその前に断る
    check_sampling(span_s, step_s)?;
    let track = orbit.track(span_s, step_s)?;
    let position = |t: f64| track.state_at(t).r_eci;
    let breakpoints_s = orbit.breakpoints_s();
    // 表の行の間隔は走査の刻みより細かいことがある
    let mut stops_s = breakpoints_s.clone();
    let rows_s = orbit.row_times_s();
    stops_s.extend(&rows_s);
    let scan = Scan::new(span_s, step_s, &stops_s, position)?;
    let drawn = draw_points(&scan, span_s, &breakpoints_s, position)?;
    let (t_s, r_m): (Vec<f64>, Vec<Vec3>) = drawn.points.into_iter().unzip();
    // 描く点の値が範囲の外に出ないよう、描く時刻も候補にする。表の行の間の極値も落とさない
    let mut range_s = t_s.clone();
    range_s.extend(between_rows(&rows_s));
    let range_s = scan.times_with(&range_s, span_s);
    let radius_m = extent(&range_s, |t| position(t).norm());
    let central = orbit.central();
    let earth_distance_m = measures_range_from_earth(central, orbit.altitude_m()).then(|| {
        extent(&range_s, |t| {
            let epoch = orbit.epoch().plus_seconds(t);
            body_distance_from_position_m(central, epoch, position(t), CentralBody::Earth)
        })
    });
    let ground_track = match central {
        CentralBody::Earth | CentralBody::Moon => {
            let times = track_times(&t_s);
            let at: Vec<Vec3> = times.iter().map(|&t| position(t)).collect();
            Some(ground_track_of(central, orbit.epoch(), &times, &at)?)
        }
        _ => None,
    };
    let shadows = eclipse_intervals(orbit, &track, span_s, ShadowModel::default())?;
    let mut eclipses = Vec::new();
    for s in shadows {
        eclipses.extend(eclipse_windows(s.caster, EclipseKind::Umbra, &s.umbra));
        eclipses.extend(penumbra_windows(s.caster, &s.outer, &s.umbra));
    }
    eclipses.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    let earth_hidden = match central {
        CentralBody::Sun => Some(earth_hidden_by_sun(orbit, &track, span_s, &t_s)?),
        _ => None,
    };
    Ok(LegView {
        path: SampledPath {
            t_s,
            r_m,
            span_s,
            repeats: cycle.period_s().is_some(),
            coarse_turn_rad: drawn.coarse_turn_rad,
            revolution_s: cycle.period_s().or_else(|| scan.revolution_s(span_s)),
            // 周期的な軌道の列は、ちょうど 1 周（積算の丸めで 2 周目を作らない）
            revolution_starts_s: match cycle.period_s() {
                Some(_) => vec![0.0],
                None => scan.revolution_starts_s(),
            },
        },
        radius_m,
        earth_distance_m,
        ground_track,
        eclipses,
        earth_hidden,
    })
}

/// 地上軌跡の時刻: 軌道の点の時刻 `t_s` に、間隔が地球の自転で [`TRACK_SPIN_DEG`] を超える所の等分の点を足す
/// （月の自転は地球よりずっと遅いので、月のまわりでも同じ上限で足りる）。
fn track_times(t_s: &[f64]) -> Vec<f64> {
    let limit = TRACK_SPIN_DEG.to_radians() / OMEGA_EARTH;
    let mut out = Vec::with_capacity(t_s.len());
    out.extend(t_s.first());
    for w in t_s.windows(2) {
        let gap = w[1] - w[0];
        let parts = (gap / limit).ceil().max(1.0);
        out.extend((1..parts as usize).map(|k| w[0] + gap * k as f64 / parts));
        out.push(w[1]);
    }
    out
}

/// 日心の軌道から見て、地球の中心が太陽に隠れる区間。描く点 `drawn_s` は数に上限があり、地球の動きも見ないので、走査の刻みは別に決める:
/// 蝕の走査と同じ軌道の刻み（[`shadow_scan_step_s`]。期間を持たせた軌道でも、内側の軌道の周期から決まる）と、地球が太陽のまわりを
/// [`MAX_TURN_DEG`] 回る時間の短いほう。近点と弧の境のまわりのために `drawn_s` も足す。
fn earth_hidden_by_sun(
    orbit: &Trajectory,
    track: &OrbitTrack,
    span_s: f64,
    drawn_s: &[f64],
) -> Result<Vec<std::ops::Range<f64>>, AnalysisError> {
    let earth_step = heliocentric_period_s(CentralBody::Earth)
        .map_or(f64::INFINITY, |year| year * MAX_TURN_DEG / 360.0);
    let step = shadow_scan_step_s(orbit, orbit.table_step_s().min(earth_step));
    let mut times = sample_times(span_s, step)?;
    times.extend_from_slice(drawn_s);
    times.sort_unstable_by(f64::total_cmp);
    times.dedup();
    Ok(occultation_intervals(
        &times,
        CentralBody::Sun.radius_m(),
        |t| {
            let e = orbit.epoch().plus_seconds(t);
            let earth = CentralBody::Earth.position_eci_m(e) - CentralBody::Sun.position_eci_m(e);
            (track.state_at(t).r_eci, earth, Vec3::ZERO)
        },
    ))
}

fn eclipse_windows(
    caster: CentralBody,
    kind: EclipseKind,
    ranges: &[std::ops::Range<f64>],
) -> Vec<EclipseWindow> {
    ranges
        .iter()
        .map(|r| EclipseWindow {
            caster,
            kind,
            start_s: r.start,
            end_s: r.end,
        })
        .collect()
}

/// 半影の区間（外側の区間から本影の区間を除いたもの）。
fn penumbra_windows(
    caster: CentralBody,
    outer: &[std::ops::Range<f64>],
    umbra: &[std::ops::Range<f64>],
) -> Vec<EclipseWindow> {
    let mut out = Vec::new();
    for o in outer {
        let mut from = o.start;
        for u in umbra.iter().filter(|u| u.end > o.start && u.start < o.end) {
            if u.start > from {
                out.extend(eclipse_windows(
                    caster,
                    EclipseKind::Penumbra,
                    &[from..u.start],
                ));
            }
            from = from.max(u.end);
        }
        if o.end > from {
            out.extend(eclipse_windows(
                caster,
                EclipseKind::Penumbra,
                &[from..o.end],
            ));
        }
    }
    out
}

/// 地上軌跡を日付変更線（経度 ±180°）で区切った線分（経度 [deg]・緯度 [deg]・`start` からの秒の点の列）。経度が ±180° をまたぐ 2 点の間は、
/// 緯度と時刻を線形に補間した境の点（経度 +180° と −180°。同じ時刻）を両側の線分に足す（描くとき、線が横に長く走らない。
/// 時刻を持つので、描く側は時刻から点を引ける）。
pub fn split_at_date_line(track: &[GroundTrackPoint]) -> Vec<Vec<[f64; 3]>> {
    let mut out: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut prev: Option<[f64; 3]> = None;
    for p in track {
        let cur = [p.lon_rad.to_degrees(), p.lat_rad.to_degrees(), p.t_s];
        match (prev, out.last_mut()) {
            (Some(a), Some(seg)) if (cur[0] - a[0]).abs() > 180.0 => {
                // 東向きは 179° → −179°（経度を +360° して補間）、西向きは逆
                let east = cur[0] < a[0];
                let b_lon = if east { cur[0] + 360.0 } else { cur[0] - 360.0 };
                let edge = if east { 180.0 } else { -180.0 };
                let f = (edge - a[0]) / (b_lon - a[0]);
                let lat = a[1] + f * (cur[1] - a[1]);
                let t = a[2] + f * (cur[2] - a[2]);
                seg.push([edge, lat, t]);
                out.push(vec![[-edge, lat, t], cur]);
            }
            (_, Some(seg)) => seg.push(cur),
            _ => out.push(vec![cur]),
        }
        prev = Some(cur);
    }
    out
}

/// 天体 `body` が太陽を回る周期 [s]（月は地球と同じ。太陽は `None`）。位置の列の点の数と、日心の図で惑星の軌道を 1 周分見せる長さを決める。
pub fn heliocentric_period_s(body: CentralBody) -> Option<f64> {
    let n = body
        .sun_mean_motion_rad_s()
        .or_else(|| body.parent()?.sun_mean_motion_rad_s())?;
    Some(core::f64::consts::TAU / n)
}

/// 天体の位置の列の点の数: 公転 1 周あたり [`BODY_POINTS_PER_ORBIT`] 点（周期が分かるとき）で、[`BODY_PATH_POINTS`] 以上
/// [`MAX_POINTS`] 以下。
pub fn body_path_points(span_s: f64, period_s: Option<f64>) -> usize {
    body_position_points(span_s, period_s).max(BODY_PATH_POINTS)
}

/// 時刻の位置を引くためだけの（形を描かない）天体の位置の列の点の数: [`body_path_points`] と同じ密度で、下限は両端の 2 点。
pub fn body_position_points(span_s: f64, period_s: Option<f64>) -> usize {
    period_s.filter(|p| *p > 0.0).map_or(BODY_PATH_POINTS, |p| {
        ((span_s / p * BODY_POINTS_PER_ORBIT).ceil() as usize).clamp(2, MAX_POINTS)
    })
}

/// 天体 `body` の中心天体 `central` から見た位置の列（向きは ECI）。`origin` から `from_s` 秒後を始めに `span_s` 秒を
/// `points` 点（2 以上）で等分する（時刻は `origin` からの秒）。
pub fn body_path(
    central: CentralBody,
    body: CentralBody,
    origin: Epoch,
    (from_s, span_s): (f64, f64),
    points: usize,
) -> Result<(Vec<f64>, Vec<Vec3>), AnalysisError> {
    ensure_positive("span", span_s)?;
    let step = span_s / (points.max(2) - 1) as f64;
    let t_s: Vec<f64> = sample_times(span_s, step)?
        .into_iter()
        .map(|t| from_s + t)
        .collect();
    let r_m = t_s
        .iter()
        .map(|&t| {
            let e = origin.plus_seconds(t);
            body.position_eci_m(e) - central.position_eci_m(e)
        })
        .collect();
    Ok((t_s, r_m))
}

#[cfg(test)]
mod tests;
