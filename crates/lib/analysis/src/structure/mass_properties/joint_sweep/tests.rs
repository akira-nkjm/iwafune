//! 関節の可動範囲の走査のテスト。手計算（平行軸の定理）・取付の子孫の追従・刻みの誤差の上限・関節の無い設計の不変を確かめる。

use super::*;
use crate::spec::Analysis;
use crate::structure::{MassProperties, MassPropertiesInput};
use std::f64::consts::{FRAC_PI_2, PI};

fn item(
    id: &str,
    mass: f64,
    pos: Vec3,
    size: Option<Vec3>,
    moved_by: &[&str],
) -> MassPropertiesItem {
    MassPropertiesItem {
        id: id.to_owned(),
        mass: Qty::from_raw(mass),
        count: 1,
        position: pos,
        size,
        orientation: None,
        inertia: None,
        shape: Default::default(),
        moved_by: moved_by.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9 * b.abs().max(1.0), "{a} vs {b}");
}

fn joint(range: Option<[f64; 2]>) -> MassPropertiesJoint {
    MassPropertiesJoint {
        id: "drive".to_owned(),
        axis: Vec3::Z,
        pivot: Vec3::ZERO,
        range: range.map(|r| r.map(Qty::from_raw)),
    }
}

/// 機体: 9 kg の箱 0.2×0.3×0.1 m が原点。パネル: 1 kg の薄い板 0.6×0.4×0 m が (2, 0, 0) に、z 軸まわりの関節（原点）で回る。
fn body_and_panel() -> Vec<MassPropertiesItem> {
    vec![
        item("bus", 9.0, Vec3::ZERO, Some(Vec3::new(0.2, 0.3, 0.1)), &[]),
        item(
            "panel",
            1.0,
            Vec3::new(2.0, 0.0, 0.0),
            Some(Vec3::new(0.6, 0.4, 0.0)),
            &["drive"],
        ),
    ]
}

/// 重心は半径 m·r/M = 1·2/10 = 0.2 m の円の上を動く: x は θ = 0 で最大・180° で最小、y は ±90° で最大・最小、z は動かない。
#[test]
fn the_centre_of_mass_moves_on_a_circle() {
    let s = &joint_sweeps(&body_and_panel(), &[joint(None)]).unwrap()[0];
    let c = &s.center_of_mass;
    close(c.max.x, 0.2);
    close(c.min.x, -0.2);
    close(c.max.y, 0.2);
    close(c.min.y, -0.2);
    close(c.max.z, 0.0);
    close(c.min.z, 0.0);
    close(c.max_angle.x, 0.0);
    close(c.min_angle.x.abs(), PI);
    close(c.max_angle.y, FRAC_PI_2);
    close(c.min_angle.y, -FRAC_PI_2);
    assert_eq!(s.samples, 73);
    close(s.angle_step.value(), MAX_STEP);
}

/// 平行軸の定理の手計算（機体 I = 9/12·diag(b²+c², a²+c², a²+b²) = diag(0.075, 0.0375, 0.0975)、板 = 1/12·diag(0.16, 0.36, 0.52)）。
/// θ = 0: 重心 x = 0.2、機体は d = 0.2、板は d = 1.8 → Ixx = 0.075 + 0.16/12 = 0.088333、Iyy = 0.0375 + 9·0.04 + 0.03 + 3.24 = 3.6675、
/// Izz = 0.0975 + 0.36 + 0.52/12 + 3.24 = 3.740833。θ = 90°: Ixx = 0.075 + 0.36 + 0.03 + 3.24 = 3.705、Iyy = 0.0375 + 0.16/12 = 0.050833、Izz は同じ。
#[test]
fn the_inertia_matches_the_parallel_axis_hand_values() {
    let s = &joint_sweeps(&body_and_panel(), &[joint(None)]).unwrap()[0];
    let d = &s.inertia_diagonal;
    close(d.min.x, 0.075 + 0.16 / 12.0);
    close(d.max.x, 3.705);
    close(d.max_angle.x.abs(), FRAC_PI_2);
    close(d.min_angle.x, 0.0);
    close(d.min.y, 0.0375 + 0.16 / 12.0);
    close(d.max.y, 0.0375 + 0.36 + 0.03 + 3.24);
    close(d.min.z, 0.0975 + 0.36 + 0.52 / 12.0 + 3.24);
    close(d.max.z, d.min.z);
    // 主慣性モーメント（昇順）は、θ = 0 と 90° の対角（どちらも主軸が座標軸）を必ず囲む。
    let p = &s.principal_moments;
    for hand in [
        [0.075 + 0.16 / 12.0, 3.6675, 3.740_833_333],
        [0.0375 + 0.16 / 12.0, 3.705, 3.740_833_333],
    ] {
        let mut sorted = hand;
        sorted.sort_by(f64::total_cmp);
        assert!(p.min.x <= sorted[0] + 1e-9 && p.max.x >= sorted[0] - 1e-9);
        assert!(p.min.y <= sorted[1] + 1e-9 && p.max.y >= sorted[1] - 1e-9);
        assert!(p.min.z <= sorted[2] + 1e-9 && p.max.z >= sorted[2] - 1e-9);
    }
    assert!(s.principal_change.value() > 0.0);
}

