//! 関節の可動範囲の走査（[`super::swept`]）の結果を、円錐ごとの行にまとめる（`structure.cone_clearance`）。
//!
//! 範囲の結果は出力の `joint_obstructions` だけに置く（各円錐の `obstructions` の行は変えない）:
//! - 書かれた姿勢では円錐に入っていない部品が、範囲のどこかで入れば、行にする（`at_written_pose` は偽）。
//! - 書かれた姿勢で円錐に入っている部品は、範囲で入り方が変わる（入らない角度がある、または最悪の値が書かれた姿勢と違う）
//!   ときだけ、同じ（担い手, 部品）の行にする（`at_written_pose` は真。判定文は既存の行に範囲を足す）。
//! - 承知済みの（担い手, 部品）は範囲でも承知済み（承知は組ごと）。
//!
//! - 関節を同時に動かした結果（[`super::combined`]）は、書かれた姿勢と関節ごとの走査のどれよりも軸に近いときだけ、同じ
//!   （担い手, 部品）の行の `joints_combined` に足す（行が無ければ作る）。
//!
//! 範囲の情報を `cones` や `obstructions` の行の欄にしないのは、表の欄の記録（出力の `table_columns`）が行の省略した欄も数えるので、
//! 関節の無い設計の出力が変わってしまうため。
//! - 最悪の値は、最小の角度が最も小さい標本（軸に最も近く入る。同じなら頂点に近いもの）。

use super::combined::CombinedCone;
use super::swept::{ConePairSamples, JointCones};
use super::{ConeObstruction, ConeReport};
use crate::structure::acknowledged::{Acknowledgement, find};
use crate::structure::interference::InterferenceBox;
use crate::structure::joint_range::{JointAngle, JointAngleInterval, intervals};
use sat_units::typed::{Angle, Length, Qty};
use serde::{Deserialize, Serialize};

/// 値が同じとみなす幅（丸め誤差。書かれた姿勢との比較。角度 [rad]・距離 [m] 共通）。
const SAME: f64 = 1e-9;

/// 関節 1 つの範囲で、ある部品が円錐に入る角度と、最悪の値。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointRangeObstruction {
    /// 動かす関節を持つ部品の ID
    pub joint: String,
    /// 円錐に入るサンプルの角度の区間（走査した角度の端。真の端は刻み 1 つ分だけ外側へ広がりうる）
    pub intervals: Vec<JointAngleInterval>,
    /// 最悪（軸に最も近く入る）の標本の、軸から箱の点までの最小の角度
    pub worst_min_angle: Qty<Angle>,
    /// 最悪の標本の、頂点から箱のうち円錐の中にある部分までの最短距離
    pub worst_min_distance: Qty<Length>,
    /// 最悪の標本の関節の角度
    pub worst_angle: Qty<Angle>,
}

/// 関節を同時に動かしたときの、軸に最も近く入る姿勢。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointCombinedObstruction {
    /// そのときの関節の角度（円錐と箱の相対の位置を変える関節）
    pub angles: Vec<JointAngle>,
    /// 軸から箱の点までの最小の角度
    pub worst_min_angle: Qty<Angle>,
    /// 頂点から箱のうち円錐の中にある部分までの最短距離
    pub worst_min_distance: Qty<Length>,
}

/// 書かれた姿勢では円錐に入っていないが、関節の可動範囲のどこかで円錐に入る部品。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConeRangeObstruction {
    /// 円錐の担い手の部品
    pub carrier: String,
    /// 1 部品に円錐が複数あるときの、どのノズルのものか（ノズルに分けていなければ無い）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub nozzle: Option<String>,
    /// 円錐に入る箱の部品
    pub part: String,
    /// 書かれた姿勢でも円錐に入っている部品か（そのときの行は円錐の `obstructions` にあり、ここは範囲で変わる様子を足す）
    pub at_written_pose: bool,
    /// 関節ごとの、入る角度と最悪の値（関節を同時に動かしたときだけ入る部品では空）
    pub by_joint: Vec<JointRangeObstruction>,
    /// 関節を同時に動かすと、書かれた姿勢や関節 1 つのどれよりも軸に近く入るときの、最も近い姿勢
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub joints_combined: Option<JointCombinedObstruction>,
    /// 設計者が承知済みとした（担い手, 部品）か（承知は組ごとで、範囲でも効く）
    #[serde(default)]
    pub acknowledged: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub acknowledged_configuration: Option<String>,
}

impl ConeRangeObstruction {
    /// この円錐についての行か（担い手とノズルが同じ）。
    pub fn is_of(&self, cone: &ConeReport) -> bool {
        self.carrier == cone.id && self.nozzle == cone.nozzle
    }

    /// 最悪の最小の角度（関節をまたいで最小。同時に動かしたものも含む）。
    pub fn worst_min_angle(&self) -> f64 {
        let combined = self
            .joints_combined
            .as_ref()
            .map(|c| c.worst_min_angle.value());
        self.by_joint
            .iter()
            .map(|r| r.worst_min_angle.value())
            .chain(combined)
            .fold(f64::INFINITY, f64::min)
    }
}

