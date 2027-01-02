//! モードごとの関節の則（`mode_joint_laws`）を手計算と照合する。
//!
//! 太陽指向の +Z では太陽は機体の +Z。法線 +Y のパネルを軸 +X の関節に載せると、角度 θ での入射の余弦は sin θ。
//! 太陽追尾（向ける方向 +Y）なら θ = 90° で 1361 × 1 × 0.3 = 408.3 W、30° に固定すると半分になる。

use super::operation::{mode_case, segment, with_loads};
use super::*;
use crate::power::solar::{SolarJoint, SolarJointLaw, SolarJointRange};

const FULL: f64 = 408.3;

fn fixed(degrees: f64) -> JointLaws {
    let law = SolarJointLaw::Fixed {
        angle: Qty::from_raw(degrees.to_radians()),
    };
    JointLaws::from([("DRIVE".to_owned(), law)])
}

/// 太陽追尾のパネル。モード A だけ 30° に固定する。
fn driven(cases: Vec<EnergyBalanceCase>) -> EnergyBalanceInput {
    let mut side = pz_panel();
    side.normal = Vec3::Y;
    let mut i = with_loads(input(vec![side], cases));
    i.array.joints.push(SolarJoint {
        id: "DRIVE".to_owned(),
        parent: None,
        axis: Vec3::X,
        law: SolarJointLaw::SunTracking { track: Vec3::Y },
        range: Some(SolarJointRange {
            min: Qty::from_raw(-170f64.to_radians()),
            max: Qty::from_raw(170f64.to_radians()),
        }),
        max_rate: None,
        panels: vec!["PZ".to_owned()],
        motion: None,
    });
    i.mode_joint_laws.insert("A".into(), fixed(30.0));
    i
}

#[test]
fn a_mode_with_its_own_joint_law_generates_at_that_angle() {
    let mut cases = vec![mode_case("A", None), mode_case("IDLE", None)];
    cases.push(EnergyBalanceCase {
        id: "SPLIT".into(),
        load: EnergyBalanceLoad::SunlitEclipse {
            sunlit_mode: "A".into(),
            eclipse_mode: "IDLE".into(),
        },
        ..mode_case("A", None)
    });
    let i = driven(cases);
    let out = EnergyBalance::run(&i).unwrap();
    for (case, (share, degrees)) in out
        .cases
        .iter()
        .zip([(0.5, 30.0), (1.0, 90.0), (0.5, 30.0)])
    {
        let generation = channel(case, "generation")[0];
        assert!((generation - share * FULL).abs() < 1e-9, "{generation}");
        let angle = channel(case, "joint:DRIVE")[0];
        assert!((angle - f64::to_radians(degrees)).abs() < 1e-12, "{angle}");
    }
    // 上段（どのモードでもない）は array の則のまま
    assert!((out.joint_angles[0].min.value().to_degrees() - 90.0).abs() < 1e-9);
}

#[test]
fn the_sequence_and_the_scaled_balance_switch_the_joint_law_with_the_mode() {
    let mut i = driven(vec![mode_case("A", None)]);
    i.sequence = vec![segment("A", 100.0), segment("IDLE", 100.0)];
    let out = EnergyBalance::run(&i).unwrap();
    let balance = &out.sequence.as_ref().unwrap().balance;
    let generation = channel(balance, "generation");
    assert!((generation[0] - 0.5 * FULL).abs() < 1e-9);
    assert!((generation[10] - FULL).abs() < 1e-9);
    let scaled = crate::power::energy_balance::ScaledBalance::new(&i).unwrap();
    let near = |a: Option<f64>, b: &EnergyBalanceCaseResult| {
        let (a, b) = (a.unwrap(), b.energy_margin_per_orbit.unwrap().value());
        assert!((a - b).abs() < 1e-6, "{a} {b}");
    };
    near(scaled.case(0, 1.0, None).unwrap().margin, &out.cases[0]);
    near(scaled.sequence(1.0, None).unwrap().unwrap().margin, balance);
}

#[test]
fn a_mode_law_for_an_unknown_joint_or_outside_the_range_is_rejected() {
    let mut unknown = driven(vec![mode_case("A", None)]);
    let laws = JointLaws::from([(
        "OTHER".to_owned(),
        SolarJointLaw::SunTracking { track: Vec3::Y },
    )]);
    unknown.mode_joint_laws.insert("IDLE".into(), laws);
    let mut outside = driven(vec![mode_case("A", None)]);
    outside.mode_joint_laws.insert("A".into(), fixed(175.0));
    for i in [unknown, outside] {
        assert!(matches!(
            EnergyBalance::run(&i),
            Err(AnalysisError::InvalidInput(_))
        ));
    }
}
