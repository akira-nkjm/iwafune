//! センサ FoV と禁止角（`aocs.sensor_fov`）。
//!
//! 軌道と姿勢則の時系列（`sat_astro::timeline`）の各点で、センサの視線（機体座標系）と
//! 太陽・中心天体の縁・そのほかの明るい天体のなす角を求め、禁止角を下回る時間（侵入）の割合を時間平均（台形則）で数える。
//!
//! - 関節（`[joint]`）で動くセンサの視線は、各点の関節の角度で回す（角度の則と姿勢の合成は `crate::joint` を電源・熱と共有）。
//! - 太陽: 日陰中（[`crate::spec::is_sunlit`] が偽）は侵入としない。
//! - 中心天体の縁（`earth_limb`。中心天体が月でも鍵はこの名前）: `視線と中心方向のなす角 − 見込み半角 asin(R/|r|)`。
//!   R は `TimelineSpec.orbit.central` の半径。負なら視線が円盤の中。
//! - そのほかの明るい天体は軌道から決める（[`SensorFovTarget::for_orbit`]）: 中心天体の親（太陽でないとき。月周回の地球）と、
//!   中心天体を回る天然衛星（地球周回の月）。位置は中心天体からの相対（`CentralBody::position_eci_m` の差）。
//!   親は見込み半角 `asin(R/d)` の円盤として縁までの角を取り、衛星は従来どおり中心方向との角を取る（点）。
//!   どれも中心天体の陰にあるとき（`sat_astro::shadow::occulted_by`）は侵入としない。禁止角は月の禁止角の属性（`exclusion_moon`）を使う。

use crate::joint::{JointChain, JointPose, ThermalJoint};
use crate::spec::quantity_text;
use crate::spec::ratio_margin;
use crate::spec::{
    Analysis, AnalysisArea, AnalysisError, AnalysisKind, Channel, ChannelKind, Check, Series,
    System, Verdict, ensure_fraction, ensure_non_negative, longest_window, time_fraction,
};
use sat_astro::ephem::CentralBody;
use sat_astro::math::Vec3;
use sat_astro::timeline::{self, TimelineSpec, Window, sample_weighted_windows};
use sat_units::typed::{Angle, Fraction, Qty, Time};
use serde::{Deserialize, Serialize};

mod geometry;
use geometry::Geometry;

/// センサ FoV と禁止角の入力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SensorFovInput {
    pub timeline: TimelineSpec,
    pub sensors: Vec<SensorFovSensor>,
    /// センサを動かす関節（`parts` はセンサの ID。関節で動くセンサが無ければ省く）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<ThermalJoint>,
}

/// センサ 1 つ。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SensorFovSensor {
    pub id: String,
    /// 視線方向（書かれた姿勢の機体座標系。長さは問わない）
    pub boresight: Vec3,
    /// 視野の半角（参考として出力に返す。禁止角の判定には使わない）
    #[serde(default)]
    pub fov_half_angle: Option<Qty<Angle>>,
    /// 太陽の禁止角（省略時は判定しない）
    #[serde(default)]
    pub exclusion_sun: Option<Qty<Angle>>,
    /// 地球の縁の禁止角（省略時は判定しない）
    #[serde(default)]
    pub exclusion_earth: Option<Qty<Angle>>,
    /// 月の禁止角。月以外の明るい天体（月周回の地球など）にも同じ値を使う（省略時は判定しない）
    #[serde(default)]
    pub exclusion_moon: Option<Qty<Angle>>,
    /// 侵入してよい時間の割合の上限（0〜1）。省略時は侵入があれば警告
    #[serde(default)]
    pub max_intrusion_fraction: Option<Fraction>,
    /// 天体ごとの、侵入してよい時間の割合の上限（0〜1）。与えた天体は、その天体だけの判定（`intrusion:<センサ>:<天体>`）に使う。
    /// 省略した天体は、侵入があれば警告
    #[serde(default)]
    pub max_intrusion_by_target: Vec<SensorFovTargetLimit>,
}

/// 天体 1 つの侵入の割合の上限。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SensorFovTargetLimit {
    pub target: SensorFovTarget,
    pub max_fraction: Fraction,
}

/// 禁止角を調べる天体。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SensorFovTarget {
    Sun,
    /// 中心天体の縁（中心天体が月でもこの名前）
    EarthLimb,
    Moon,
    /// 月周回など、中心天体の親が地球のときの地球
    Earth,
}

