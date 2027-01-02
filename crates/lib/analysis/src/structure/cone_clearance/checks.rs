//! `structure.cone_clearance` の判定文。円錐に入る部品は（担い手, 部品）ごとの警告で、承知済みは `ok`（理由つき）。
//! 関節の可動範囲で入る部品も同じ規則（書かれた姿勢で警告になるものは、範囲でも警告）。**どれも違反にはしない。**

use super::range_report::{ConeRangeObstruction, JointCombinedObstruction, JointRangeObstruction};
use super::{ConeKind, ConeReport};
use crate::spec::{Check, Verdict, quantity_text};
use crate::structure::acknowledged::note;
use crate::structure::interference::checks::{angles_text, intervals_text};
use crate::structure::joint_pairs::JointPairCombination;
use crate::structure::joint_range::{JointRangeSweep, UnsweptJoint};
use sat_units::typed::{Angle, Length, Qty};

impl ConeKind {
    /// 判定文の名前（小文字、先頭を大文字にしたもの）。
    pub(super) fn text(self) -> (&'static str, &'static str) {
        match self {
            Self::Plume => ("plume", "Plume"),
            Self::FieldOfView => ("field of view", "Field of view"),
            Self::Beam => ("antenna beam", "Antenna beam"),
        }
    }
}

/// 判定。円錐に入る部品は（担い手, 部品）ごとの警告で、無ければ ok の 1 つ。関節を走査したときは、関節ごとの情報を足す。
/// 走査できなかった関節は、関節ごとの警告に加え、要約でも「確かめていない」と述べる（要約の `ok` を完了の印にしない）。
pub(super) fn checks(
    cones: &[ConeReport],
    skipped: usize,
    parts: usize,
    range: Qty<Length>,
    (joint_obstructions, sweeps, unswept): (
        &[ConeRangeObstruction],
        &[JointRangeSweep],
        &[UnsweptJoint],
    ),
    combination: Option<&JointPairCombination>,
) -> Vec<Check> {
    let mut out = obstruction_list(
        cones,
        skipped,
        parts,
        range,
        (joint_obstructions, sweeps, unswept),
    );
    out.extend(sweep_checks(sweeps));
    out.extend(combination.map(|c| {
        Check::new(
            "joint_clearance_combined",
            "Cone clearance with the joints combined",
            Verdict::Ok,
            c.text("cone and box pairs"),
        )
    }));
    out.extend(unswept.iter().map(unswept_check));
    out
}

/// 走査できなかった関節 1 つの警告（その関節では書かれた姿勢の結果だけ）。
fn unswept_check(u: &UnsweptJoint) -> Check {
    Check::new(
        "joint_clearance",
        "Cone clearance over the joint range",
        Verdict::Warning,
        format!(
            "Joint `{}` was not swept ({}); only the written pose is judged for it",
            u.id, u.reason
        ),
    )
}

/// 走査できなかった関節の名前（要約の文用）。
fn unswept_names(unswept: &[UnsweptJoint]) -> String {
    unswept
        .iter()
        .map(|u| format!("`{}`", u.id))
        .collect::<Vec<_>>()
        .join(", ")
}

