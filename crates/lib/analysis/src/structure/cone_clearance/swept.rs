//! 関節の可動範囲にわたる円錐の遮りの走査（`structure.cone_clearance`）。
//!
//! 書かれた姿勢の結果（[`super`]）はそのままで、それに加えて、関節ごとに、その関節が動かす物（担い手の円錐か、箱）を
//! 可動範囲の格子（[`crate::structure::joint_range`]。質量特性の走査と同じ格子）の各角度へ `RigidMotion` で動かし、
//! 同じ判定（[`super::cone::contact`]）を繰り返す。円錐を動かすときは、頂点を点として、軸を回転として動かす。
//! 関節 1 つずつ、ほかの関節は書かれた姿勢のまま（組み合わせた極値は探さない）。
//! **担い手と箱がどちらも同じ関節に動かされる組は、相対の位置が変わらないので走査しない**。
//!
//! 枝刈り（重ならないことが確実なときだけ飛ばすので、結果は変わらない）: 関節ごとに、動く物が支点のまわりに回って通る領域に
//! 入らない組は全角度を飛ばし、角度ごとに、箱を包む球が円錐の頂点から距離の上限より遠い組は判定を飛ばす。

use super::ConeCarrier;
use super::cone::{Cone, contact};
use crate::spec::{Check, Verdict};
use crate::structure::interference::obb::OrientedBox;
use crate::structure::interference::{InterferenceBox, on_mount_chain};
use crate::structure::joint_range::{JointRangeSweep, SweptJoint, orbit_disjoint};
use sat_astro::math::Vec3;

/// 角度ごとの判定: 円錐に入れば `(最小の角度, 頂点からの最短距離)`。
pub(super) type Sample = Option<(f64, f64)>;

/// 関節 1 つで走査した（担い手, 箱）の組。`cone` は判定した円錐の並びの添字、`part` は箱の並びの添字。
pub(super) struct ConePairSamples {
    pub cone: usize,
    pub part: usize,
    pub samples: Vec<Sample>,
}

/// 関節 1 つの走査の結果。
pub(super) struct JointCones {
    pub sweep: JointRangeSweep,
    pub angles: Vec<f64>,
    pub pairs: Vec<ConePairSamples>,
}

/// 円錐を包む球（頂点・距離の上限）。上限が無ければ `None`（枝刈りをしない）。
fn cone_sphere(c: &Cone) -> Option<(Vec3, f64)> {
    c.range.map(|r| (c.apex, r))
}

fn box_sphere(b: &OrientedBox) -> (Vec3, f64) {
    (b.center, b.half_extent.norm())
}

/// 全関節を走査する（値が不正で走査できない関節は、理由の注意に回して走査から外す）。`cones` は判定した円錐（担い手と円錐）、`boxes`・`placed` は使える箱（同じ並び）。
pub(super) fn sweep_joints(
    cones: &[(&ConeCarrier, Cone)],
    boxes: &[&InterferenceBox],
    placed: &[OrientedBox],
    joints: &[SweptJoint],
) -> (Vec<JointCones>, Vec<Check>) {
    let mut out = Vec::new();
    let mut failures = Vec::new();
    for joint in joints {
        let moves_something = boxes.iter().any(|b| joint.moves_part(&b.id))
            || cones.iter().any(|(c, _)| joint.moves_part(&c.id));
        if !moves_something {
            continue;
        }
        // 関節の値が不正でも、書かれた姿勢の結果は残す。その関節だけ走査せず、理由を注意に載せる
        let samples = match joint.samples() {
            Ok(Some(samples)) => samples,
            Ok(None) => continue,
            Err(e) => {
                failures.push(Check::new(
                    "joint_clearance",
                    "Cone clearance over the joint range",
                    Verdict::Warning,
                    format!(
                        "Joint `{}` was not swept ({e}); only the written pose is judged for it",
                        joint.id
                    ),
                ));
                continue;
            }
        };
        let candidates = candidates(cones, boxes, placed, joint);
        let mut moving: Vec<(Vec3, f64)> = Vec::new();
        for &(k, i) in &candidates {
            let sphere = if joint.moves_part(&cones[k].0.id) {
                cone_sphere(&cones[k].1).unwrap_or((cones[k].1.apex, f64::INFINITY))
            } else {
                box_sphere(&placed[i])
            };
            moving.push(sphere);
        }
        let sweep = JointRangeSweep::new(joint, &samples, candidates.len(), joint.reach(&moving));
        let pairs = evaluate(cones, placed, joint, &samples.angles, &candidates);
        out.push(JointCones {
            sweep,
            angles: samples.angles,
            pairs,
        });
    }
    (out, failures)
}

/// 走査する（円錐, 箱）の組: 片方だけが動き、担い手自身・取付の連鎖の上の部品でなく、通る領域が離れていないもの。
fn candidates(
    cones: &[(&ConeCarrier, Cone)],
    boxes: &[&InterferenceBox],
    placed: &[OrientedBox],
    joint: &SweptJoint,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (k, (c, cone)) in cones.iter().enumerate() {
        let moved_cone = joint.moves_part(&c.id);
        for (i, b) in boxes.iter().enumerate() {
            if b.id == c.id
                || joint.moves_part(&b.id) == moved_cone
                || on_mount_chain(&c.id, &c.mount_ancestors, &b.id, &b.mount_ancestors)
            {
                continue;
            }
            if let Some(cs) = cone_sphere(cone) {
                let far = if moved_cone {
                    orbit_disjoint(cs, joint.pivot, box_sphere(&placed[i]))
                } else {
                    orbit_disjoint(box_sphere(&placed[i]), joint.pivot, cs)
                };
                if far {
                    continue;
                }
            }
            out.push((k, i));
        }
    }
    out
}

/// 組ごとに、全角度を判定する。
fn evaluate(
    cones: &[(&ConeCarrier, Cone)],
    placed: &[OrientedBox],
    joint: &SweptJoint,
    angles: &[f64],
    candidates: &[(usize, usize)],
) -> Vec<ConePairSamples> {
    let mut out: Vec<ConePairSamples> = candidates
        .iter()
        .map(|&(cone, part)| ConePairSamples {
            cone,
            part,
            samples: Vec::with_capacity(angles.len()),
        })
        .collect();
    for &angle in angles {
        let motion = joint.motion(angle);
        for pair in &mut out {
            let (carrier, base) = &cones[pair.cone];
            let shape = &placed[pair.part];
            let (cone, shape) = if joint.moves_part(&carrier.id) {
                let moved = Cone::new(
                    motion.point(base.apex),
                    motion.rotation.rotate(base.axis),
                    base.half_angle,
                    base.range,
                );
                (moved, Some(*shape))
            } else {
                let (position, orientation) = motion.pose(shape.center, shape.orientation);
                let moved = OrientedBox {
                    center: position,
                    orientation: orientation.normalized(),
                    half_extent: shape.half_extent,
                };
                (Some(*base), Some(moved))
            };
            let hit = cone.zip(shape).and_then(|(cone, shape)| {
                let (c, r) = (shape.center, shape.half_extent.norm());
                if cone
                    .range
                    .is_some_and(|range| (c - cone.apex).norm() > range + r)
                {
                    return None;
                }
                contact(&cone, &shape)
            });
            pair.samples
                .push(hit.map(|h| (h.min_angle, h.min_distance)));
        }
    }
    out
}