impl SensorFovTarget {
    /// 取りうる天体のすべて（軌道ごとに調べる天体は [`SensorFovTarget::for_orbit`]）。
    pub const ALL: [SensorFovTarget; 4] = [Self::Sun, Self::EarthLimb, Self::Moon, Self::Earth];

    /// 暦の天体 `body` に対応する天体（太陽と中心天体の縁を除く）。対応が無い天体は `None`。
    pub fn of_body(body: CentralBody) -> Option<Self> {
        match body {
            CentralBody::Moon => Some(Self::Moon),
            CentralBody::Earth => Some(Self::Earth),
            _ => None,
        }
    }

    /// 軌道の中心天体から決めた、調べる天体の並び: 太陽、中心天体の縁、そして親（太陽でないとき）と天然衛星。
    /// 地球周回は太陽・地球の縁・月、月周回は太陽・月の縁・地球。
    pub fn for_orbit(central: CentralBody) -> Vec<Self> {
        let parent = central.parent().filter(|p| *p != CentralBody::Sun);
        let bright = parent
            .into_iter()
            .chain(central.natural_satellites())
            .filter_map(Self::of_body);
        [Self::Sun, Self::EarthLimb]
            .into_iter()
            .chain(bright)
            .collect()
    }

    /// 判定のキーと時系列のキーに使う天体の名前。
    pub fn key(self) -> &'static str {
        match self {
            Self::Sun => "sun",
            Self::EarthLimb => "earth_limb",
            Self::Moon => "moon",
            Self::Earth => "earth",
        }
    }

    /// この天体となす角の時系列の種類（表示名は service が語彙で引く）。
    fn channel(self) -> ChannelKind {
        match self {
            Self::Sun => ChannelKind::SunAngle,
            Self::EarthLimb => ChannelKind::EarthLimbAngle,
            Self::Moon => ChannelKind::MoonAngle,
            Self::Earth => ChannelKind::EarthAngle,
        }
    }

    fn exclusion(self, s: &SensorFovSensor) -> Option<Qty<Angle>> {
        match self {
            Self::Sun => s.exclusion_sun,
            Self::EarthLimb => s.exclusion_earth,
            // 月以外の明るい天体も同じ属性を使う
            Self::Moon | Self::Earth => s.exclusion_moon,
        }
    }
}

/// センサ FoV と禁止角の出力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SensorFovOutput {
    pub sensors: Vec<SensorFovResult>,
    /// 時系列: `<センサ>:<天体>`（視線とのなす角。天体は `sun`・`earth_limb`・`moon`・`earth` のうち軌道が調べるもの）
    pub series: Series,
    pub checks: Vec<Check>,
    /// 軌道の中心天体（地球以外のときだけ。中心天体の縁の表示名が天体に合うように、表示を作る側が使う。地球周回の出力は従来と同じ）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub central: Option<CentralBody>,
}

/// センサ 1 つの結果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SensorFovResult {
    pub id: String,
    pub fov_half_angle: Option<Qty<Angle>>,
    /// 禁止角を与えた天体ごとの結果
    pub targets: Vec<SensorFovTargetResult>,
    /// どれかの天体が侵入している時間の割合（0〜1）
    pub intrusion_fraction: Fraction,
    /// どれかの天体が侵入している区間
    pub intrusions: Vec<Window>,
}

/// 天体 1 つの結果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SensorFovTargetResult {
    pub target: SensorFovTarget,
    pub exclusion: Qty<Angle>,
    /// 視線とのなす角の最小（侵入とみなさない時間も含む）
    pub min_angle: Qty<Angle>,
    /// 侵入している時間の割合（0〜1）
    pub intrusion_fraction: Fraction,
    /// 最長の侵入
    pub longest_intrusion: Qty<Time>,
    /// 侵入の区間（端は隣り合うサンプルの時刻の中点か、観測期間の端）
    pub windows: Vec<Window>,
}

/// センサ FoV と禁止角。
pub struct SensorFov;