fn obstruction_list(
    cones: &[ConeReport],
    skipped: usize,
    parts: usize,
    range: Qty<Length>,
    (joint_obstructions, sweeps, unswept): (
        &[ConeRangeObstruction],
        &[JointRangeSweep],
        &[UnsweptJoint],
    ),
) -> Vec<Check> {
    let warnings: Vec<Check> = cones
        .iter()
        .flat_map(|c| obstruction_checks(c, joint_obstructions, sweeps))
        .fold(Vec::new(), merge_same_pair);
    if !warnings.is_empty() {
        return warnings;
    }
    let mut message = if cones.is_empty() {
        format!(
            "No plume, field of view or antenna beam could be judged ({skipped} carriers skipped, see the list)"
        )
    } else {
        format!(
            "No part box lies inside the {} cones judged (range {}, {parts} parts with a box, {skipped} carriers skipped; boxes are an approximation of the real shapes)",
            cones.len(),
            quantity_text::<Length>(range.value())
        )
    };
    if !sweeps.is_empty() && !cones.is_empty() {
        message.push_str(if unswept.is_empty() {
            "; the joint ranges were swept too and no part enters a cone there either"
        } else {
            "; the joint ranges that were swept show no part entering a cone either"
        });
    }
    if !unswept.is_empty() {
        message.push_str(&format!(
            "; the ranges of joint {} were NOT swept (see `unswept_joints`), so a part that enters a cone only there is not ruled out",
            unswept_names(unswept)
        ));
    }
    // 担い手があるのにすべて飛ばされ、何も判定していないときと、走査できなかった関節があるときは「問題なし」と読ませない
    let verdict = if (cones.is_empty() && skipped > 0) || !unswept.is_empty() {
        Verdict::Warning
    } else {
        Verdict::Ok
    };
    vec![Check::new(
        "cone_clearance",
        "Plume and field-of-view clearance",
        verdict,
        message,
    )]
}

/// 同じ（担い手, 部品）の検査は 1 件にまとめる（ノズルごとの円錐が同じ部品に当たったとき。承知は組ごとなので判定は同じ）。
fn merge_same_pair(mut out: Vec<Check>, next: Check) -> Vec<Check> {
    match out.iter_mut().find(|c| c.key == next.key) {
        Some(same) => same.message = format!("{}. Also: {}", same.message, next.message),
        None => out.push(next),
    }
    out
}

/// 文に書く担い手の名前（ノズルの円錐なら、どのノズルかを添える）。
fn carrier_text(c: &ConeReport) -> String {
    match &c.nozzle {
        Some(nozzle) => format!("{} (nozzle `{nozzle}`)", c.id),
        None => c.id.clone(),
    }
}

/// 範囲の 1 関節ぶんの文。
fn range_text(r: &JointRangeObstruction) -> String {
    format!(
        "joint `{}` at {} (nearest to the axis {} at {}, {} from the apex)",
        r.joint,
        intervals_text(&r.intervals),
        quantity_text::<Angle>(r.worst_min_angle.value()),
        quantity_text::<Angle>(r.worst_angle.value()),
        quantity_text::<Length>(r.worst_min_distance.value())
    )
}

/// 関節を同時に動かした最悪の文。
fn combined_text(c: &JointCombinedObstruction) -> String {
    format!(
        "joints moved together (nearest to the axis {} with {}, {} from the apex)",
        quantity_text::<Angle>(c.worst_min_angle.value()),
        angles_text(&c.angles),
        quantity_text::<Length>(c.worst_min_distance.value())
    )
}

fn ranges_text(o: &ConeRangeObstruction) -> String {
    o.by_joint
        .iter()
        .map(range_text)
        .chain(o.joints_combined.iter().map(combined_text))
        .collect::<Vec<_>>()
        .join("; ")
}

/// 範囲の限界の文（走査した関節の見落としの上限）。
fn limit_text(sweeps: &[JointRangeSweep], o: &ConeRangeObstruction) -> String {
    let combined = o.joints_combined.iter().map(|_| {
        "the step of the joint combinations is in the check `joint_clearance_combined`".to_owned()
    });
    o.by_joint
        .iter()
        .filter_map(|r| sweeps.iter().find(|s| s.id == r.joint))
        .map(|s| {
            format!(
                "joint `{}` is sampled every {}, so interval ends are known to within one step and an intrusion shallower than {} may fall between samples",
                s.id,
                quantity_text::<Angle>(s.angle_step.value()),
                quantity_text::<Length>(s.miss_margin.value())
            )
        })
        .chain(combined)
        .collect::<Vec<_>>()
        .join("; ")
}

