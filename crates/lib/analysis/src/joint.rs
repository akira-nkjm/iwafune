//! 1 軸の関節（`[joint]`）の角度の則と、取付の連鎖での姿勢の合成。電源・熱・姿勢の解析が共有する（どの系にも依存しない）。
//!
//! - 軸・向ける方向・法線は同じ座標系（機体座標、有効な形態の姿勢）。角度 θ は軸まわりの右手系の回転で、`θ = 0` が書かれた姿勢。
//! - `SunTracking`: `R(axis, θ)·track` を太陽方向に最も近づける θ（軸に垂直な面へ射影した 2 つのなす角。
//!   `sat_astro::math::joint::align_angle`）。太陽が軸の方向にあって角度が決まらないときは 1 つ前のサンプルの角度を保つ
//!   （最初のサンプルは 0。範囲があれば範囲に収める）。範囲があれば、範囲の中で理想に最も近い角度（`clamp_angle`）。
//!   蝕の間も幾何のとおりに追う（太陽方向は日照率に関わらず時系列に入っている）。
//! - `StationTracking`: `track` を、見えている地上局のうち仰角が最も高い局へ同じように向ける（`sat_astro::ground::station_in_view`）。
//!   どの局も見えない間と、時系列の無い評価（太陽方向だけを与えるケース）では、1 つ前の角度を保つ。
//! - `Fixed`: 一定の角度。
//! - 駆動の角速度の上限（`max_rate`。任意）があれば、追尾の角度は 1 つ前のサンプルの角度から `max_rate × 経過時間` までしか動かない
//!   （[`SolarJointLaw::step`]）。上限が無ければいつも理想の角度に追い付く。範囲が 1 回転を超えるなら、
//!   同じ向きになる範囲内の角度のうち、1 つ前の角度に最も近いものを目標にする。最初のサンプルは追い付いた状態から始める。
//!
//! 関節が連鎖するとき（[`JointChain`]）は、親の姿勢で子の軸・支点・向ける方向を動かしながら、親から子へ合成する。

use crate::spec::{AnalysisError, Channel, ChannelKind};
use sat_astro::ground::GroundStation;
use sat_astro::math::Vec3;
use sat_astro::math::joint::{RigidMotion, align_angle, clamp_angle, nearest_turn, wrap_half_turn};
use sat_units::typed::{Angle, AngularVelocity, Qty};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod rates;
#[cfg(test)]
mod station_tests;
mod targets;
pub(crate) use rates::JointRates;
pub use targets::JointTargets;

/// 関節の角度を決める則。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SolarJointLaw {
    /// 部品座標（ここでは機体座標）の方向 `track` を太陽に向ける
    SunTracking { track: Vec3 },
    /// 方向 `track` を、`stations` のうち見えていて仰角が最も高い地上局に向ける。見えない間は最後の角度を保つ
    StationTracking {
        track: Vec3,
        stations: Vec<GroundStation>,
    },
    /// 一定の角度
    Fixed { angle: Qty<Angle> },
}

/// 関節の ID → 則。あるモードで有効な則が、入力の関節に書いた則と違う関節だけを入れる（ほかの関節は入力の則のまま）。
/// どの則が有効かは入力を作る側（射影）が決める。
pub type JointLaws = BTreeMap<String, SolarJointLaw>;

/// `laws` の鍵がどれも関節の ID（`ids`）であることを確かめる。
pub(crate) fn check_law_ids<'a>(
    laws: &JointLaws,
    ids: impl Iterator<Item = &'a str>,
    kind: &str,
) -> Result<(), AnalysisError> {
    let ids: BTreeSet<&str> = ids.collect();
    match laws.keys().find(|id| !ids.contains(id.as_str())) {
        Some(id) => Err(AnalysisError::InvalidInput(format!(
            "{kind} joint {id} has a law for a mode, but there is no such joint"
        ))),
        None => Ok(()),
    }
}

/// 地上局を追う関節があれば、その角度の決まり方の文（前に空白を 1 つ置く。無ければ空）。
pub(crate) fn station_note<'a>(
    joints: impl Iterator<Item = (&'a str, &'a SolarJointLaw)>,
) -> String {
    let ids: Vec<&str> = joints
        .filter(|(_, law)| matches!(law, SolarJointLaw::StationTracking { .. }))
        .map(|(id, _)| id)
        .collect();
    if ids.is_empty() {
        return String::new();
    }
    format!(
        " {} turns toward the ground station in view with the highest elevation, and keeps its last angle while no station is in view \
         (the starting angle where only a Sun direction is given, without an orbit).",
        ids.join(", ")
    )
}