/// 板に取り付けた部品（`moved_by` に関節を持つ）は板と一緒に回る: 先端の 0.5 kg を (3, 0, 0) に置くと、
/// 重心 x の最小は −(1·2 + 0.5·3)/10.5。回らない先端なら (−2 + 1.5)/10.5 で、最小も最大も変わる。
#[test]
fn a_part_mounted_on_the_jointed_part_moves_with_it() {
    let mut items = body_and_panel();
    items.push(item("tip", 0.5, Vec3::new(3.0, 0.0, 0.0), None, &["drive"]));
    let s = &joint_sweeps(&items, &[joint(None)]).unwrap()[0];
    close(s.center_of_mass.min.x, -3.5 / 10.5);
    close(s.center_of_mass.max.x, 3.5 / 10.5);
    let mut fixed = items;
    fixed[2].moved_by.clear();
    let s = &joint_sweeps(&fixed, &[joint(None)]).unwrap()[0];
    close(s.center_of_mass.min.x, (-2.0 + 1.5) / 10.5);
    close(s.center_of_mass.max.x, (2.0 + 1.5) / 10.5);
}

/// 範囲を書けばその中だけを走査する。範囲に 0 を含まなくても、見出し（書かれた姿勢）は範囲に入る。
#[test]
fn a_written_range_limits_the_sweep() {
    let s = &joint_sweeps(&body_and_panel(), &[joint(Some([0.0, FRAC_PI_2]))]).unwrap()[0];
    close(s.travel_min.value(), 0.0);
    close(s.travel_max.value(), FRAC_PI_2);
    assert_eq!(s.samples, 19);
    close(s.center_of_mass.min.x, 0.0);
    close(s.center_of_mass.max.x, 0.2);
    close(s.center_of_mass.min.y, 0.0);
    close(s.center_of_mass.max.y, 0.2);
    let s = &joint_sweeps(&body_and_panel(), &[joint(Some([FRAC_PI_2, PI]))]).unwrap()[0];
    close(s.center_of_mass.max.x, 0.2); // 見出し（θ = 0）
    close(s.center_of_mass.min.x, -0.2);
}

/// 関節の無い入力、動かす部品の無い関節は、走査を返さず、入力にも出力にも新しい項目が出ない。見出しは関節の有無で変わらない。
#[test]
fn no_joint_means_no_sweep_and_the_same_output() {
    let items = body_and_panel();
    assert!(joint_sweeps(&items, &[]).unwrap().is_empty());
    let mut idle = joint(None);
    idle.id = "other".to_owned();
    assert!(joint_sweeps(&items, &[idle]).unwrap().is_empty());
    let plain: Vec<_> = items
        .iter()
        .map(|it| MassPropertiesItem {
            shape: Default::default(),
            moved_by: Vec::new(),
            ..it.clone()
        })
        .collect();
    let input = |items: Vec<MassPropertiesItem>, joints| MassPropertiesInput {
        items,
        max_mass: None,
        com_box: None,
        joints,
    };
    let without = MassProperties::run(&input(plain, Vec::new())).unwrap();
    let with = MassProperties::run(&input(items, vec![joint(None)])).unwrap();
    let json = serde_json::to_value(&without).unwrap();
    assert!(json.get("joint_sweeps").is_none() && without.checks.is_empty());
    assert_eq!(
        json["summary"],
        serde_json::to_value(&with.summary).unwrap()
    );
    assert_eq!(with.joint_sweeps.len(), 1);
    assert_eq!(with.checks.len(), 1);
    assert!(
        serde_json::to_value(input(Vec::new(), Vec::new()))
            .unwrap()
            .get("joints")
            .is_none()
    );
}

