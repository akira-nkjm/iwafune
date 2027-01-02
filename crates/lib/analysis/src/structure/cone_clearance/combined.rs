//! 相対の位置が 2 つ以上の関節で決まる（円錐, 箱）の組を、関節を同時に動かして判定する（`structure.cone_clearance`）。
//!
//! 組ごとの関節の選び方・角度の組み合わせ・間引きは [`crate::structure::joint_pairs`]。ここは円錐と箱を置いて、書かれた姿勢と
//! 同じ規則（[`super::cone::contact`]、取付の連鎖の除外は [`super::mount`]）で判定し、軸に最も近く入る姿勢を選ぶだけ。

use super::cone::{Cone, contact};
use super::swept::{box_sphere, cone_sphere};
use super::{ConeCarrier, mount};
use crate::structure::interference::InterferenceBox;
use crate::structure::interference::obb::OrientedBox;
use crate::structure::joint_pairs::{JointPairCombination, JointPairs, Worst, apart};
use crate::structure::joint_range::SweptJoint;
use sat_astro::math::joint::RigidMotion;

/// 関節を同時に動かすと円錐に入る組（`cone` は判定した円錐、`part` は箱の並びの添字）と、軸に最も近い姿勢
/// （最小の角度・頂点からの最短距離）。
pub(super) struct CombinedCone {
    pub cone: usize,
    pub part: usize,
    pub worst: Worst<(f64, f64)>,
}

/// 全組を調べる。`cones` は判定した円錐（担い手と円錐）、`boxes`・`placed` は使える箱（同じ並び）。
pub(super) fn combine(
    cones: &[(&ConeCarrier, Cone)],
    boxes: &[&InterferenceBox],
    placed: &[OrientedBox],
    joints: &[SweptJoint],
) -> (Vec<CombinedCone>, JointPairCombination) {
    let mut search = JointPairs::new(joints);
    let mut out = Vec::new();
    for (k, (carrier, cone)) in cones.iter().enumerate() {
        for (i, b) in boxes.iter().enumerate() {
            if b.id == carrier.id || mount::always_skips(carrier, b) {
                continue;
            }
            let Some(chains) = search.chains(&carrier.id, &b.id) else {
                continue;
            };
            let far = cone_sphere(cone).is_some_and(|ball| {
                apart(
                    search.reach(&chains[0], ball),
                    search.reach(&chains[1], box_sphere(&placed[i])),
                )
            });
            if far {
                continue;
            }
            let worst = search.worst(
                &chains,
                |m: Option<&RigidMotion>| m.map_or(Some(*cone), |m| cone.moved(m)),
                |m: Option<&RigidMotion>| m.map_or(placed[i], |m| placed[i].moved(m)),
                |cone, shape| {
                    let cone = cone.as_ref()?;
                    if cone_sphere(cone).is_some_and(|ball| apart(ball, box_sphere(shape)))
                        || mount::skips(carrier, cone, b, shape)
                    {
                        return None;
                    }
                    let hit = contact(cone, shape)?;
                    Some((-hit.min_angle, (hit.min_angle, hit.min_distance)))
                },
            );
            out.extend(worst.map(|worst| CombinedCone {
                cone: k,
                part: i,
                worst,
            }));
        }
    }
    (out, search.into_summary())
}