/// 動ける角度の範囲（`min < max`）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SolarJointRange {
    pub min: Qty<Angle>,
    pub max: Qty<Angle>,
}

/// 関節の機構（軸・動ける範囲・駆動の角速度の上限）。則によらない。
#[derive(Debug, Clone, Copy)]
pub(crate) struct JointDrive {
    pub(crate) axis: Vec3,
    pub(crate) range: Option<SolarJointRange>,
    pub(crate) max_rate: Option<Qty<AngularVelocity>>,
}

/// ある時刻の関節の角度と、角速度の上限のために残っている、則の求める角度までの差（追い付いていれば 0）[rad]。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct JointStep {
    pub(crate) angle: f64,
    pub(crate) lag: f64,
}

impl SolarJointLaw {
    /// 方向 `track` を相手に向ける則の `track`（一定の角度の則は `None`）。
    pub fn track(&self) -> Option<Vec3> {
        match self {
            Self::SunTracking { track } | Self::StationTracking { track, .. } => Some(*track),
            Self::Fixed { .. } => None,
        }
    }

    /// 1 つ前の角度 `previous` から `dt` [s] 後の角度。**角速度の上限を掛けるのはここだけ**（電源・影・熱・センサの視野が共有する）。
    /// `dt` が `None`（最初のサンプル）なら、上限によらず則の求める角度。範囲があれば範囲の中だけを通り、無ければ近いほうの向きに回る。
    /// 上限のある関節の範囲が 1 回転を超えるなら、同じ向きになる角度のうち `previous` に近いほうへ回る。
    /// 一定の角度の則には上限を掛けない。`aim` は向ける相手の方向（軸と同じ座標系）で、相手が無ければ `None`。
    pub(crate) fn step(
        &self,
        drive: &JointDrive,
        aim: Option<Vec3>,
        previous: f64,
        dt: Option<f64>,
    ) -> JointStep {
        let target = self.angle_for(drive.axis, drive.range, aim, previous);
        let caught_up = JointStep {
            angle: target,
            lag: 0.0,
        };
        let (Some(rate), Some(dt), Some(_)) = (drive.max_rate, dt, self.track()) else {
            return caught_up;
        };
        let target = drive.range.map_or(target, |r| {
            nearest_turn(target, previous, r.min.value(), r.max.value())
        });
        let to_target = match drive.range {
            Some(_) => target - previous,
            None => wrap_half_turn(target - previous),
        };
        let reach = rate.value() * dt.max(0.0);
        if to_target.abs() <= reach {
            return JointStep {
                angle: target,
                lag: 0.0,
            };
        }
        let moved = previous + reach.copysign(to_target);
        JointStep {
            angle: match drive.range {
                Some(_) => moved,
                None => wrap_half_turn(moved),
            },
            lag: to_target.abs() - reach,
        }
    }

    /// 最初の角度。追尾は 0 を可動範囲に収める。
    pub(crate) fn initial_angle(&self, range: Option<SolarJointRange>) -> f64 {
        match self {
            Self::Fixed { angle } => angle.value(),
            Self::SunTracking { .. } | Self::StationTracking { .. } => fit(range, 0.0),
        }
    }

    /// 相手の方向 `aim` に対する角度。角度が決まらなければ直前の角度を保つ。
    fn angle_for(
        &self,
        axis: Vec3,
        range: Option<SolarJointRange>,
        aim: Option<Vec3>,
        previous: f64,
    ) -> f64 {
        match self {
            Self::Fixed { angle } => angle.value(),
            Self::SunTracking { track } | Self::StationTracking { track, .. } => aim
                .and_then(|aim| align_angle(axis, *track, aim))
                .map_or(previous, |ideal| fit(range, ideal)),
        }
    }