impl Analysis for SensorFov {
    const ID: &'static str = "aocs.sensor_fov";
    const TITLE: &'static str = "センサ FoV と禁止角";
    const AREA: AnalysisArea = AnalysisArea::System(System::Aocs);
    const KIND: AnalysisKind = AnalysisKind::TimeSeries;
    const DESCRIPTION: &'static str =
        "センサの視野への太陽・中心天体の縁・月や地球の侵入を時系列で調べる";
    const TITLE_EN: &'static str = "Sensor FoV and exclusion angles";
    const DESCRIPTION_EN: &'static str = "Time series of Sun, central-body limb and Moon or Earth intrusion into sensor fields of view";
    type Input = SensorFovInput;
    type Output = SensorFovOutput;

    fn run(input: &Self::Input) -> Result<Self::Output, AnalysisError> {
        for s in &input.sensors {
            validate(s)?;
        }
        let ids = input.sensors.iter().map(|s| s.id.as_str());
        let motion = JointChain::new("Sensor", &input.joints, ids)?;
        let samples = timeline::build(&input.timeline)?;
        let central = input.timeline.orbit().central();
        let geometry: Vec<Geometry> = samples.iter().map(|s| Geometry::at(central, s)).collect();
        let targets = SensorFovTarget::for_orbit(central);
        let t: Vec<f64> = samples.iter().map(|s| s.t_s).collect();
        let mut series = Series {
            t: t.clone(),
            channels: Vec::new(),
            shadows: timeline::caster_windows(input.timeline.orbit(), &samples),
        };
        let poses = joint_poses(&motion, &t, &geometry);
        let mut sensors = Vec::new();
        for (i, s) in input.sensors.iter().enumerate() {
            let written = s.boresight.normalized().unwrap_or(Vec3::Z);
            let boresights: Vec<Vec3> =
                poses.iter().map(|p| motion.normal(i, written, p)).collect();
            let result = evaluate_sensor(s, &targets, &t, (&geometry, &boresights), &mut series);
            sensors.push(result);
        }
        let checks = input
            .sensors
            .iter()
            .zip(&sensors)
            .flat_map(|(s, r)| checks_for(s, r))
            .chain(joint_check(&input.joints))
            .collect();
        Ok(SensorFovOutput {
            sensors,
            series,
            checks,
            central: (central != CentralBody::Earth).then_some(central),
        })
    }
}

/// サンプルごとの関節の姿勢（角度が決まらない点は 1 つ前の角度を保つので、時刻の順に求める）。
fn joint_poses(motion: &JointChain, t: &[f64], geometry: &[Geometry]) -> Vec<Vec<JointPose>> {
    let mut previous = Vec::new();
    t.iter()
        .zip(geometry)
        .map(|(&t_s, g)| {
            previous = motion.at(t_s, g.sun_body, &previous);
            previous.clone()
        })
        .collect()
}

/// 関節の角度で視線を回したセンサ（関節が無ければ `None`）。
fn joint_check(joints: &[ThermalJoint]) -> Option<Check> {
    if joints.is_empty() {
        return None;
    }
    let ids: Vec<&str> = joints.iter().map(|j| j.id.as_str()).collect();
    let sensors: Vec<&str> = joints
        .iter()
        .flat_map(|j| j.parts.iter().map(String::as_str))
        .collect();
    Some(Check::new(
        "joint_pose",
        "Joint pose",
        Verdict::Ok,
        format!(
            "The boresight of {} follows the joint angle on {} at each sample",
            sensors.join(", "),
            ids.join(", ")
        ),
    ))
}

fn validate(s: &SensorFovSensor) -> Result<(), AnalysisError> {
    if s.boresight.normalized().is_none() {
        return Err(AnalysisError::InvalidInput(format!(
            "Sensor {} boresight is a zero vector",
            s.id
        )));
    }
    let angles = [
        ("FoV half angle", s.fov_half_angle),
        ("Sun exclusion angle", s.exclusion_sun),
        ("Earth exclusion angle", s.exclusion_earth),
        ("Other bright body exclusion angle", s.exclusion_moon),
    ];
    for (what, a) in angles {
        if let Some(a) = a {
            ensure_non_negative(&format!("Sensor {} {what}", s.id), a.value())?;
        }
    }
    let limits = s
        .max_intrusion_fraction
        .into_iter()
        .chain(s.max_intrusion_by_target.iter().map(|l| l.max_fraction));
    for f in limits {
        ensure_fraction(
            &format!("Sensor {} intrusion fraction limit", s.id),
            f.value(),
        )?;
    }
    Ok(())
}