/// 組の標本から関節 1 つの行を作る（円錐に入るサンプルが無ければ `None`）。
fn obstruction_of(
    joint: &str,
    angles: &[f64],
    p: &ConePairSamples,
) -> Option<JointRangeObstruction> {
    let hit: Vec<bool> = p.samples.iter().map(Option::is_some).collect();
    let mut worst: Option<(f64, f64, f64)> = None;
    for (angle, s) in angles.iter().zip(&p.samples) {
        if let Some((min_angle, distance)) = *s
            && worst.is_none_or(|w| (min_angle, distance) < (w.0, w.1))
        {
            worst = Some((min_angle, distance, *angle));
        }
    }
    let (min_angle, distance, angle) = worst?;
    Some(JointRangeObstruction {
        joint: joint.to_owned(),
        intervals: intervals(angles, &hit),
        worst_min_angle: Qty::from_raw(min_angle),
        worst_min_distance: Qty::from_raw(distance),
        worst_angle: Qty::from_raw(angle),
    })
}

/// 範囲の値がまだ無い行。
fn empty_row(
    cone: &ConeReport,
    part: &str,
    at_written_pose: bool,
    acknowledged: &[Acknowledgement],
) -> ConeRangeObstruction {
    let ack = find(acknowledged, &cone.id, part, true);
    ConeRangeObstruction {
        carrier: cone.id.clone(),
        nozzle: cone.nozzle.clone(),
        part: part.to_owned(),
        at_written_pose,
        by_joint: Vec::new(),
        joints_combined: None,
        acknowledged: ack.is_some(),
        reason: ack.map(|a| a.reason.clone()),
        acknowledged_configuration: ack.and_then(|a| a.configuration.clone()),
    }
}

/// 範囲の結果を（担い手, 部品）ごとの行にまとめる（`cones` は判定した円錐の並び、`boxes` は走査と同じ並び。`cones` の行は変えない）。
pub(super) fn merge(
    cones: &[ConeReport],
    boxes: &[&InterferenceBox],
    (swept, combined): (&[JointCones], &[CombinedCone]),
    acknowledged: &[Acknowledgement],
) -> Vec<ConeRangeObstruction> {
    let mut out: Vec<ConeRangeObstruction> = Vec::new();
    for joint in swept {
        for p in &joint.pairs {
            let (cone, part) = (&cones[p.cone], &boxes[p.part].id);
            let Some(row) = obstruction_of(&joint.sweep.id, &joint.angles, p) else {
                continue;
            };
            let written = cones[p.cone].obstructions.iter().find(|o| &o.part == part);
            // 書かれた姿勢で円錐に入る部品は、範囲で入り方が変わるときだけ
            if let Some(w) = written
                && !changes(w, p)
            {
                continue;
            }
            if let Some(f) = out.iter_mut().find(|f| f.is_of(cone) && &f.part == part) {
                f.by_joint.push(row);
                continue;
            }
            let mut new = empty_row(cone, part, written.is_some(), acknowledged);
            new.by_joint.push(row);
            out.push(new);
        }
    }
    for c in combined {
        let (cone, part) = (&cones[c.cone], &boxes[c.part].id);
        let (min_angle, distance) = c.worst.value;
        let at = out.iter().position(|f| f.is_of(cone) && &f.part == part);
        let written = cone.obstructions.iter().find(|o| &o.part == part);
        let known = at
            .map_or(f64::INFINITY, |i| out[i].worst_min_angle())
            .min(written.map_or(f64::INFINITY, |o| o.min_angle.value()));
        if min_angle >= known - SAME {
            continue;
        }
        let row = JointCombinedObstruction {
            angles: c.worst.angles.clone(),
            worst_min_angle: Qty::from_raw(min_angle),
            worst_min_distance: Qty::from_raw(distance),
        };
        let at = at.unwrap_or_else(|| {
            out.push(empty_row(cone, part, written.is_some(), acknowledged));
            out.len() - 1
        });
        out[at].joints_combined = Some(row);
    }
    for r in &mut out {
        r.by_joint.sort_by(|x, y| {
            x.worst_min_angle
                .value()
                .total_cmp(&y.worst_min_angle.value())
        });
    }
    out.sort_by(|x, y| {
        x.worst_min_angle()
            .total_cmp(&y.worst_min_angle())
            .then_with(|| (&x.carrier, &x.nozzle, &x.part).cmp(&(&y.carrier, &y.nozzle, &y.part)))
    });
    out
}

/// 範囲で、書かれた姿勢の行と入り方が変わるか。
fn changes(written: &ConeObstruction, p: &ConePairSamples) -> bool {
    p.samples.iter().any(|s| {
        s.is_none_or(|(a, d)| {
            (a - written.min_angle.value()).abs() > SAME
                || (d - written.min_distance.value()).abs() > SAME
        })
    })
}