    /// 機構と角度の則の入力を検査する。
    pub(crate) fn validate(
        &self,
        &JointDrive {
            axis,
            range,
            max_rate,
        }: &JointDrive,
        kind: &str,
        id: &str,
    ) -> Result<(), AnalysisError> {
        let bad = |what: &str| {
            Err(AnalysisError::InvalidInput(format!(
                "{kind} joint {id} {what}"
            )))
        };
        if axis.normalized().is_none() {
            return bad("axis is a zero vector");
        }
        if self.track().is_some_and(|t| t.normalized().is_none()) {
            return bad("track is a zero vector");
        }
        if matches!(self, Self::StationTracking { stations, .. } if stations.is_empty()) {
            return bad("tracks a ground station, but no station is given");
        }
        if let Some(r) = range {
            let (min, max) = (r.min.value(), r.max.value());
            if !(min.is_finite() && max.is_finite() && min < max) {
                return bad("range needs min < max");
            }
        }
        if max_rate.is_some_and(|r| !(r.value().is_finite() && r.value() > 0.0)) {
            return bad("max_rate must be positive");
        }
        if let SolarJointLaw::Fixed { angle } = self
            && !fixed_angle_allowed(*angle, range)
        {
            return bad("angle is outside its range");
        }
        Ok(())
    }
}

/// `fixed` の関節の角度が使えるか（有限で、範囲があればその中）。**この判定はここだけ**（電源・熱・センサの視野の検査と、質量特性と姿勢の射影が共有する）。
pub fn fixed_angle_allowed(angle: Qty<Angle>, range: Option<SolarJointRange>) -> bool {
    let a = angle.value();
    a.is_finite() && range.is_none_or(|r| a >= r.min.value() && a <= r.max.value())
}

/// 理想の角度を可動範囲に収める。
fn fit(range: Option<SolarJointRange>, ideal: f64) -> f64 {
    range.map_or(ideal, |r| clamp_angle(ideal, r.min.value(), r.max.value()))
}

/// 外面・影の箱・センサを動かす関節。軸・支点・追尾方向は、書かれた姿勢の機体座標系。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ThermalJoint {
    pub id: String,
    /// 取付の連鎖で最も近い親関節。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub pivot: Vec3,
    pub axis: Vec3,
    pub law: SolarJointLaw,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<SolarJointRange>,
    /// 駆動の角速度の上限。省略は制限なし（いつも追い付く）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub max_rate: Option<Qty<AngularVelocity>>,
    /// この関節を最も近い関節とする部品。
    pub parts: Vec<String>,
}

impl ThermalJoint {
    /// 運用中に駆動で回るか（太陽か地上局を追う則。一定の角度の関節は回らない）。
    pub fn is_driven(&self) -> bool {
        self.law.track().is_some()
    }

    fn drive(&self) -> JointDrive {
        JointDrive {
            axis: self.axis,
            range: self.range,
            max_rate: self.max_rate,
        }
    }
}

/// ある時刻の関節の角度と、書かれた姿勢からの剛体運動（親の関節の動きを含む）。
#[derive(Debug, Clone, Copy)]
pub(crate) struct JointPose {
    /// この角度の時刻 [s]
    pub(crate) t_s: f64,
    pub(crate) angle: f64,
    pub(crate) motion: RigidMotion,
}

/// 関節の角度の時系列（key は `joint:<部品>`。`subject` は関節を持つ部品）。**この系列を作るのはここだけ**（電源と熱が共有する）。
pub(crate) fn angle_channel(id: &str, angle: Vec<f64>) -> Channel {
    Channel::of::<Angle>(format!("joint:{id}"), ChannelKind::JointAngle, angle).about(id)
}

/// 部品と関節の対応（親が子より先の順）。
#[derive(Debug, Clone, Default)]
pub(crate) struct JointChain {
    joints: Vec<ThermalJoint>,
    parents: Vec<Option<usize>>,
    parts: BTreeMap<String, usize>,
    surfaces: Vec<Option<usize>>,
}

