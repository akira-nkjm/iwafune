//! 外部入熱に使う関節の姿勢。角度の則は電源と共有し、親関節から順に姿勢を合成する。

use crate::power::solar::{SolarJointLaw, SolarJointRange};
use crate::spec::{AnalysisError, Check, Verdict};
use crate::structure::external_geometry::LitSurfaces;
use sat_astro::math::joint::rotate_point;
use sat_astro::math::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// 外面または影の箱を動かす関節。軸・支点・追尾方向は、書かれた姿勢の機体座標系。
#[derive(Debug, Clone, Serialize, Deserialize)]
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

/// ある時刻の関節の角度と、書かれた姿勢からの剛体変換（回転と並進）。
#[derive(Debug, Clone, Copy)]
pub(crate) struct JointPose {
    angle: f64,
    rotation: Quat,
    offset: Vec3,
}

#[derive(Debug, Clone)]
struct ShadowPose {
    angles: Vec<f64>,
    sun: Vec3,
    shading: Rc<LitSurfaces>,
}

/// 部品と関節の対応。影の幾何は直前と同じ角度・太陽方向でだけ使い回す。
#[derive(Debug, Clone, Default)]
pub(crate) struct Motion {
    joints: Vec<ThermalJoint>,
    parents: Vec<Option<usize>>,
    parts: BTreeMap<String, usize>,
    surfaces: Vec<Option<usize>>,
    shadow: RefCell<Option<ShadowPose>>,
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

    /// 角度を求め、子関節の軸・支点・追尾方向に親の動きを重ねる。未定義の角度は前の出力サンプルでの角度を保つ。
    pub(crate) fn at(&self, sun: Vec3, previous: &[JointPose]) -> Vec<JointPose> {
        let mut poses: Vec<JointPose> = Vec::with_capacity(self.joints.len());
        for (i, (j, parent)) in self.joints.iter().zip(&self.parents).enumerate() {
            let (frame, offset) = parent.map_or((Quat::IDENTITY, Vec3::ZERO), |p| {
                (poses[p].rotation, poses[p].offset)
            });
            let previous = previous
                .get(i)
                .map_or_else(|| j.law.initial_angle(j.range), |p| p.angle);
            let angle = j
                .law
                .angle_for(j.axis, j.range, frame.rotate_inverse(sun), previous);
            let rotation = Quat::from_axis_angle(j.axis, angle);
            poses.push(JointPose {
                angle,
                rotation: frame.mul(rotation).normalized(),
                offset: offset + frame.rotate(rotate_point(rotation, j.pivot, Vec3::ZERO)),
            });
        }
        poses
    }

    /// 外面の法線を関節の姿勢へ回す。
    pub(super) fn normal(&self, input: usize, normal: Vec3, poses: &[JointPose]) -> Vec3 {
        self.surfaces
            .get(input)
            .copied()
            .flatten()
            .map_or(normal, |i| poses[i].rotation.rotate(normal))
    }

    /// 動かした影の箱と受光面。覆いは `shading` の書かれた姿勢から引き継ぐ。
    pub(super) fn shading(
        &self,
        shading: &LitSurfaces,
        sun: Vec3,
        poses: &[JointPose],
    ) -> Rc<LitSurfaces> {
        if let Some(last) = self.shadow.borrow().as_ref()
            && last.sun == sun
            && last
                .angles
                .iter()
                .copied()
                .eq(poses.iter().map(|p| p.angle))
        {
            return Rc::clone(&last.shading);
        }
        let moved = Rc::new(shading.at_pose(sun, |id, mut shape| {
            if let Some(&i) = self.parts.get(id) {
                let p = poses[i];
                shape.center = p.offset + p.rotation.rotate(shape.center);
                shape.orientation = p.rotation.mul(shape.orientation).normalized();
            }
            shape
        }));
        *self.shadow.borrow_mut() = Some(ShadowPose {
            angles: poses.iter().map(|p| p.angle).collect(),
            sun,
            shading: Rc::clone(&moved),
        });
        moved
    }

    /// 関節に従う入熱と、書かれた姿勢で扱う量を結果に示す。
    pub(crate) fn joint_pose_check(&self, shadows: bool) -> Option<Check> {
        let shadows = if shadows {
            "Direct-solar shadows between parts follow the rotated geometry."
        } else {
            "This analysis has no active part shadow geometry."
        };
        (!self.is_empty()).then(|| Check::new(
            "joint_pose",
            "Joint pose",
            Verdict::Ok,
            format!(
                "Direct solar, albedo, and planetary infrared use the joint-dependent surface normals. {shadows} \
                 Covered and facing faces, internal view factors, enclosure radiation, conductive couplings, and the thermal image use the written pose."
            ),
        ))
    }
}
