//! 関節の可動範囲にわたる干渉の走査（`structure.interference`）。
//!
//! 書かれた姿勢の結果（[`super::scan`]）はそのままで、それに加えて、関節ごとに、その関節が動かす箱（[`SweptJoint::moves`]）を
//! 可動範囲の格子（[`super::super::joint_range`]。質量特性の走査と同じ格子）の各角度へ `RigidMotion` で動かし、動かない箱との組を
//! 同じ規則（[`super::scan::judge`]。許容差・縁の接触）で判定する。関節 1 つずつ、ほかの関節は書かれた姿勢のまま
//! （組み合わせた極値は探さない）。縁の接触は干渉として記録しないため、幾何の刻みの余裕だけでは
//! サンプルの間の干渉を見つける保証にはならない。**どちらも同じ関節に動かされる組は、相対の位置が変わらないので走査しない**。
//!
//! 計算を減らす 2 段の枝刈り（どちらも、重ならないことが確実なときだけ飛ばすので、結果は変わらない）:
//! 1. 関節ごとに、動く箱が支点のまわりに回って通る領域（支点を中心に、箱を包む球の遠い端までの球）に入らない箱との組は、全角度を飛ばす。
//! 2. 角度ごとに、2 つの箱を包む球が離れている組は、箱の判定を飛ばす。

use super::obb::OrientedBox;
use super::scan::{Judged, judge};
use super::{InterferenceBox, on_mount_chain};
use crate::spec::AnalysisError;
use crate::structure::joint_range::{JointRangeSweep, SweptJoint, orbit_disjoint};
use sat_astro::math::Vec3;

/// 角度ごとの判定: 干渉なら `(深さ, 分離の向き)`。
pub(super) type Sample = Option<(f64, Vec3)>;

/// 関節 1 つで走査した組 1 つ（`a`・`b` は `boxes` の添字で `a < b`）。
pub(super) struct PairSamples {
    pub a: usize,
    pub b: usize,
    pub samples: Vec<Sample>,
}

/// 関節 1 つの走査の結果。
pub(super) struct JointPairs {
    pub sweep: JointRangeSweep,
    pub angles: Vec<f64>,
    pub pairs: Vec<PairSamples>,
}

/// 箱を包む球（中心・外接球の半径）。
fn sphere(b: &OrientedBox) -> (Vec3, f64) {
    (b.center, b.half_extent.norm())
}

/// 全関節を走査する。走査する物（動かす箱を持つ関節）が無い関節は返さない。
pub(super) fn sweep_joints(
    boxes: &[&InterferenceBox],
    joints: &[SweptJoint],
    tolerance: f64,
) -> Result<Vec<JointPairs>, AnalysisError> {
    let placed: Vec<OrientedBox> = boxes
        .iter()
        .map(|b| OrientedBox::from_size(b.position, b.orientation, b.size))
        .collect();
    let mut out = Vec::new();
    for joint in joints {
        let moved: Vec<bool> = boxes.iter().map(|b| joint.moves_part(&b.id)).collect();
        if !moved.iter().any(|m| *m) {
            continue;
        }
        let Some(samples) = joint.samples()? else {
            continue;
        };
        let candidates = candidate_pairs(boxes, &placed, &moved, joint);
        let spheres: Vec<(Vec3, f64)> = (0..boxes.len())
            .filter(|&i| moved[i])
            .map(|i| sphere(&placed[i]))
            .collect();
        let sweep = JointRangeSweep::new(joint, &samples, candidates.len(), joint.reach(&spheres));
        let pairs = evaluate(
            boxes,
            &placed,
            joint,
            &samples.angles,
            &candidates,
            tolerance,
        );
        out.push(JointPairs {
            sweep,
            angles: samples.angles,
            pairs,
        });
    }
    Ok(out)
}

/// 走査する組（片方だけが動く組。取付の連鎖の上の組・同じ ID の組は書かれた姿勢の走査と同じく除く）で、
/// 動く箱の通る領域に入らないものを除いたもの。
fn candidate_pairs(
    boxes: &[&InterferenceBox],
    placed: &[OrientedBox],
    moved: &[bool],
    joint: &SweptJoint,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for i in 0..boxes.len() {
        for j in (i + 1)..boxes.len() {
            if moved[i] == moved[j] || boxes[i].id == boxes[j].id {
                continue;
            }
            let (a, b) = (boxes[i], boxes[j]);
            if on_mount_chain(&a.id, &a.mount_ancestors, &b.id, &b.mount_ancestors) {
                continue;
            }
            let (m, f) = if moved[i] { (i, j) } else { (j, i) };
            if orbit_disjoint(sphere(&placed[m]), joint.pivot, sphere(&placed[f])) {
                continue;
            }
            out.push((i, j));
        }
    }
    out
}

/// 組ごとに、全角度を判定する。
fn evaluate(
    boxes: &[&InterferenceBox],
    placed: &[OrientedBox],
    joint: &SweptJoint,
    angles: &[f64],
    candidates: &[(usize, usize)],
    tolerance: f64,
) -> Vec<PairSamples> {
    let mut out: Vec<PairSamples> = candidates
        .iter()
        .map(|&(a, b)| PairSamples {
            a,
            b,
            samples: Vec::with_capacity(angles.len()),
        })
        .collect();
    for &angle in angles {
        let motion = joint.motion(angle);
        // 動く箱はこの角度へ 1 回だけ動かす
        let at: Vec<OrientedBox> = boxes
            .iter()
            .zip(placed)
            .map(|(b, p)| {
                if joint.moves_part(&b.id) {
                    let (position, orientation) = motion.pose(p.center, p.orientation);
                    OrientedBox {
                        center: position,
                        orientation: orientation.normalized(),
                        half_extent: p.half_extent,
                    }
                } else {
                    *p
                }
            })
            .collect();
        for pair in &mut out {
            let (pa, pb) = (&at[pair.a], &at[pair.b]);
            let (sa, sb) = (sphere(pa), sphere(pb));
            let near = (sa.0 - sb.0).norm() <= sa.1 + sb.1;
            pair.samples.push(if near {
                match judge(pa, pb, tolerance) {
                    Judged::Overlap(s) => Some((s.depth(), s.axis)),
                    Judged::Clear { .. } | Judged::Edge { .. } => None,
                }
            } else {
                None
            });
        }
    }
    out
}