/// センサ 1 つを評価する。`boresights` は点ごとの視線（単位ベクトル。関節で動かないセンサはどの点も同じ）。
fn evaluate_sensor(
    s: &SensorFovSensor,
    order: &[SensorFovTarget],
    t: &[f64],
    (geometry, boresights): (&[Geometry], &[Vec3]),
    series: &mut Series,
) -> SensorFovResult {
    let mut any = vec![false; t.len()];
    let mut targets = Vec::new();
    for &target in order {
        let (angles, countable): (Vec<f64>, Vec<bool>) = geometry
            .iter()
            .zip(boresights)
            .map(|(g, &b)| g.angle(target, b))
            .unzip();
        let key = format!("{}:{}", s.id, target.key());
        series
            .channels
            .push(Channel::of::<Angle>(key, target.channel(), angles.clone()).about(&s.id));
        let Some(exclusion) = target.exclusion(s) else {
            continue;
        };
        let flags: Vec<bool> = angles
            .iter()
            .zip(&countable)
            .map(|(&a, &c)| c && a < exclusion.value())
            .collect();
        any.iter_mut().zip(&flags).for_each(|(a, &f)| *a |= f);
        let w = sample_weighted_windows(t, &flags);
        targets.push(SensorFovTargetResult {
            target,
            exclusion,
            min_angle: Qty::from_raw(angles.iter().copied().fold(f64::INFINITY, f64::min)),
            intrusion_fraction: time_fraction(t, &flags, &[]),
            longest_intrusion: longest_window(&w),
            windows: w,
        });
    }
    SensorFovResult {
        id: s.id.clone(),
        fov_half_angle: s.fov_half_angle,
        targets,
        // 侵入の割合は周回で区切らず、全期間で数える
        intrusion_fraction: time_fraction(t, &any, &[]),
        intrusions: sample_weighted_windows(t, &any),
    }
}

/// センサ 1 つの判定: 全天体を合わせた侵入（`intrusion:<センサ>`）と、禁止角を与えた天体ごとの侵入（`intrusion:<センサ>:<天体>`）。
fn checks_for(s: &SensorFovSensor, r: &SensorFovResult) -> Vec<Check> {
    let mut checks = vec![verdict(s, r)];
    for t in &r.targets {
        let limit = s
            .max_intrusion_by_target
            .iter()
            .find(|l| l.target == t.target)
            .map(|l| l.max_fraction);
        checks.push(intrusion_check(
            &sat_checkkey::sensor_target_intrusion(&s.id, t.target.key()),
            &format!("{} {} exclusion angle", s.id, t.target.key()),
            t.intrusion_fraction,
            limit,
        ));
    }
    checks
}

/// 全天体を合わせた侵入の判定。
fn verdict(s: &SensorFovSensor, r: &SensorFovResult) -> Check {
    intrusion_check(
        &sat_checkkey::sensor_intrusion(&s.id),
        &format!("{} exclusion angle", s.id),
        r.intrusion_fraction,
        s.max_intrusion_fraction,
    )
}

/// 侵入の割合を上限と比べる。上限が無ければ、侵入があるときは警告（違反にはしない）。
fn intrusion_check(key: &str, label: &str, fraction: Fraction, limit: Option<Fraction>) -> Check {
    let pct = quantity_text::<Fraction>(fraction.value());
    // 余裕 = 上限 / 侵入の割合 − 1（上限が無い・侵入が無ければ余裕を持たない）
    let margin = limit.and_then(|max| ratio_margin(max.value(), fraction.value()));
    let (v, msg) = match limit {
        Some(max) => {
            let v = if fraction <= max {
                Verdict::Ok
            } else {
                Verdict::Violation
            };
            let text = format!(
                "Intrusion {pct} (limit {})",
                quantity_text::<Fraction>(max.value())
            );
            (v, text)
        }
        None if fraction.value() > 0.0 => (Verdict::Warning, format!("Intrusion {pct}")),
        None => (Verdict::Ok, "No intrusion".to_owned()),
    };
    Check::new(key, label, v, msg).with_ratio_margin(margin)
}

#[cfg(test)]
mod bodies_tests;
#[cfg(test)]
mod joint_tests;
#[cfg(test)]
mod tests;
