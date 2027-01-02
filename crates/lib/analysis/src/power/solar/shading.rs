//! 電源解析で使う影の幾何。関節角度ごとに受光面と遮る箱の前処理を使い回します。

use super::{JointState, SolarArray, SolarJointLaw};
use crate::structure::external_geometry::{Footprint, LitSurfaces, ShadowingReport};
use sat_astro::math::Vec3;
use sat_astro::math::joint::RigidMotion;
use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::rc::Rc;

const BINS_PER_TURN: f64 = 72.0;
/// 太陽追尾の影を評価する角度の刻み [rad]。
pub(super) const SHADOW_ANGLE_STEP: f64 = TAU / BINS_PER_TURN;

/// パネルが使った影の姿勢と、日照中の太陽方向。
pub(crate) type ShadowSamples = Vec<(Rc<LitSurfaces>, Vec3)>;

/// 電源解析の間だけ使う、角度ごとの影の前処理。
pub struct SolarShading<'a> {
    array: &'a SolarArray,
    reference: Rc<LitSurfaces>,
    moving: Vec<usize>,
    poses: RefCell<HashMap<Vec<u64>, Rc<LitSurfaces>>>,
}

impl<'a> SolarShading<'a> {
    pub(super) fn new(array: &'a SolarArray) -> Option<Self> {
        let reference = LitSurfaces::new(
            array.shadowing.as_ref()?,
            Footprint::Blocks,
            array.panels.iter().map(|p| (p.id.as_str(), p.normal)),
        )?;
        Some(Self {
            array,
            reference: Rc::new(reference),
            moving: array
                .joints
                .iter()
                .enumerate()
                .filter_map(|(i, j)| j.motion.as_ref().map(|_| i))
                .collect(),
            poses: RefCell::default(),
        })
    }

    /// 法線を決めた角度の状態から、影に使う最寄りの姿勢を取ります。
    pub(crate) fn at(&self, state: &JointState) -> Rc<LitSurfaces> {
        let angles: Vec<_> = self
            .moving
            .iter()
            .map(|&i| {
                let j = &self.array.joints[i];
                shadow_angle(state.law(i), j.range, state.angles()[i])
            })
            .collect();
        if angles.iter().all(|&a| a == 0.0) {
            return Rc::clone(&self.reference);
        }
        let key = angles.iter().map(|a| a.to_bits()).collect();
        Rc::clone(self.poses.borrow_mut().entry(key).or_insert_with(|| {
            self.prepare(&angles)
                .map_or_else(|| Rc::clone(&self.reference), Rc::new)
        }))
    }

    fn prepare(&self, angles: &[f64]) -> Option<LitSurfaces> {
        let mut input = self.array.shadowing.clone()?;
        let mut normals: Vec<_> = self
            .array
            .panels
            .iter()
            .map(|p| (p.id.as_str(), p.normal))
            .collect();
        let mut motions = vec![None; self.array.joints.len()];
        for (&i, &angle) in self.moving.iter().zip(angles) {
            let joint = &self.array.joints[i];
            let Some(motion) = &joint.motion else {
                continue;
            };
            // 親は子より前にあり、影の幾何も持つ（`SolarArray::validate_joints`）
            let parent = self.array.parent_of(i).and_then(|p| motions[p]);
            let own = (angle != 0.0).then(|| RigidMotion::about(joint.axis, angle, motion.pivot));
            let moved = match (own, parent) {
                (Some(own), Some(parent)) => own.under(parent),
                (Some(only), None) | (None, Some(only)) => only,
                (None, None) => continue,
            };
            motions[i] = Some(moved);
            let q = moved.rotation;
            for b in input
                .boxes
                .iter_mut()
                .filter(|b| motion.boxes.contains(&b.id))
            {
                (b.position, b.orientation) = moved.pose(b.position, b.orientation);
            }
            for (id, n) in &mut normals {
                if joint.panels.iter().any(|p| p == *id) {
                    *n = q.rotate(*n);
                }
            }
        }
        LitSurfaces::new(&input, Footprint::Blocks, normals)
    }

    /// 発電と同じ姿勢を使って日照割合を集計します。
    pub(crate) fn summary(&self, samples: &ShadowSamples) -> ShadowingReport {
        self.reference
            .summary_at(samples.iter().map(|(pose, sun)| (pose.as_ref(), *sun)))
    }
}

/// 影の幾何に使う関節の角度。追尾は最寄りの 5° の格子点に丸め（可動範囲の端を越える場合は端）、一定の角度はそのまま使う。
/// **影の姿勢の丸めは電源と熱で共有するこの関数だけ**。
pub(crate) fn shadow_angle(
    law: &SolarJointLaw,
    range: Option<super::SolarJointRange>,
    angle: f64,
) -> f64 {
    match law {
        SolarJointLaw::Fixed { .. } => angle,
        SolarJointLaw::SunTracking { .. } | SolarJointLaw::StationTracking { .. } => {
            nearest_tracking_angle(angle, range)
        }
    }
}

/// 最寄りの 5° の格子点を選び、可動範囲の端を越える場合は端を使います。
fn nearest_tracking_angle(angle: f64, range: Option<super::SolarJointRange>) -> f64 {
    let wrapped = angle.rem_euclid(TAU);
    let bin = (wrapped / SHADOW_ANGLE_STEP).round();
    if let Some(r) = range {
        let snap = angle + (bin * SHADOW_ANGLE_STEP - wrapped);
        if snap < r.min.value() {
            return r.min.value();
        }
        if snap > r.max.value() {
            return r.max.value();
        }
    }
    bin.rem_euclid(BINS_PER_TURN) * SHADOW_ANGLE_STEP
}