/// 円錐 1 つの警告（入る部品ごと。書かれた姿勢の行と、範囲だけの行）。
fn obstruction_checks(
    c: &ConeReport,
    joint_obstructions: &[ConeRangeObstruction],
    sweeps: &[JointRangeSweep],
) -> Vec<Check> {
    let mine = || joint_obstructions.iter().filter(|r| r.is_of(c));
    let written = c.obstructions.iter().map(|o| {
        // 承知済みは判定を `ok` にして、承知であることと理由を文の頭に残す
        let (verdict, head) = match &o.reason {
            Some(reason) => (Verdict::Ok, note(reason)),
            None => (Verdict::Warning, String::new()),
        };
        let range_note = mine()
            .find(|r| r.at_written_pose && r.part == o.part)
            .map_or_else(String::new, |r| {
                format!(
                    ". Over the joint range it is inside the cone at {}; {}",
                    ranges_text(r),
                    limit_text(sweeps, r)
                )
            });
        Check::new(
            &sat_checkkey::cone_obstruction(&c.id, &o.part),
            &format!("{} of {} reaches {}", c.kind.text().1, c.id, o.part),
            verdict,
            format!(
                "{head}The box of {} lies inside the {} cone of {} (half angle {}, range {}): {} from the axis at the nearest, {} from the apex at the nearest. Boxes are larger than the real shapes, so the real part may not be in the cone (box approximation){range_note}",
                o.part,
                c.kind.text().0,
                carrier_text(c),
                quantity_text::<Angle>(c.half_angle.value()),
                quantity_text::<Length>(c.range.value()),
                quantity_text::<Angle>(o.min_angle.value()),
                quantity_text::<Length>(o.min_distance.value())
            ),
        )
    });
    let ranged = mine()
        .filter(|r| !r.at_written_pose)
        .map(|o| range_check(c, o, sweeps));
    written.chain(ranged).collect()
}

/// 書かれた姿勢では入っていない部品が、範囲で円錐に入ることの警告。
fn range_check(c: &ConeReport, o: &ConeRangeObstruction, sweeps: &[JointRangeSweep]) -> Check {
    let (verdict, head) = match &o.reason {
        Some(reason) => (Verdict::Ok, note(reason)),
        None => (Verdict::Warning, String::new()),
    };
    Check::new(
        &sat_checkkey::cone_obstruction(&c.id, &o.part),
        &format!(
            "{} of {} reaches {} over the joint range",
            c.kind.text().1,
            c.id,
            o.part
        ),
        verdict,
        format!(
            "{head}Outside the {} cone of {} (half angle {}, range {}) at the written pose, but over the joint range the box of {} lies inside it: {}. {}. Boxes are larger than the real shapes, so the real part may not be in the cone (box approximation)",
            c.kind.text().0,
            carrier_text(c),
            quantity_text::<Angle>(c.half_angle.value()),
            quantity_text::<Length>(c.range.value()),
            o.part,
            ranges_text(o),
            limit_text(sweeps, o)
        ),
    )
}

/// 走査した関節ごとの情報。
fn sweep_checks(sweeps: &[JointRangeSweep]) -> Vec<Check> {
    sweeps
        .iter()
        .map(|s| {
            Check::new(
                "joint_clearance",
                "Cone clearance over the joint range",
                Verdict::Ok,
                format!(
                    "Joint `{}` swept from {} to {} in {} samples (step {}), {} cone and box pairs compared. Moving cones and boxes are turned with the joint; an intrusion that exists only between two samples is missed unless it is deeper than {} (the farthest moved point is {} from the axis)",
                    s.id,
                    quantity_text::<Angle>(s.travel_min.value()),
                    quantity_text::<Angle>(s.travel_max.value()),
                    s.samples,
                    quantity_text::<Angle>(s.angle_step.value()),
                    s.items_swept,
                    quantity_text::<Length>(s.miss_margin.value()),
                    quantity_text::<Length>(s.reach.value()),
                ),
            )
        })
        .collect()
}
