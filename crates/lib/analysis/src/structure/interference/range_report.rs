//! 関節の可動範囲の走査の結果（[`super::swept`]）を、出力の行にまとめる（`structure.interference`）。
//!
//! 範囲の結果は出力の `joint_overlaps` だけに置く（`overlaps` の行は変えない）:
//! - 書かれた姿勢では重なっていない組が、範囲のどこかで重なれば、行にする（`at_written_pose` は偽）。
//! - 書かれた姿勢で重なっている組（`overlaps` に行がある）は、範囲で重なり方が変わる（重ならない角度がある、または
//!   最大の深さが書かれた姿勢と違う）ときだけ、同じ組の行にする（`at_written_pose` は真。判定文は既存の行に範囲を足す）。
//! - 承知済みの組は範囲でも承知済み（承知は組ごと）。
//!
//! - 関節を同時に動かした結果（[`super::combined`]）は、書かれた姿勢と関節ごとの走査のどれよりも深いときだけ、同じ組の行の
//!   `joints_combined` に足す（行が無ければ作る）。
//!
//! 範囲の情報を `overlaps` の行の欄にしないのは、表の欄の記録（出力の `table_columns`）が行の省略した欄も数えるので、
//! 関節の無い設計の出力が変わってしまうため。

use super::InterferenceBox;
use super::combined::CombinedPair;
use super::scan::Scan;
use super::swept::{JointPairs, PairSamples};
use crate::structure::acknowledged::{Acknowledgement, find};
use crate::structure::joint_range::{JointAngle, JointAngleInterval, intervals};
use sat_astro::math::Vec3;
use sat_units::typed::{Angle, Length, Qty};
use serde::{Deserialize, Serialize};

/// 深さが同じとみなす幅 [m]（丸め誤差。書かれた姿勢の深さとの比較）。
const SAME_DEPTH: f64 = 1e-9;

/// 関節 1 つの範囲で、ある組が重なる角度と、最悪の値。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointRangeOverlap {
    /// 動かす関節を持つ部品の ID
    pub joint: String,
    /// 重なるサンプルの角度の区間（走査した角度の端。真の端は刻み 1 つ分だけ外側へ広がりうる）
    pub intervals: Vec<JointAngleInterval>,
    /// 範囲のサンプルのうち最大の重なりの深さ
    pub worst_depth: Qty<Length>,
    /// そのときの関節の角度
    pub worst_angle: Qty<Angle>,
    /// そのときの分離の向き（機体座標系の単位ベクトル。`first` から `second` へ）
    pub separation_axis: Vec3,
}

/// 関節を同時に動かしたときの、最も深い重なり。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointCombinedOverlap {
    /// そのときの関節の角度（組の相対の位置を変える関節）
    pub angles: Vec<JointAngle>,
    pub worst_depth: Qty<Length>,
    /// そのときの分離の向き（機体座標系の単位ベクトル。`first` から `second` へ）
    pub separation_axis: Vec3,
}

/// 書かれた姿勢では重なっていないが、関節の可動範囲のどこかで重なる組。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InterferenceRangePair {
    /// 組の 2 つの部品（ID の昇順）
    pub first: String,
    pub second: String,
    /// 書かれた姿勢でも重なっている組か（そのときの行は `overlaps` にあり、ここは範囲で変わる様子を足す）
    pub at_written_pose: bool,
    /// 関節ごとの、重なる角度と最悪の値（最悪の深い順。関節を同時に動かしたときだけ重なる組では空）
    pub by_joint: Vec<JointRangeOverlap>,
    /// 関節を同時に動かすと、書かれた姿勢や関節 1 つのどれよりも深く重なるときの、最も深い姿勢
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub joints_combined: Option<JointCombinedOverlap>,
    /// 設計者が承知済みとした組か（承知は組ごとで、範囲でも効く）
    #[serde(default)]
    pub acknowledged: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub acknowledged_configuration: Option<String>,
}

impl InterferenceRangePair {
    /// 最悪の深さ（関節をまたいで最大。同時に動かしたものも含む）。
    pub fn worst_depth(&self) -> f64 {
        let combined = self.joints_combined.as_ref().map(|c| c.worst_depth.value());
        self.by_joint
            .iter()
            .map(|r| r.worst_depth.value())
            .chain(combined)
            .fold(0.0, f64::max)
    }
}

