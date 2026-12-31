//! `structure.interference` の判定文。重なりは組ごとの警告で、承知済みは `ok`（理由つき）。関節の可動範囲の重なりも同じ規則
//! （書かれた姿勢で警告になるものは、範囲でも警告）。**どれも違反にはしない。**

use super::InterferencePair;
use super::range_report::{InterferenceRangePair, JointCombinedOverlap, JointRangeOverlap};
use super::scan::Scan;
use crate::spec::{Check, Verdict, quantity_text};
use crate::structure::acknowledged::note;
use crate::structure::joint_pairs::JointPairCombination;
use crate::structure::joint_range::{JointAngle, JointAngleInterval, JointRangeSweep};
use sat_astro::math::Vec3;
use sat_units::typed::{Angle, Dimensionless, Length, Qty};

/// 向きの成分の文（丸めた -0 は 0 にする）。
fn direction_text(axis: Vec3) -> String {
    let part = |v: f64| quantity_text::<Dimensionless>(if v.abs() < 1e-9 { 0.0 } else { v });
    format!("({}, {}, {})", part(axis.x), part(axis.y), part(axis.z))
}

/// 角度の区間の文（`-15.0° to 12.0°`。サンプルが 1 つなら `12.0°`）。
pub(crate) fn intervals_text(list: &[JointAngleInterval]) -> String {
    list.iter()
        .map(|i| {
            let (a, b) = (i.from_angle.value(), i.to_angle.value());
            if a == b {
                quantity_text::<Angle>(a)
            } else {
                format!(
                    "{} to {}",
                    quantity_text::<Angle>(a),
                    quantity_text::<Angle>(b)
                )
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 範囲の 1 関節ぶんの文。
fn range_text(r: &JointRangeOverlap) -> String {
    format!(
        "joint `{}` at {} (worst {} at {})",
        r.joint,
        intervals_text(&r.intervals),
        quantity_text::<Length>(r.worst_depth.value()),
        quantity_text::<Angle>(r.worst_angle.value())
    )
}

/// 関節の角度の並びの文（joint `A` at 30.0°, joint `B` at -10.0°）。
pub(crate) fn angles_text(list: &[JointAngle]) -> String {
    list.iter()
        .map(|a| {
            format!(
                "joint `{}` at {}",
                a.joint,
                quantity_text::<Angle>(a.angle.value())
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 関節を同時に動かした最悪の文。
fn combined_text(c: &JointCombinedOverlap) -> String {
    format!(
        "joints moved together (worst {} with {})",
        quantity_text::<Length>(c.worst_depth.value()),
        angles_text(&c.angles)
    )
}

/// 範囲の文の組（関節ごと、続けて同時に動かしたもの）。
fn ranges_text(p: &InterferenceRangePair) -> String {
    p.by_joint
        .iter()
        .map(range_text)
        .chain(p.joints_combined.iter().map(combined_text))
        .collect::<Vec<_>>()
        .join("; ")
}

/// 承知済みなら判定を `ok` にして、承知であることと理由を文の頭に残す。
fn verdict_and_head(reason: Option<&String>) -> (Verdict, String) {
    match reason {
        Some(reason) => (Verdict::Ok, note(reason)),
        None => (Verdict::Warning, String::new()),
    }
}

/// 範囲の限界の文（走査した関節の見落としの上限）。
fn limit_text(sweeps: &[JointRangeSweep], p: &InterferenceRangePair) -> String {
    let combined = p.joints_combined.iter().map(|_| {
        "the step of the joint combinations is in the check `joint_clearance_combined`".to_owned()
    });
    p.by_joint
        .iter()
        .filter_map(|r| sweeps.iter().find(|s| s.id == r.joint))
        .map(|s| {
            format!(
                "joint `{}` is sampled every {}, so intervals group consecutive overlap samples. A contact may fall between samples if it is shallower than the tolerance plus {} or the nearest samples are classified as edge contacts",
                s.id,
                quantity_text::<Angle>(s.angle_step.value()),
                quantity_text::<Length>(s.miss_margin.value())
            )
        })
        .chain(combined)
        .collect::<Vec<_>>()
        .join("; ")
}

/// 判定。重なりは組ごとの警告で、無ければ ok の 1 つ。関節を走査したときは、関節ごとの情報を足す。
pub(super) fn checks(
    scan: &Scan,
    joint_overlaps: &[InterferenceRangePair],
    (sweeps, combination): (&[JointRangeSweep], Option<&JointPairCombination>),
    parts: usize,
    tolerance: Qty<Length>,
) -> Vec<Check> {
    let mut out = overlap_checks(scan, joint_overlaps, sweeps, parts, tolerance);
    out.extend(sweep_checks(sweeps));
    out.extend(combination.map(|c| {
        Check::new(
            "joint_clearance_combined",
            "Interference with the joints combined",
            Verdict::Ok,
            c.text("box pairs"),
        )
    }));
    out
}

fn overlap_checks(
    scan: &Scan,
    joint_overlaps: &[InterferenceRangePair],
    sweeps: &[JointRangeSweep],
    parts: usize,
    tolerance: Qty<Length>,
) -> Vec<Check> {
    if scan.overlaps.is_empty() && joint_overlaps.iter().all(|p| p.at_written_pose) {
        return vec![clear_check(scan, !sweeps.is_empty(), parts, tolerance)];
    }
    let written = scan
        .overlaps
        .iter()
        .map(|p| written_check(p, joint_overlaps, sweeps, tolerance));
    let ranged = joint_overlaps
        .iter()
        .filter(|p| !p.at_written_pose)
        .map(|p| ranged_check(p, sweeps, tolerance));
    written.chain(ranged).collect()
}

/// 重なりが無いときの 1 つ（関節を走査したときは、範囲でも無かったことを足す）。
fn clear_check(scan: &Scan, swept: bool, parts: usize, tolerance: Qty<Length>) -> Check {
    let mut message = if parts < 2 {
        "Fewer than two parts have a size, so there is nothing to compare".to_owned()
    } else {
        format!(
            "No boxes overlap by more than the tolerance {} ({parts} parts, {} pairs judged, {} edge contacts listed separately; boxes are an approximation of the real shapes)",
            quantity_text::<Length>(tolerance.value()),
            scan.judged,
            scan.edge_contacts.len()
        )
    };
    if swept {
        message.push_str("; no pair was classified as overlapping at the joint sweep samples");
    }
    Check::new("interference", "Part interference", Verdict::Ok, message)
}

/// 書かれた姿勢で重なる組の警告（範囲で重なり方が変わるなら、その文を足す）。
fn written_check(
    p: &InterferencePair,
    joint_overlaps: &[InterferenceRangePair],
    sweeps: &[JointRangeSweep],
    tolerance: Qty<Length>,
) -> Check {
    let (verdict, head) = verdict_and_head(p.reason.as_ref());
    let range = joint_overlaps
        .iter()
        .find(|r| r.at_written_pose && (&r.first, &r.second) == (&p.first, &p.second))
        .map_or_else(String::new, |r| {
            format!(
                ". Over the joint range it overlaps at {}; {}",
                ranges_text(r),
                limit_text(sweeps, r)
            )
        });
    Check::new(
        &sat_checkkey::part_overlap(&p.first, &p.second),
        &format!("Boxes of {} and {} overlap", p.first, p.second),
        verdict,
        format!(
            "{head}Overlap {} (tolerance {}): moving {} by this amount along {} separates the boxes. Boxes are larger than the real shapes, so this may not be a real contact (box approximation){range}",
            quantity_text::<Length>(p.depth.value()),
            quantity_text::<Length>(tolerance.value()),
            p.second,
            direction_text(p.separation_axis)
        ),
    )
}

/// 書かれた姿勢では重なっていない組が、範囲で重なることの警告。
fn ranged_check(
    p: &InterferenceRangePair,
    sweeps: &[JointRangeSweep],
    tolerance: Qty<Length>,
) -> Check {
    let (verdict, head) = verdict_and_head(p.reason.as_ref());
    // 同時に動かした行があれば、それが最も深い
    let axis = p
        .joints_combined
        .as_ref()
        .map(|c| c.separation_axis)
        .or_else(|| p.by_joint.first().map(|r| r.separation_axis))
        .unwrap_or(Vec3::ZERO);
    Check::new(
        &sat_checkkey::part_overlap(&p.first, &p.second),
        &format!(
            "Boxes of {} and {} overlap over the joint range",
            p.first, p.second
        ),
        verdict,
        format!(
            "{head}Clear at the written pose, but over the joint range the boxes overlap beyond the tolerance {}: {}. At the worst angle, moving {} by the worst overlap along {} separates the boxes. {}. Boxes are larger than the real shapes, so this may not be a real contact (box approximation)",
            quantity_text::<Length>(tolerance.value()),
            ranges_text(p),
            p.second,
            direction_text(axis),
            limit_text(sweeps, p)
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
                "Interference over the joint range",
                Verdict::Ok,
                format!(
                    "Joint `{}` swept from {} to {} in {} samples (step {}), {} box pairs compared. Moving boxes are turned with the joint; a contact may fall between samples if it is shallower than the tolerance plus {} or the nearest samples are classified as edge contacts (the farthest moved point is {} from the axis)",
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
