//! 相対の位置が 2 つ以上の関節で決まる箱の組を、関節を同時に動かして判定する（`structure.interference`）。
//!
//! 組ごとの関節の選び方・角度の組み合わせ・間引きは [`crate::structure::joint_pairs`]。ここは箱を置いて、書かれた姿勢の走査と
//! 同じ規則（[`super::scan::judge`]。許容差・縁の接触）で判定し、最も深い姿勢を選ぶだけ。取付の連鎖の組・同じ ID の組は除き、
//! 関節で届く領域が離れている組は飛ばす（重ならないことが確実なときだけなので、結果は変わらない）。

use super::obb::OrientedBox;
use super::scan::{Judged, judge};
use super::{InterferenceBox, on_mount_chain};
use crate::structure::joint_pairs::{JointPairCombination, JointPairs, Worst, apart};
use crate::structure::joint_range::SweptJoint;
use sat_astro::math::Vec3;
use sat_astro::math::joint::RigidMotion;

/// 関節を同時に動かすと重なる組（`a`・`b` は `boxes` の添字で `a < b`）と、最も深い姿勢（深さ・分離の向き）。
pub(super) struct CombinedPair {
    pub a: usize,
    pub b: usize,
    pub worst: Worst<(f64, Vec3)>,
}

/// 箱を包む球（中心・外接球の半径）。
fn sphere(b: &OrientedBox) -> (Vec3, f64) {
    (b.center, b.half_extent.norm())
}

/// 全組を調べる。
pub(super) fn combine(
    boxes: &[&InterferenceBox],
    joints: &[SweptJoint],
    tolerance: f64,
) -> (Vec<CombinedPair>, JointPairCombination) {
    let placed: Vec<OrientedBox> = boxes
        .iter()
        .map(|b| OrientedBox::from_size(b.position, b.orientation, b.size))
        .collect();
    let mut search = JointPairs::new(joints);
    let mut out = Vec::new();
    for a in 0..boxes.len() {
        for b in (a + 1)..boxes.len() {
            let (x, y) = (boxes[a], boxes[b]);
            if x.id == y.id || on_mount_chain(&x.id, &x.mount_ancestors, &y.id, &y.mount_ancestors)
            {
                continue;
            }
            let Some(chains) = search.chains(&x.id, &y.id) else {
                continue;
            };
            let reach = |k: usize, i: usize| search.reach(&chains[k], sphere(&placed[i]));
            if apart(reach(0, a), reach(1, b)) {
                continue;
            }
            let at = |i: usize| {
                let shape = placed[i];
                move |m: Option<&RigidMotion>| m.map_or(shape, |m| shape.moved(m))
            };
            let worst = search.worst(&chains, at(a), at(b), |p, q| {
                if apart(sphere(p), sphere(q)) {
                    return None;
                }
                match judge(p, q, tolerance) {
                    Judged::Overlap(s) => Some((s.depth(), (s.depth(), s.axis))),
                    Judged::Clear { .. } | Judged::Edge { .. } => None,
                }
            });
            out.extend(worst.map(|worst| CombinedPair { a, b, worst }));
        }
    }
    (out, search.into_summary())
}
