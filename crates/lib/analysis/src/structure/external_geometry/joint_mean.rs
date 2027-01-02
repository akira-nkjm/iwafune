//! 関節の角度を反映した、全方向の平均の投影面積。
//!
//! 向きの平均は書かれた姿勢の面積（[`ExternalGeometry::mean_projected_area`]）と同じ求積。関節は次のように置く:
//!
//! - `fixed` の関節（`fixed_angle`）は、その角度。
//! - 動く関節は、可動範囲（無ければ全周）を等間隔に割った角度での面積の、台形則の平均。範囲の中のどの角度も同じ重みで数える。
//!   関節が複数あれば、どれもそれぞれの範囲の同じ割合の位置に置いて一緒に動かす（組み合わせの数だけ解かない）。
//! - 連鎖した関節は、動かす部品の少ない（先端に近い）ほうから順に重ねる。

use super::ExternalGeometry;
use crate::spec::AnalysisError;
use crate::structure::interference::InterferenceBox;
use crate::structure::joint_range::{SweptJoint, grid};
use sat_astro::math::joint::RigidMotion;

/// 平均に使う角度の刻みの上限 [rad]（15°）。向きで平均した面積は角度に対して滑らかで、変わるのは箱どうしの隠れ方だけなので、
/// 重なりを探す走査（[`crate::structure::joint_range::MAX_STEP`]）より粗くてよい（テストが 5° との差を確かめる）。
const STEP: f64 = 15.0 * std::f64::consts::PI / 180.0;

/// 全方向の平均の投影面積 [m²] の、関節の角度での平均と幅。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JointMeanArea {
    pub mean: f64,
    /// 角度の中での最小と最大。角度を動かす関節が無ければ `None`
    pub range: Option<[f64; 2]>,
}

/// 箱 `boxes` を関節 `joints` で動かしたときの、全方向の平均の投影面積。使える箱が無ければ `None`。
pub fn mean_projected_area_with_joints(
    boxes: &[InterferenceBox],
    joints: &[SweptJoint],
) -> Result<Option<JointMeanArea>, AnalysisError> {
    mean_with_step(boxes, joints, STEP)
}

/// [`mean_projected_area_with_joints`] の、角度の刻みの上限を指定したもの。
fn mean_with_step(
    boxes: &[InterferenceBox],
    joints: &[SweptJoint],
    max_step: f64,
) -> Result<Option<JointMeanArea>, AnalysisError> {
    // 箱を動かさない関節は数えない。先端に近い関節ほど動かす部品が少ない
    let mut moving = Vec::new();
    for joint in joints {
        if boxes.iter().any(|b| joint.moves_part(&b.id))
            && let Some(samples) = joint.samples()?
        {
            moving.push((joint, samples.travel));
        }
    }
    moving.sort_by_key(|(joint, _)| joint.moves.len());
    let mut intervals = 0;
    for (joint, [lo, hi]) in &moving {
        if hi > lo {
            intervals = intervals.max(grid(&joint.id, *lo, *hi, max_step)?.0.len() - 1);
        }
    }
    let area_at = |fraction: f64| {
        let motions: Vec<_> = moving
            .iter()
            .map(|(joint, [lo, hi])| (*joint, joint.motion(lo + (hi - lo) * fraction)))
            .collect();
        ExternalGeometry::from_boxes(&posed(boxes, &motions)).map(|g| g.mean_projected_area())
    };
    if intervals == 0 {
        return Ok(area_at(0.0).map(|mean| JointMeanArea { mean, range: None }));
    }
    let n = intervals as f64;
    let Some(areas) = (0..=intervals)
        .map(|i| area_at(i as f64 / n))
        .collect::<Option<Vec<f64>>>()
    else {
        return Ok(None);
    };
    let ends = (areas[0] + areas[intervals]) / 2.0;
    let inner: f64 = areas[1..intervals].iter().sum();
    Ok(Some(JointMeanArea {
        mean: (ends + inner) / n,
        range: Some([
            areas.iter().copied().fold(f64::INFINITY, f64::min),
            areas.iter().copied().fold(0.0, f64::max),
        ]),
    }))
}

