//! 外部入熱に使う関節の姿勢。角度の則と連鎖の合成は [`crate::joint`] が持ち、ここは影の幾何の使い回しと結果の注意を足す。

pub(crate) use crate::joint::JointPose;
use crate::joint::{JointChain, JointTargets, ThermalJoint, angle_channel, station_note};
use crate::power::solar::shadow_angle;
use crate::spec::{AnalysisError, Channel, Check, Verdict};
use crate::structure::external_geometry::LitSurfaces;
use sat_astro::math::{Quat, Vec3};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// 部品と関節の対応。影の幾何は丸めた角度の組ごとに 1 度だけ作って使い回す。
#[derive(Debug, Clone, Default)]
pub(crate) struct Motion {
    chain: JointChain,
    shadows: RefCell<HashMap<Vec<u64>, Rc<LitSurfaces>>>,
}

impl Motion {
    /// 部品と外面を関節へ対応させる。
    pub(crate) fn new<'a>(
        joints: &[ThermalJoint],
        surfaces: impl Iterator<Item = &'a str>,
    ) -> Result<Self, AnalysisError> {
        Ok(Self {
            chain: JointChain::new("Thermal", joints, surfaces)?,
            shadows: RefCell::default(),
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.chain.is_empty()
    }

    /// 時刻 `t_s` [s]、相手 `targets` に向けた関節の姿勢（[`JointChain::at`]）。
    pub(crate) fn at(
        &self,
        t_s: f64,
        targets: impl Into<JointTargets>,
        previous: &[JointPose],
    ) -> Vec<JointPose> {
        self.chain.at(t_s, targets, previous)
    }

    /// サンプルごとの関節の姿勢 `poses` から、関節ごとの角度の時系列を作る（熱画像が部品を回して描く）。
    pub(super) fn angle_channels(&self, poses: &[Vec<JointPose>]) -> Vec<Channel> {
        self.chain
            .joints()
            .iter()
            .enumerate()
            .map(|(i, j)| angle_channel(&j.id, poses.iter().map(|p| p[i].angle).collect()))
            .collect()
    }

    /// 外面の法線を関節の姿勢へ回す（[`JointChain::normal`]）。
    pub(super) fn normal(&self, input: usize, normal: Vec3, poses: &[JointPose]) -> Vec3 {
        self.chain.normal(input, normal, poses)
    }

    /// 影と内部の放射の幾何に使う姿勢。角度は電源の影と同じ丸め（`shadow_angle`）。動く箱が書かれた姿勢のままなら `None`。
    /// **幾何を求め直す角度の刻みはここだけ。**
    pub(super) fn snapped(&self, poses: &[JointPose]) -> Option<Vec<JointPose>> {
        let snapped = self
            .chain
            .compose(poses.first().map_or(0.0, |p| p.t_s), |i, _| {
                let j = &self.chain.joints()[i];
                shadow_angle(&j.law, j.range, poses[i].angle)
            });
        snapped.iter().any(|p| p.angle != 0.0).then_some(snapped)
    }

    /// 丸めた角度の組の、使い回しの鍵。
    pub(super) fn key(snapped: &[JointPose]) -> Vec<u64> {
        snapped.iter().map(|p| p.angle.to_bits()).collect()
    }

    /// 部品 `id` の位置と向き `at` を、姿勢 `poses` へ動かす（関節の付かない部品はそのまま）。
    pub(super) fn moved(&self, id: &str, at: (Vec3, Quat), poses: &[JointPose]) -> (Vec3, Quat) {
        self.chain
            .joint_of(id)
            .map_or(at, |i| poses[i].motion.pose(at.0, at.1))
    }

    /// 動かした影の箱と受光面（覆い・向き合う面と、環境に開いている割合も動かした箱で求め直したもの）。
    /// 丸めた角度（[`Motion::snapped`]）の組ごとに 1 つだけ作って使い回す（影の幾何の使い回しはここだけ）。
    /// 動く箱が書かれた姿勢のままなら `None`（`shading` をそのまま使う）。
    pub(super) fn shading(
        &self,
        shading: &LitSurfaces,
        poses: &[JointPose],
    ) -> Option<Rc<LitSurfaces>> {
        let snapped = self.snapped(poses)?;
        let mut cache = self.shadows.borrow_mut();
        Some(Rc::clone(cache.entry(Self::key(&snapped)).or_insert_with(
            || {
                Rc::new(shading.at_pose(|id, mut shape| {
                    (shape.center, shape.orientation) =
                        self.moved(id, (shape.center, shape.orientation), &snapped);
                    shape
                }))
            },
        )))
    }

    /// 関節に従う入熱と、書かれた姿勢で扱う量を結果に示す。
    pub(crate) fn joint_pose_check(&self, shadows: bool) -> Option<Check> {
        let shadows = if shadows {
            "Direct-solar shadows between parts follow the rotated geometry (tracking angles are quantised for shadows, as in power)."
        } else {
            "This analysis has no active part shadow geometry."
        };
        let joints = self.chain.joints().iter();
        let station = station_note(joints.map(|j| (j.id.as_str(), &j.law)));
        (!self.is_empty()).then(|| Check::new(
            "joint_pose",
            "Joint pose",
            Verdict::Ok,
            format!(
                "Direct solar, albedo, and planetary infrared use the joint-dependent surface normals.{station} {shadows} \
                 The covered and facing fractions of the faces (which scale albedo, planetary infrared, and emission to space) follow the joint pose too; \
                 internal view factors follow it as well (at the angles quantised for shadows; the listed couplings are those of the written pose), \
                 while the box model of the enclosure and the conductive couplings use the written pose; \
                 interference and cone clearance are reported over the joint range by their own analyses."
            ),
        ))
    }
}
