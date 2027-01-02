//! 姿勢の解析が仮定する質量特性のテスト。手計算（平行軸の定理: 可動範囲の走査と同じ「9 kg の箱 + z 軸まわりの関節の 1 kg の板」）で、
//! 姿勢変更の慣性・重力傾斜・重心の腕・判定文・関節が無い設計の不変を確かめる。

use super::*;
use crate::aocs::disturbance::gravity_gradient;
use crate::aocs::slew_time::{SlewTime, SlewTimeInput};
use crate::aocs::wheels::RwWheel;
use crate::spec::Analysis;
use crate::structure::mass_properties::{
    MassPropertiesItem, MassPropertiesJoint, joint_combination, joint_sweeps, mass_properties,
};
use std::f64::consts::FRAC_PI_2;

fn item(id: &str, mass: f64, pos: Vec3, size: Vec3, moved_by: &[&str]) -> MassPropertiesItem {
    MassPropertiesItem {
        id: id.to_owned(),
        mass: Qty::from_raw(mass),
        count: 1,
        position: pos,
        size: Some(size),
        orientation: None,
        inertia: None,
        shape: Default::default(),
        moved_by: moved_by.iter().map(|s| (*s).to_owned()).collect(),
    }
}

/// 機体: 9 kg の箱 0.2×0.3×0.1 m が原点。パネル: 1 kg の薄い板 0.6×0.4×0 m が (2, 0, 0) に、z 軸まわりの関節 `drive`（原点）で回る。
fn items() -> Vec<MassPropertiesItem> {
    vec![
        item("bus", 9.0, Vec3::ZERO, Vec3::new(0.2, 0.3, 0.1), &[]),
        item(
            "panel",
            1.0,
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(0.6, 0.4, 0.0),
            &["drive"],
        ),
    ]
}

fn joint() -> MassPropertiesJoint {
    MassPropertiesJoint {
        id: "drive".to_owned(),
        axis: Vec3::Z,
        pivot: Vec3::ZERO,
        range: None,
    }
}

fn basis(joints: &[MassPropertiesJoint]) -> (MassPropertiesSummary, AttitudeMassProperties) {
    let items = items();
    let summary = mass_properties(&items).unwrap();
    let sweeps = joint_sweeps(&items, joints).unwrap();
    let b = attitude_mass_properties(&summary, &sweeps, None);
    (summary, b)
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9 * b.abs().max(1.0), "{a} vs {b}");
}

/// 姿勢変更: x 軸まわりの慣性は、書かれた姿勢（θ = 0）で 0.075 + 0.16/12 = 0.088333、θ = ±90° で 3.705。y は θ = 0 の
/// 3.6675 が最大で変わらず、z は一定（3.740833）。使う値は x だけが 3.705 になり、その角度は ±90°。
#[test]
fn the_slew_inertia_is_the_largest_about_each_axis() {
    let (written, b) = basis(&[joint()]);
    close(written.inertia.m[0][0], 0.075 + 0.16 / 12.0);
    close(b.slew_inertia.m[0][0], 3.705);
    close(b.slew_inertia.m[1][1], written.inertia.m[1][1]);
    close(b.slew_inertia.m[2][2], written.inertia.m[2][2]);
    assert_eq!(b.slew_inertia.m[0][1], written.inertia.m[0][1]);
    let used: Vec<_> = b
        .notes
        .uses
        .iter()
        .filter(|u| u.quantity == EnvelopeQuantity::Inertia)
        .collect();
    assert_eq!(used.len(), 1);
    assert_eq!(
        (used[0].axis, used[0].joint.as_str()),
        (Some(BodyAxis::X), "drive")
    );
    close(used[0].angle.value().abs(), FRAC_PI_2);
    close(used[0].worst, 3.705);
    close(used[0].written, 0.075 + 0.16 / 12.0);
}