/// 組の標本から関節 1 つの行を作る（重なるサンプルが無ければ `None`）。
fn overlap_of(joint: &str, angles: &[f64], p: &PairSamples) -> Option<JointRangeOverlap> {
    let hit: Vec<bool> = p.samples.iter().map(Option::is_some).collect();
    let mut worst: Option<(f64, f64, Vec3)> = None;
    for (angle, s) in angles.iter().zip(&p.samples) {
        if let Some((depth, axis)) = s
            && worst.is_none_or(|w| *depth > w.0)
        {
            worst = Some((*depth, *angle, *axis));
        }
    }
    let (depth, angle, axis) = worst?;
    Some(JointRangeOverlap {
        joint: joint.to_owned(),
        intervals: intervals(angles, &hit),
        worst_depth: Qty::from_raw(depth),
        worst_angle: Qty::from_raw(angle),
        separation_axis: axis,
    })
}

/// 書かれた姿勢での組の重なりの深さ（重なっていなければ `None`）。
fn written_depth(scan: &Scan, a: &str, b: &str) -> Option<f64> {
    scan.overlaps
        .iter()
        .find(|o| (o.first.as_str(), o.second.as_str()) == (a, b))
        .map(|o| o.depth.value())
}

/// 範囲の値がまだ無い行。
fn empty_row(
    a: &str,
    b: &str,
    at_written_pose: bool,
    acknowledged: &[Acknowledgement],
) -> InterferenceRangePair {
    let ack = find(acknowledged, a, b, false);
    InterferenceRangePair {
        first: a.to_owned(),
        second: b.to_owned(),
        at_written_pose,
        by_joint: Vec::new(),
        joints_combined: None,
        acknowledged: ack.is_some(),
        reason: ack.map(|x| x.reason.clone()),
        acknowledged_configuration: ack.and_then(|x| x.configuration.clone()),
    }
}

/// 範囲の結果を組ごとの行にまとめる（`boxes` は走査と同じ並び。`scan` は書かれた姿勢の結果で、変えない）。
pub(super) fn merge(
    scan: &Scan,
    boxes: &[&InterferenceBox],
    (swept, combined): (&[JointPairs], &[CombinedPair]),
    acknowledged: &[Acknowledgement],
) -> Vec<InterferenceRangePair> {
    let mut fresh: Vec<InterferenceRangePair> = Vec::new();
    for joint in swept {
        for p in &joint.pairs {
            let (a, b) = (&boxes[p.a].id, &boxes[p.b].id);
            let Some(row) = overlap_of(&joint.sweep.id, &joint.angles, p) else {
                continue;
            };
            let written = written_depth(scan, a, b);
            // 書かれた姿勢で重なる組は、範囲で重なり方が変わるときだけ
            if let Some(depth) = written
                && !p
                    .samples
                    .iter()
                    .any(|s| s.is_none_or(|(d, _)| (d - depth).abs() > SAME_DEPTH))
            {
                continue;
            }
            if let Some(f) = fresh.iter_mut().find(|f| (&f.first, &f.second) == (a, b)) {
                f.by_joint.push(row);
                continue;
            }
            let mut new = empty_row(a, b, written.is_some(), acknowledged);
            new.by_joint.push(row);
            fresh.push(new);
        }
    }
    for c in combined {
        let (a, b) = (&boxes[c.a].id, &boxes[c.b].id);
        let (depth, axis) = c.worst.value;
        let at = fresh.iter().position(|f| (&f.first, &f.second) == (a, b));
        let written = written_depth(scan, a, b);
        let known = at
            .map_or(0.0, |i| fresh[i].worst_depth())
            .max(written.unwrap_or(0.0));
        if depth <= known + SAME_DEPTH {
            continue;
        }
        let row = JointCombinedOverlap {
            angles: c.worst.angles.clone(),
            worst_depth: Qty::from_raw(depth),
            separation_axis: axis,
        };
        let at = at.unwrap_or_else(|| {
            fresh.push(empty_row(a, b, written.is_some(), acknowledged));
            fresh.len() - 1
        });
        fresh[at].joints_combined = Some(row);
    }
    for f in &mut fresh {
        f.by_joint
            .sort_by(|x, y| y.worst_depth.value().total_cmp(&x.worst_depth.value()));
    }
    fresh.sort_by(|x, y| {
        y.worst_depth()
            .total_cmp(&x.worst_depth())
            .then_with(|| (&x.first, &x.second).cmp(&(&y.first, &y.second)))
    });
    fresh
}