impl JointChain {
    /// 親が子より先になるように関節を並べ、部品と、向きを回す面（センサなら視線）を関節へ対応させる。`kind` は入力の誤りの文に書く名前。
    pub(crate) fn new<'a>(
        kind: &str,
        joints: &[ThermalJoint],
        surfaces: impl Iterator<Item = &'a str>,
    ) -> Result<Self, AnalysisError> {
        if joints.is_empty() {
            return Ok(Self::default());
        }
        let mut motion = Self::default();
        let mut pending: Vec<_> = joints.iter().collect();
        let mut ids = BTreeMap::new();
        if pending.iter().map(|j| &j.id).collect::<BTreeSet<_>>().len() != pending.len() {
            return Err(AnalysisError::InvalidInput(format!(
                "Duplicate {} joint ID",
                kind.to_lowercase()
            )));
        }
        while !pending.is_empty() {
            let Some(i) = pending
                .iter()
                .position(|j| j.parent.as_ref().is_none_or(|id| ids.contains_key(id)))
            else {
                return Err(AnalysisError::InvalidInput(format!(
                    "{kind} joint parent is missing or cyclic"
                )));
            };
            let joint = pending.remove(i);
            joint.law.validate(&joint.drive(), kind, &joint.id)?;
            let index = motion.joints.len();
            ids.insert(&joint.id, index);
            motion
                .parents
                .push(joint.parent.as_ref().and_then(|id| ids.get(id).copied()));
            for part in &joint.parts {
                if motion.parts.insert(part.clone(), index).is_some() {
                    return Err(AnalysisError::InvalidInput(format!(
                        "{kind} part {part} has multiple nearest joints"
                    )));
                }
            }
            motion.joints.push(joint.clone());
        }
        motion.surfaces = surfaces.map(|id| motion.parts.get(id).copied()).collect();
        Ok(motion)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.joints.is_empty()
    }

    /// 親の姿勢（子の軸・支点・追尾方向を動かす）から各関節の時刻 `t_s` の角度を決めて姿勢を合成する。
    pub(crate) fn compose(
        &self,
        t_s: f64,
        mut angle_of: impl FnMut(usize, RigidMotion) -> f64,
    ) -> Vec<JointPose> {
        let mut poses: Vec<JointPose> = Vec::with_capacity(self.joints.len());
        for (i, (j, parent)) in self.joints.iter().zip(&self.parents).enumerate() {
            let parent = parent.map_or(RigidMotion::IDENTITY, |p| poses[p].motion);
            let angle = angle_of(i, parent);
            poses.push(JointPose {
                t_s,
                angle,
                motion: RigidMotion::about(j.axis, angle, j.pivot).under(parent),
            });
        }
        poses
    }

    /// 時刻 `t_s` [s] に、向ける相手が `targets` にあるときの関節の姿勢（太陽だけなら太陽方向（機体座標）をそのまま渡せる）。角度の則は電源と同じ `SolarJointLaw::step`
    /// （追尾の角度を求める計算はそこだけ）。未定義の角度は前の出力サンプル `previous` での角度を保ち、角速度の上限も
    /// `previous` からの経過時間で掛ける（空なら最初のサンプル）。
    pub(crate) fn at(
        &self,
        t_s: f64,
        targets: impl Into<JointTargets>,
        previous: &[JointPose],
    ) -> Vec<JointPose> {
        let targets = targets.into();
        self.compose(t_s, |i, parent| {
            let j = &self.joints[i];
            let last = previous.get(i);
            let kept = last.map_or_else(|| j.law.initial_angle(j.range), |p| p.angle);
            let aim = targets
                .aim(&j.law)
                .map(|a| parent.rotation.rotate_inverse(a.direction));
            j.law
                .step(&j.drive(), aim, kept, last.map(|p| t_s - p.t_s))
                .angle
        })
    }

    /// 時刻の順の（時刻 [s]、向ける相手）の列での、時刻ごとの関節の姿勢（[`JointChain::at`] を順に進める）。
    pub(crate) fn over<T: Into<JointTargets>>(
        &self,
        samples: impl Iterator<Item = (f64, T)>,
    ) -> Vec<Vec<JointPose>> {
        let mut previous = Vec::new();
        samples
            .map(|(t_s, targets)| {
                previous = self.at(t_s, targets, &previous);
                previous.clone()
            })
            .collect()
    }

    /// 外面の法線（センサなら視線）を関節の姿勢へ回す。
    pub(crate) fn normal(&self, input: usize, normal: Vec3, poses: &[JointPose]) -> Vec3 {
        self.surfaces
            .get(input)
            .copied()
            .flatten()
            .map_or(normal, |i| poses[i].motion.rotation.rotate(normal))
    }

    /// 関節の並び（姿勢の並びと同じ順）。
    pub(crate) fn joints(&self) -> &[ThermalJoint] {
        &self.joints
    }

    /// 部品 `id` を動かす最も近い関節の番号。
    pub(crate) fn joint_of(&self, id: &str) -> Option<usize> {
        self.parts.get(id).copied()
    }
}