fn wheels() -> Vec<RwWheel> {
    [("RW_X", Vec3::X), ("RW_Y", Vec3::Y), ("RW_Z", Vec3::Z)]
        .iter()
        .map(|(id, axis)| RwWheel {
            id: (*id).to_owned(),
            axis: *axis,
            max_momentum: Qty::from_raw(0.01),
            max_torque: Qty::from_raw(0.001),
        })
        .collect()
}

fn slew(inertia: Mat3, notes: AttitudeJointNotes) -> crate::aocs::slew_time::SlewTimeOutput {
    SlewTime::run(&SlewTimeInput {
        inertia,
        wheels: wheels(),
        usable_momentum_fraction: None,
        angle: Qty::from_raw(FRAC_PI_2),
        axis: None,
        required_time: None,
        joint_notes: notes,
    })
    .unwrap()
}

/// 90° の姿勢変更（RW は各軸 h = 0.01 × 0.8 = 8 mN·m·s、τ = 1 mN·m）。台形: t = θ I / h + h / τ。
/// x 軸は書かれた姿勢で I = 0.088333（h²/(Iτ) = 0.7245 rad < 90° で台形）→ t = (π/2)(0.088333)/0.008 + 8、
/// 関節の最悪値で I = 3.705 → t = (π/2)(3.705)/0.008 + 8（h²/(Iτ) = 0.0173 rad で台形）。比は慣性の比に近づく。
/// 最も遅い軸は書かれた姿勢では z（I = 3.740833）、関節の最悪値でも z（x の 3.705 は z の 3.740833 に届かない）。
#[test]
fn the_slew_time_uses_the_inertia_at_the_worst_angle() {
    let (written, b) = basis(&[joint()]);
    let before = slew(written.inertia, AttitudeJointNotes::default());
    let after = slew(b.slew_inertia, b.notes.clone());
    let trapezoid = |i: f64| FRAC_PI_2 * i / 0.008 + 8.0;
    let (x0, x1) = (&before.axes[0], &after.axes[0]);
    close(x0.time.value(), trapezoid(0.075 + 0.16 / 12.0));
    close(x1.time.value(), trapezoid(3.705));
    // y・z は変わらない
    close(after.axes[1].time.value(), before.axes[1].time.value());
    close(after.axes[2].time.value(), before.axes[2].time.value());
    assert_eq!(after.worst.label, "z");
    // 判定文: 関節と角度と書かれた姿勢の値を言う
    let note = after
        .checks
        .iter()
        .find(|c| c.key == "joint_envelope_inertia")
        .expect("note");
    assert_eq!(note.verdict, crate::spec::Verdict::Ok);
    assert!(note.message.contains("joint `drive`"), "{}", note.message);
    assert!(note.message.contains("about x"), "{}", note.message);
    assert!(note.message.contains("90"), "{}", note.message);
    assert!(note.message.contains("3.7"), "{}", note.message);
    assert!(
        !before.checks.iter().any(|c| c.key.starts_with("joint_")),
        "no note without a joint"
    );
}

/// 重力傾斜: 主慣性モーメントの差は θ = 0 で 3.740833 − 0.088333 = 3.6525、θ = ±90° で 3.740833 − 0.050833 = 3.69 が最大。
/// 使う慣性テンソルは θ = ±90° の diag(3.705, 0.050833, 3.740833)。最小と最大の主軸（y と z）の 45° の向き
/// r = R(0, 1, 1)/√2 では τ_x = 3μ (Izz − Iyy) / (2R³)。書かれた姿勢の慣性では (3.6675 − …) の同じ向きで差が 0.073333 しかない。
#[test]
fn the_gravity_gradient_uses_the_largest_principal_difference() {
    let (written, b) = basis(&[joint()]);
    let spread = b
        .notes
        .uses
        .iter()
        .find(|u| u.quantity == EnvelopeQuantity::PrincipalSpread)
        .expect("spread");
    close(spread.worst, 3.69);
    close(spread.written, 3.740_833_333_333 - (0.075 + 0.16 / 12.0));
    close(spread.angle.value().abs(), FRAC_PI_2);
    let (mu, r) = (sat_astro::constants::MU_EARTH, 7.0e6);
    let along = Vec3::new(0.0, 1.0, 1.0) * (r / 2.0_f64.sqrt());
    let tau = |i: &Mat3| gravity_gradient(i, along, mu).x;
    let hand = |diff: f64| 3.0 * mu * diff / (2.0 * r.powi(3));
    close(
        tau(&b.gravity_gradient_inertia) / hand(3.74083333333 - 0.0508333333333),
        1.0,
    );
    // 書かれた姿勢（y 軸まわりは 3.6675、z は 3.740833）では同じ向きの差は 0.073333
    close(
        tau(&written.inertia) / hand(3.740_833_333_333 - 3.6675),
        1.0,
    );
}

