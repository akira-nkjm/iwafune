//! 1 軸の関節（`[joint]`）の角度の則と、取付の連鎖での姿勢の合成。電源・熱・姿勢の解析が共有する（どの系にも依存しない）。
//!
//! - 軸・向ける方向・法線は同じ座標系（機体座標、有効な形態の姿勢）。角度 θ は軸まわりの右手系の回転で、`θ = 0` が書かれた姿勢。
//! - `SunTracking`: `R(axis, θ)·track` を太陽方向に最も近づける θ（軸に垂直な面へ射影した 2 つのなす角。
//!   `sat_astro::math::joint::align_angle`）。太陽が軸の方向にあって角度が決まらないときは 1 つ前のサンプルの角度を保つ
//!   （最初のサンプルは 0。範囲があれば範囲に収める）。範囲があれば、範囲の中で理想に最も近い角度（`clamp_angle`）。
//!   蝕の間も幾何のとおりに追う（太陽方向は日照率に関わらず時系列に入っている）。
//! - `Fixed`: 一定の角度。
//!
//! 関節が連鎖するとき（[`JointChain`]）は、親の姿勢で子の軸・支点・向ける方向を動かしながら、親から子へ合成する。

use crate::spec::AnalysisError;
use sat_astro::math::Vec3;
use sat_astro::math::joint::{RigidMotion, align_angle, clamp_angle};
use sat_units::typed::{Angle, Qty};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// 関節の角度を決める則。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SolarJointLaw {
    /// 部品座標（ここでは機体座標）の方向 `track` を太陽に向ける
    SunTracking { track: Vec3 },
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

/// 動ける角度の範囲（`min < max`）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SolarJointRange {
    pub min: Qty<Angle>,
    pub max: Qty<Angle>,
}

impl SolarJointLaw {
    /// 最初の角度。太陽追尾は 0 を可動範囲に収める。
    pub(crate) fn initial_angle(&self, range: Option<SolarJointRange>) -> f64 {
        match self {
            Self::Fixed { angle } => angle.value(),
            Self::SunTracking { .. } => fit(range, 0.0),
        }
    }

    /// 太陽方向に対する角度。角度が決まらなければ直前の角度を保つ。
    pub(crate) fn angle_for(
        &self,
        axis: Vec3,
        range: Option<SolarJointRange>,
        sun: Vec3,
        previous: f64,
    ) -> f64 {
        match self {
            Self::Fixed { angle } => angle.value(),
            Self::SunTracking { track } => {
                align_angle(axis, *track, sun).map_or(previous, |ideal| fit(range, ideal))
            }
        }
    }

    /// 軸と角度の則の入力を検査する。
    pub(crate) fn validate(
        &self,
        axis: Vec3,
        range: Option<SolarJointRange>,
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
        if let SolarJointLaw::SunTracking { track } = self
            && track.normalized().is_none()
        {
            return bad("track is a zero vector");
        }
        if let Some(r) = range {
            let (min, max) = (r.min.value(), r.max.value());
            if !(min.is_finite() && max.is_finite() && min < max) {
                return bad("range needs min < max");
            }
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
    /// この関節を最も近い関節とする部品。
    pub parts: Vec<String>,
}

/// ある時刻の関節の角度と、書かれた姿勢からの剛体運動（親の関節の動きを含む）。
#[derive(Debug, Clone, Copy)]
pub(crate) struct JointPose {
    pub(crate) angle: f64,
    pub(crate) motion: RigidMotion,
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
            joint
                .law
                .validate(joint.axis, joint.range, kind, &joint.id)?;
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

    /// 親の姿勢（子の軸・支点・追尾方向を動かす）から各関節の角度を決めて姿勢を合成する。
    pub(crate) fn compose(
        &self,
        mut angle_of: impl FnMut(usize, RigidMotion) -> f64,
    ) -> Vec<JointPose> {
        let mut poses: Vec<JointPose> = Vec::with_capacity(self.joints.len());
        for (i, (j, parent)) in self.joints.iter().zip(&self.parents).enumerate() {
            let parent = parent.map_or(RigidMotion::IDENTITY, |p| poses[p].motion);
            let angle = angle_of(i, parent);
            poses.push(JointPose {
                angle,
                motion: RigidMotion::about(j.axis, angle, j.pivot).under(parent),
            });
        }
        poses
    }

    /// 太陽方向 `sun`（機体座標）での関節の姿勢。角度の則は電源と同じ `SolarJointLaw::angle_for`
    /// （追尾の角度を求める計算はそこだけ）。未定義の角度は前の出力サンプルでの角度を保つ。
    pub(crate) fn at(&self, sun: Vec3, previous: &[JointPose]) -> Vec<JointPose> {
        self.compose(|i, parent| {
            let j = &self.joints[i];
            let kept = previous
                .get(i)
                .map_or_else(|| j.law.initial_angle(j.range), |p| p.angle);
            j.law
                .angle_for(j.axis, j.range, parent.rotation.rotate_inverse(sun), kept)
        })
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
