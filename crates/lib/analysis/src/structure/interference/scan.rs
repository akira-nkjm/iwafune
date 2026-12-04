//! 全組の走査（`structure.interference`）。取付の連鎖・同じ ID を除いた組ごとに、重なり・縁の接触・離れている組へ振り分ける。

use super::edge_contact::{EdgeContact, classify};
use super::obb::{OrientedBox, Separation, separation};
use super::{InterferenceBox, InterferenceClearance, InterferencePair, on_mount_chain};
use crate::structure::acknowledged::{Acknowledgement, find};
use sat_units::typed::{Length, Qty};

/// 全組の走査の結果。
pub(super) struct Scan {
    pub judged: usize,
    pub related: usize,
    pub overlaps: Vec<InterferencePair>,
    pub edge_contacts: Vec<EdgeContact>,
    pub clearance: Option<InterferenceClearance>,
}

/// 取付の連鎖の上にある（片方がもう片方の祖先の）組か。
fn in_mount_chain(a: &InterferenceBox, b: &InterferenceBox) -> bool {
    on_mount_chain(&a.id, &a.mount_ancestors, &b.id, &b.mount_ancestors)
}

/// 箱の組 1 つの判定（許容差以下の重なりは離れている・接している扱い）。**組の振り分けの規則はここだけ**
/// （書かれた姿勢の走査と、関節の可動範囲の走査 [`super::swept`] が共有する）。
pub(super) enum Judged {
    /// 許容差以下の重なり（隙間 `gap` ≥ 0。接していれば 0）
    Clear { gap: f64 },
    /// 縁に沿った薄い切れ端だけの重なり
    Edge { depth: f64, thickness: f64 },
    /// 干渉（深さ・分離の向き）
    Overlap(Separation),
}

/// 箱の組を振り分ける。
pub(super) fn judge(pa: &OrientedBox, pb: &OrientedBox, tolerance: f64) -> Judged {
    let s = separation(pa, pb);
    if s.depth() <= tolerance {
        return Judged::Clear {
            gap: s.distance.max(0.0),
        };
    }
    match classify(pa, pb, tolerance) {
        Some(basis) => Judged::Edge {
            depth: s.depth(),
            thickness: basis.thickness,
        },
        None => Judged::Overlap(s),
    }
}

/// 全組を調べる（組の順は ID の昇順で固定。軸は `a` から `b` へ）。
pub(super) fn scan_pairs(
    boxes: &[&InterferenceBox],
    tolerance: f64,
    acknowledged: &[Acknowledgement],
) -> Scan {
    let placed: Vec<OrientedBox> = boxes
        .iter()
        .map(|b| OrientedBox::from_size(b.position, b.orientation, b.size))
        .collect();
    let mut scan = Scan {
        judged: 0,
        related: 0,
        overlaps: Vec::new(),
        edge_contacts: Vec::new(),
        clearance: None,
    };
    for i in 0..boxes.len() {
        for j in (i + 1)..boxes.len() {
            let (a, b) = (boxes[i], boxes[j]);
            // 同じ ID の箱は同じ部品として比べない
            if a.id == b.id {
                continue;
            }
            if in_mount_chain(a, b) {
                scan.related += 1;
                continue;
            }
            scan.judged += 1;
            scan.record(((a, &placed[i]), (b, &placed[j])), tolerance, acknowledged);
        }
    }
    scan.overlaps.sort_by(|x, y| {
        by_depth(
            x.depth,
            y.depth,
            (&x.first, &x.second),
            (&y.first, &y.second),
        )
    });
    scan.edge_contacts.sort_by(|x, y| {
        by_depth(
            x.depth,
            y.depth,
            (&x.first, &x.second),
            (&y.first, &y.second),
        )
    });
    scan
}

/// 深い順、同じ深さなら組の ID の昇順。
fn by_depth(
    x: Qty<Length>,
    y: Qty<Length>,
    xs: (&String, &String),
    ys: (&String, &String),
) -> std::cmp::Ordering {
    y.value().total_cmp(&x.value()).then_with(|| xs.cmp(&ys))
}

impl Scan {
    /// 判定する組 1 つを、重なり・縁の接触・離れている組のどれかに振り分ける。
    fn record(
        &mut self,
        ((a, pa), (b, pb)): (
            (&InterferenceBox, &OrientedBox),
            (&InterferenceBox, &OrientedBox),
        ),
        tolerance: f64,
        acknowledged: &[Acknowledgement],
    ) {
        let s = match judge(pa, pb, tolerance) {
            Judged::Clear { gap } => {
                if self.clearance.as_ref().is_none_or(|c| gap < c.gap.value()) {
                    self.clearance = Some(InterferenceClearance {
                        first: a.id.clone(),
                        second: b.id.clone(),
                        gap: Qty::from_raw(gap),
                    });
                }
                return;
            }
            // 縁に沿った薄い切れ端だけの重なりは、干渉にせず縁の接触として別に残す
            Judged::Edge { depth, thickness } => {
                self.edge_contacts.push(EdgeContact {
                    first: a.id.clone(),
                    second: b.id.clone(),
                    depth: Qty::from_raw(depth),
                    thickness: Qty::from_raw(thickness),
                });
                return;
            }
            Judged::Overlap(s) => s,
        };
        let ack = find(acknowledged, &a.id, &b.id, false);
        self.overlaps.push(InterferencePair {
            first: a.id.clone(),
            second: b.id.clone(),
            depth: Qty::from_raw(s.depth()),
            separation_axis: s.axis,
            acknowledged: ack.is_some(),
            reason: ack.map(|a| a.reason.clone()),
            acknowledged_configuration: ack.and_then(|a| a.configuration.clone()),
        });
    }
}