/// 重心の包絡は半径 0.2 m の円（x, y が ±0.2、z は動かない）。書かれた姿勢の重心は x = 0.2。
#[test]
fn the_centre_of_mass_range_is_the_swept_box() {
    let (_, b) = basis(&[joint()]);
    let c = b.center_of_mass.expect("range");
    close(c.written.x, 0.2);
    close(c.min.x, -0.2);
    close(c.max.x, 0.2);
    close(c.min.y, -0.2);
    close(c.max.y, 0.2);
    close(c.min.z, 0.0);
    close(c.max.z, 0.0);
    // 使った値: x の最小（書かれた姿勢の 0.2 より小さい側）、y の最小と最大。x の最大は書かれた姿勢と同じなので載せない
    let mut kinds: Vec<_> = b
        .notes
        .uses
        .iter()
        .filter(|u| {
            matches!(
                u.quantity,
                EnvelopeQuantity::CentreOfMassMin | EnvelopeQuantity::CentreOfMassMax
            )
        })
        .map(|u| (u.quantity, u.axis))
        .collect();
    kinds.sort_by_key(|(q, a)| (*q as u8, a.map(|x| x as u8)));
    assert_eq!(
        kinds,
        vec![
            (EnvelopeQuantity::CentreOfMassMin, Some(BodyAxis::X)),
            (EnvelopeQuantity::CentreOfMassMin, Some(BodyAxis::Y)),
            (EnvelopeQuantity::CentreOfMassMax, Some(BodyAxis::Y)),
        ]
    );
}

/// 腕: 圧力中心が書かれた重心から (0, 0, −0.1) m にあり、力が +x 向きなら、トルク τ = 腕 × 力 の大きさは |腕_y|·|F| と |腕_z|·|F|。
/// 重心が y に ±0.2 動くと腕は (0, ∓0.2, −0.1)（重心が動いた分だけ圧力中心との差が変わる）で、|腕 × x̂| = √(0.2² + 0.1²) が最大。
#[test]
fn the_arm_is_taken_at_the_corner_with_the_largest_torque() {
    let range = CenterOfMassRange {
        written: Vec3::ZERO,
        min: Vec3::new(0.0, -0.2, 0.0),
        max: Vec3::new(0.0, 0.2, 0.0),
    };
    let arm = range.worst_arm(Vec3::new(0.0, 0.0, -0.1), Vec3::X);
    close(
        arm.cross(Vec3::X).norm(),
        (0.2_f64.powi(2) + 0.1_f64.powi(2)).sqrt(),
    );
    // 範囲が書かれた姿勢だけなら腕は変わらない
    let point = CenterOfMassRange {
        written: Vec3::new(0.1, 0.0, 0.0),
        min: Vec3::new(0.1, 0.0, 0.0),
        max: Vec3::new(0.1, 0.0, 0.0),
    };
    let a = Vec3::new(0.0, 0.3, 0.0);
    assert_eq!(point.worst_arm(a, Vec3::X), a);
    // 推力のような重心に線形なトルク: 頂点の最大
    let tau = range.worst_at_corners(|c| Vec3::new(0.0, 0.0, 1.0) * (c.y - 0.05));
    close(tau.z.abs(), 0.25);
}