/// 関節が 2 つなら、組み合わせの結果が 1 行足される。
#[test]
fn several_joints_add_one_line_about_the_combination() {
    let mut items = body_and_panel();
    items.push(item(
        "arm",
        1.0,
        Vec3::new(0.0, 1.0, 0.0),
        None,
        &["second"],
    ));
    let mut second = joint(None);
    second.id = "second".to_owned();
    let joints = [joint(None), second];
    let sweeps = joint_sweeps(&items, &joints).unwrap();
    assert_eq!(sweeps.len(), 2);
    let combined = crate::structure::joint_combination(&items, &joints)
        .unwrap()
        .unwrap();
    let mut checks = sweep_checks(&sweeps, None);
    checks.push(crate::structure::combination_check(&combined, None));
    assert_eq!(checks.len(), 3);
    assert!(checks[2].message.contains("moved together"));
}

/// 軸まわりの慣性行列の最大の固有値の大きさ（スペクトルノルム）。
fn spectral_norm(m: &Mat3) -> f64 {
    let (e, _) = m.symmetric_eigen();
    e.x.abs().max(e.y.abs()).max(e.z.abs())
}

/// 刻みの誤差の上限（モジュールの説明）: 粗い刻み（5° 以下）のサンプルの最大・最小は、細かい刻み（0.05°）のそれとの差が
/// 重心 `A·h²/8`・慣性の対角 `4·A·h²/8`（`A` は全周での半幅）、主慣性モーメント `max‖I − I₀‖₂·h` の中にある。
/// 範囲の端を含まない場所（23° から 157° の中央 90° など、サンプルの間）に極値がある範囲でも確かめる。
#[test]
fn the_step_error_stays_within_the_stated_bound() {
    let items = body_and_panel();
    let full = sweep_one(&items, &joint(None), [-PI, PI], 0.05_f64.to_radians()).unwrap();
    let base = mass_properties(&items).unwrap();
    let mut spread = 0.0_f64;
    let mut a = -PI;
    while a <= PI {
        let s = mass_properties(&rotated(&items, &joint(None), a)).unwrap();
        spread = spread.max(spectral_norm(&(s.inertia + base.inertia.scale(-1.0))));
        a += 0.05_f64.to_radians();
    }
    let amp = |e: &MassPropertiesEnvelope| (e.max - e.min).scale(0.5);
    for range in [[-PI, PI], [23.0_f64.to_radians(), 157.0_f64.to_radians()]] {
        let coarse = sweep_one(&items, &joint(None), range, MAX_STEP).unwrap();
        let fine = sweep_one(&items, &joint(None), range, 0.05_f64.to_radians()).unwrap();
        let h = coarse.angle_step.value();
        let pairs = |c: &MassPropertiesEnvelope, f: &MassPropertiesEnvelope| {
            [
                (c.min.x, f.min.x),
                (c.max.x, f.max.x),
                (c.min.y, f.min.y),
                (c.max.y, f.max.y),
                (c.min.z, f.min.z),
                (c.max.z, f.max.z),
            ]
        };
        let com_bound = amp(&full.center_of_mass);
        let diag_bound = amp(&full.inertia_diagonal);
        let axes = |e: &Vec3| [e.x, e.x, e.y, e.y, e.z, e.z];
        for (i, (c, f)) in pairs(&coarse.center_of_mass, &fine.center_of_mass)
            .into_iter()
            .enumerate()
        {
            assert!(
                (c - f).abs() <= axes(&com_bound)[i] * h * h / 8.0 + 1e-12,
                "com {i}: {c} vs {f}"
            );
        }
        for (i, (c, f)) in pairs(&coarse.inertia_diagonal, &fine.inertia_diagonal)
            .into_iter()
            .enumerate()
        {
            assert!(
                (c - f).abs() <= 4.0 * axes(&diag_bound)[i] * h * h / 8.0 + 1e-12,
                "diag {i}: {c} vs {f}"
            );
        }
        for (i, (c, f)) in pairs(&coarse.principal_moments, &fine.principal_moments)
            .into_iter()
            .enumerate()
        {
            assert!(
                (c - f).abs() <= spread * h + 1e-12,
                "principal {i}: {c} vs {f}"
            );
        }
    }
}
