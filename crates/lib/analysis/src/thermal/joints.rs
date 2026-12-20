//! 外部入熱に使う関節の姿勢。角度の則は電源と共有し、親関節から順に姿勢を合成する。

use crate::power::solar::{SolarJointLaw, SolarJointRange, shadow_angle};
use crate::spec::{AnalysisError, Check, Verdict};
use crate::structure::external_geometry::LitSurfaces;
use sat_astro::math::Vec3;
use sat_astro::math::joint::RigidMotion;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

/// 外面または影の箱を動かす関節。軸・支点・追尾方向は、書かれた姿勢の機体座標系。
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
    angle: f64,
    motion: RigidMotion,
}

/// 部品と関節の対応。影の幾何は丸めた角度の組ごとに 1 度だけ作って使い回す。
#[derive(Debug, Clone, Default)]
pub(crate) struct Motion {
    joints: Vec<ThermalJoint>,
    parents: Vec<Option<usize>>,
    parts: BTreeMap<String, usize>,
    surfaces: Vec<Option<usize>>,
    shadows: RefCell<HashMap<Vec<u64>, Rc<LitSurfaces>>>,
}

impl Motion {
    /// 親が子より先になるように関節を並べ、部品と外面を関節へ対応させる。
    pub(crate) fn new<'a>(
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
            return Err(AnalysisError::InvalidInput(
                "Duplicate thermal joint ID".into(),
            ));
        }
        while !pending.is_empty() {
            let Some(i) = pending
                .iter()
                .position(|j| j.parent.as_ref().is_none_or(|id| ids.contains_key(id)))
            else {
                return Err(AnalysisError::InvalidInput(
                    "Thermal joint parent is missing or cyclic".into(),
                ));
            };
            let joint = pending.remove(i);
            joint
                .law
                .validate(joint.axis, joint.range, "Thermal", &joint.id)?;
            let index = motion.joints.len();
            ids.insert(&joint.id, index);
            motion
                .parents
                .push(joint.parent.as_ref().and_then(|id| ids.get(id).copied()));
            for part in &joint.parts {
                if motion.parts.insert(part.clone(), index).is_some() {
                    return Err(AnalysisError::InvalidInput(format!(
                        "Thermal part {part} has multiple nearest joints"
                    )));
                }
            }
            motion.joints.push(joint.clone());
        }
        motion.surfaces = surfaces.map(|id| motion.parts.get(id).copied()).collect();
        Ok(motion)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.joints.is_empty()
    }

    /// 親の姿勢（子の軸・支点・追尾方向を動かす）から各関節の角度を決めて姿勢を合成する。
    fn compose(&self, mut angle_of: impl FnMut(usize, RigidMotion) -> f64) -> Vec<JointPose> {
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

    /// 外面の法線を関節の姿勢へ回す。
    pub(super) fn normal(&self, input: usize, normal: Vec3, poses: &[JointPose]) -> Vec3 {
        self.surfaces
            .get(input)
            .copied()
            .flatten()
            .map_or(normal, |i| poses[i].motion.rotation.rotate(normal))
    }

    /// 動かした影の箱と受光面（覆い・向き合う面と、環境に開いている割合も動かした箱で求め直したもの）。
    /// 影の姿勢の角度は電源と同じ丸め（`shadow_angle`）で、丸めた角度の組ごとに 1 つだけ作って使い回す（幾何の使い回しはここだけ）。
    /// 動く箱が書かれた姿勢のままなら `None`（`shading` をそのまま使う）。
    pub(super) fn shading(
        &self,
        shading: &LitSurfaces,
        poses: &[JointPose],
    ) -> Option<Rc<LitSurfaces>> {
        let snapped = self.compose(|i, _| {
            let j = &self.joints[i];
            shadow_angle(&j.law, j.range, poses[i].angle)
        });
        if snapped.iter().all(|p| p.angle == 0.0) {
            return None;
        }
        let key: Vec<u64> = snapped.iter().map(|p| p.angle.to_bits()).collect();
        let mut cache = self.shadows.borrow_mut();
        Some(Rc::clone(cache.entry(key).or_insert_with(|| {
            Rc::new(shading.at_pose(|id, mut shape| {
                if let Some(&i) = self.parts.get(id) {
                    (shape.center, shape.orientation) =
                        snapped[i].motion.pose(shape.center, shape.orientation);
                }
                shape
            }))
        })))
    }

    /// 関節に従う入熱と、書かれた姿勢で扱う量を結果に示す。
    pub(crate) fn joint_pose_check(&self, shadows: bool) -> Option<Check> {
        let shadows = if shadows {
            "Direct-solar shadows between parts follow the rotated geometry (tracking angles are quantised for shadows, as in power)."
        } else {
            "This analysis has no active part shadow geometry."
        };
        (!self.is_empty()).then(|| Check::new(
            "joint_pose",
            "Joint pose",
            Verdict::Ok,
            format!(
                "Direct solar, albedo, and planetary infrared use the joint-dependent surface normals. {shadows} \
                 The covered and facing fractions of the faces (which scale albedo, planetary infrared, and emission to space) follow the joint pose too; \
                 internal view factors, enclosure radiation, conductive couplings, and the thermal image use the written pose; \
                 interference and cone clearance are reported over the joint range by their own analyses."
            ),
        ))
    }
}