/// 運動 `motions`（先端に近い関節から順）を重ねた箱。
fn posed(
    boxes: &[InterferenceBox],
    motions: &[(&SweptJoint, RigidMotion)],
) -> Vec<InterferenceBox> {
    boxes
        .iter()
        .map(|b| {
            let motion = motions
                .iter()
                .filter(|(joint, _)| joint.moves_part(&b.id))
                .map(|(_, motion)| *motion)
                .reduce(RigidMotion::under);
            let mut b = b.clone();
            if let Some(motion) = motion {
                (b.position, b.orientation) = motion.pose(b.position, b.orientation);
            }
            b
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sat_astro::math::{Quat, Vec3};
    use sat_units::typed::Qty;

    fn part(id: &str, position: [f64; 3], size: [f64; 3]) -> InterferenceBox {
        let v = |[x, y, z]: [f64; 3]| Vec3::new(x, y, z);
        serde_json::from_value(serde_json::json!({
            "id": id, "position": v(position), "orientation": Quat::IDENTITY, "size": v(size),
        }))
        .unwrap()
    }

    fn joint(id: &str, pivot: Vec3, range_deg: Option<[f64; 2]>, moves: &[&str]) -> SweptJoint {
        SweptJoint {
            id: id.to_owned(),
            axis: Vec3::Y,
            pivot,
            range: range_deg.map(|r| r.map(|d| Qty::from_raw(d.to_radians()))),
            fixed_angle: None,
            moves: moves.iter().map(|m| (*m).to_owned()).collect(),
        }
    }

    fn body_and_paddle() -> Vec<InterferenceBox> {
        vec![
            part("BODY", [0.0; 3], [0.2, 0.2, 0.3]),
            part("PADDLE", [0.0, 0.35, 0.0], [0.004, 0.4, 0.3]),
        ]
    }

    fn area(boxes: &[InterferenceBox], joints: &[SweptJoint]) -> JointMeanArea {
        mean_projected_area_with_joints(boxes, joints)
            .unwrap()
            .unwrap()
    }

    /// 1 つの箱だけなら、向きの平均は姿勢によらない（凸な立体の平均の投影面積 = 表面積の 1/4）ので、関節で回しても変わらない。
    #[test]
    fn a_lone_box_has_the_same_mean_area_at_every_angle() {
        let boxes = [part("PADDLE", [0.0, 0.35, 0.0], [0.01, 0.4, 0.3])];
        let quarter_surface = (0.01 * 0.4 + 0.4 * 0.3 + 0.3 * 0.01) / 2.0;
        let a = area(&boxes, &[joint("PADDLE", Vec3::ZERO, None, &["PADDLE"])]);
        let [min, max] = a.range.unwrap();
        for value in [a.mean, min, max] {
            assert!((value / quarter_surface - 1.0).abs() < 0.01, "{a:?}");
        }
    }

    /// `fixed` の角度の面積は、その角度に置いた箱の面積。箱を動かさない関節と、関節の無い設計は書かれた姿勢のまま。
    #[test]
    fn a_fixed_joint_uses_its_angle() {
        let boxes = body_and_paddle();
        let written = ExternalGeometry::from_boxes(&boxes)
            .unwrap()
            .mean_projected_area();
        let none = area(&boxes, &[]);
        assert_eq!(
            none,
            JointMeanArea {
                mean: written,
                range: None
            }
        );
        assert_eq!(
            area(&boxes, &[joint("X", Vec3::ZERO, None, &["OTHER"])]),
            none
        );

        let angle = 40f64.to_radians();
        let mut fixed = joint("PADDLE", Vec3::ZERO, Some([-90.0, 90.0]), &["PADDLE"]);
        fixed.fixed_angle = Some(Qty::from_raw(angle));
        let mut turned = boxes.clone();
        (turned[1].position, turned[1].orientation) =
            RigidMotion::about(Vec3::Y, angle, Vec3::ZERO)
                .pose(turned[1].position, turned[1].orientation);
        let want = ExternalGeometry::from_boxes(&turned)
            .unwrap()
            .mean_projected_area();
        assert_eq!(
            area(&boxes, &[fixed]),
            JointMeanArea {
                mean: want,
                range: None
            }
        );
    }

    /// 使う刻み（15°）の平均は、細かい刻み（5°）の平均と 0.1 % 以内で合い、最小と最大の間にある。
    #[test]
    fn the_angle_step_is_fine_enough() {
        let boxes = body_and_paddle();
        for range in [Some([-90.0, 90.0]), None] {
            let j = [joint("PADDLE", Vec3::ZERO, range, &["PADDLE"])];
            let used = area(&boxes, &j);
            let fine = mean_with_step(&boxes, &j, 5f64.to_radians())
                .unwrap()
                .unwrap();
            assert!(
                (used.mean / fine.mean - 1.0).abs() < 1e-3,
                "{used:?} {fine:?}"
            );
            let [min, max] = used.range.unwrap();
            assert!(min <= used.mean && used.mean <= max);
        }
    }

    /// 連鎖した関節は、先端の関節の回転を根元の関節がさらに回す（入力の並びによらない）。
    #[test]
    fn chained_joints_compose_from_the_tip() {
        let boxes = vec![
            part("BODY", [0.0; 3], [0.2, 0.2, 0.3]),
            part("ARM", [0.3, 0.0, 0.0], [0.4, 0.02, 0.02]),
            part("PANEL", [0.6, 0.0, 0.0], [0.2, 0.2, 0.01]),
        ];
        let fixed = |id: &str, pivot: Vec3, deg: f64, moves: &[&str]| SweptJoint {
            fixed_angle: Some(Qty::from_raw(deg.to_radians())),
            ..joint(id, pivot, None, moves)
        };
        let root = fixed("ARM", Vec3::new(0.1, 0.0, 0.0), 90.0, &["ARM", "PANEL"]);
        let tip = fixed("PANEL", Vec3::new(0.5, 0.0, 0.0), -90.0, &["PANEL"]);
        // 先端が −90°、根元が 90°: 板の向きは元に戻り、位置だけが動く（手計算: ヒンジ (0.1, 0, −0.4) から +x へ 0.1）
        let mut want = boxes.clone();
        (want[1].position, want[1].orientation) = root
            .motion(90f64.to_radians())
            .pose(want[1].position, want[1].orientation);
        want[2].position = Vec3::new(0.2, 0.0, -0.4);
        let want = ExternalGeometry::from_boxes(&want)
            .unwrap()
            .mean_projected_area();
        for joints in [[root.clone(), tip.clone()], [tip, root]] {
            assert!((area(&boxes, &joints).mean / want - 1.0).abs() < 1e-9);
        }
    }
}