#[test]
fn no_joint_keeps_the_written_values_and_adds_no_notes() {
    let (written, b) = basis(&[]);
    assert_eq!(b.slew_inertia.m, written.inertia.m);
    assert_eq!(b.gravity_gradient_inertia.m, written.inertia.m);
    assert!(b.center_of_mass.is_none());
    assert!(b.notes.is_empty());
    assert!(inertia_check(&b.notes).is_empty());
    assert!(disturbance_checks(&b.notes).is_empty());
}

/// 関節を動かしても慣性が変わらない部品（軸まわりに対称で重心が軸上）では、値は書かれた姿勢のままで、判定文は「変わらない」と言う。
#[test]
fn a_joint_that_changes_nothing_says_so() {
    let items = vec![
        item("bus", 9.0, Vec3::ZERO, Vec3::new(0.2, 0.2, 0.1), &[]),
        item(
            "wheel",
            1.0,
            Vec3::ZERO,
            Vec3::new(0.1, 0.1, 0.1),
            &["drive"],
        ),
    ];
    let summary = mass_properties(&items).unwrap();
    let sweeps = joint_sweeps(&items, &[joint()]).unwrap();
    let b = attitude_mass_properties(&summary, &sweeps, None);
    assert!(b.notes.uses.is_empty());
    assert_eq!(b.slew_inertia.m, summary.inertia.m);
    let c = inertia_check(&b.notes);
    assert_eq!(c.len(), 1);
    assert!(c[0].message.contains("does not change"), "{}", c[0].message);
}

/// 2 つの関節: 組み合わせた最悪の値を使い、角度は 2 つとも、刻みは注記に出す。
/// 板と同じ向き（+x）に 0.5 kg の `boom` を置くと、x 軸まわりの慣性の最大は、2 つが y 軸上で反対を向くとき。
#[test]
fn several_joints_take_the_worst_of_the_combinations() {
    let mut items = items();
    items.push(item(
        "boom",
        0.5,
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.1, 0.1, 0.1),
        &["swing"],
    ));
    let summary = mass_properties(&items).unwrap();
    let swing = MassPropertiesJoint {
        id: "swing".to_owned(),
        axis: Vec3::Z,
        pivot: Vec3::ZERO,
        range: None,
    };
    let joints = [joint(), swing];
    let sweeps = joint_sweeps(&items, &joints).unwrap();
    let combined = joint_combination(&items, &joints).unwrap();
    let alone = attitude_mass_properties(&summary, &sweeps, None);
    let b = attitude_mass_properties(&summary, &sweeps, combined.as_ref());
    // Σ m y² − M ȳ²: 板 y = 2、boom y = −1 → 4 + 0.5 − (2 − 0.5)²/10.5。片方だけでは 4 − 4/10.5
    let gain = b.slew_inertia.m[0][0] - alone.slew_inertia.m[0][0];
    close(gain, (4.5 - 2.25 / 10.5) - (4.0 - 4.0 / 10.5));
    let used = b
        .notes
        .uses
        .iter()
        .find(|u| u.quantity == EnvelopeQuantity::Inertia && u.axis == Some(BodyAxis::X))
        .unwrap();
    assert_eq!((used.joint.as_str(), used.with.len()), ("drive", 1));
    close(
        (used.angle.value() - used.with[0].angle.value()).abs(),
        std::f64::consts::PI,
    );
    for checks in [inertia_check(&b.notes), disturbance_checks(&b.notes)] {
        let c = checks
            .iter()
            .find(|c| c.key == "joint_envelope_combined")
            .expect("note");
        assert!(c.message.contains("moved together"), "{}", c.message);
        assert!(checks[0].message.contains("with joint `swing`"));
    }
}
