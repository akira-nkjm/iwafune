//! 噴射の仕方 → 電力収支の負荷のかけ方を、モードの消費電力の手計算と比べる。

use super::*;
use crate::modes::{ModeDef, Redundancy, StateAssignment, StateValues};
use crate::power::energy_balance::{EnergyBalanceBattery, LoadGrowth};
use crate::power::mode_load::{ModeLoadInput, ModeLoadPart};
use crate::power::solar::{SolarArray, SolarLife, SolarPanel};
use crate::power::testkit::{leo_timeline, sun_pointing_z};
use sat_astro::math::Vec3;
use std::collections::BTreeMap;

fn part(id: &str, w: f64) -> ModeLoadPart {
    ModeLoadPart {
        id: id.to_owned(),
        label: String::new(),
        group: String::new(),
        count: 1,
        power: StateValues {
            default: None,
            by_state: [("on".to_owned(), Qty::from_raw(w))].into(),
        },
        growth_margin: Some(Fraction::new(0.0)),
        redundancy: Redundancy::None,
        states: Vec::new(),
    }
}

fn mode(id: &str, parts: &[&str]) -> ModeDef {
    ModeDef {
        id: id.to_owned(),
        label: String::new(),
        assignments: parts
            .iter()
            .map(|p| StateAssignment {
                part: (*p).to_owned(),
                state: "on".to_owned(),
                duty: Default::default(),
                active: None,
                spare_state: None,
            })
            .collect(),
        eclipse: Vec::new(),
    }
}

/// 太陽指向の +Z 面 1 m²、電池 100 Wh。基本のモード BASE は OBC 2 W、噴射のモード THRUST は OBC 2 W + EPT 30 W。
fn input(base: Option<&str>) -> EnergyBalanceInput {
    EnergyBalanceInput {
        timeline: leo_timeline(sun_pointing_z(), 2.0, 10.0),
        array: SolarArray {
            albedo: None,
            panels: vec![SolarPanel {
                id: "PZ".to_owned(),
                area: Qty::from_raw(1.0),
                cell_efficiency: Fraction::new(0.3),
                packing_factor: Some(Fraction::new(1.0)),
                eol_factor: Some(Fraction::new(0.8)),
                normal: Vec3::Z,
            }],
            solar_flux: Some(Qty::from_raw(1361.0)),
            conversion_efficiency: None,
            shadowing: None,
            joints: Vec::new(),
        },
        life: Some(SolarLife::Bol),
        batteries: vec![EnergyBalanceBattery {
            capacity: Qty::from_raw(360_000.0),
            voltage: Qty::from_raw(8.0),
            charge_efficiency: Some(Fraction::new(0.9)),
            discharge_efficiency: Some(Fraction::new(0.95)),
            initial_soc: Some(1.0),
            dod_limit: Fraction::new(0.3),
            max_charge_power: None,
        }],
        loads: ModeLoadInput {
            parts: vec![part("OBC", 2.0), part("EPT", 30.0)],
            modes: vec![mode("BASE", &["OBC"]), mode("THRUST", &["OBC", "EPT"])],
            default_growth_margin: Some(Fraction::new(0.0)),
        },
        load_growth: Some(LoadGrowth::Included),
        eclipse_load_threshold: None,
        cases: Vec::new(),
        sequence: Vec::new(),
        sequence_timing: Default::default(),
        base_mode: base.map(str::to_owned),
        mode_attitudes: BTreeMap::new(),
        mode_joint_laws: BTreeMap::new(),
    }
}

fn thrust(sunlit_only: bool, duty: Option<f64>) -> ThrustLoad {
    ThrustLoad {
        maneuver: "RAISE".to_owned(),
        mode: "THRUST".to_owned(),
        sunlit_only: Some(sunlit_only),
        duty: duty.map(Fraction::new),
    }
}

fn run(base: Option<&str>, t: ThrustLoad) -> Result<ThrustBalanceResult, AnalysisError> {
    let out = ThrustBalance::run(&ThrustBalanceInput {
        balance: input(base),
        thrusts: vec![t],
    })?;
    Ok(out.thrusts.into_iter().next().unwrap())
}

#[test]
fn sunlit_only_fires_in_sunlight_and_rests_in_eclipse() {
    let r = run(Some("BASE"), thrust(true, None)).unwrap();
    assert!((r.balance.load_sunlit.value() - 32.0).abs() < 1e-9);
    assert!((r.balance.load_eclipse.value() - 2.0).abs() < 1e-9);
    assert_eq!(r.base_mode.as_deref(), Some("BASE"));
    assert_eq!(r.balance.id, "RAISE");
    // 日陰で噴き続けると日陰の負荷は 32 W、DoD は深い
    let all = run(None, thrust(false, None)).unwrap();
    assert!((all.balance.load_eclipse.value() - 32.0).abs() < 1e-9);
    assert!(all.balance.max_dod.value() > r.balance.max_dod.value());
}

#[test]
fn duty_averages_the_load_at_each_sample() {
    // デューティ 0.5: 軌道平均の負荷 = 0.5 × 32 + 0.5 × 2 = 17 W
    let r = run(Some("BASE"), thrust(false, Some(0.5))).unwrap();
    let avg = r.balance.orbit_average_load.value();
    assert!((avg - 17.0).abs() < 1e-9, "{avg}");
    assert_eq!(r.note, Some(ThrustBalanceNote::DutyAveraged));
    assert_eq!(r.balance.id, "RAISE");
}

#[test]
fn a_base_mode_is_needed_when_the_thruster_rests() {
    assert!(run(None, thrust(true, None)).is_err());
    assert!(run(Some("BASE"), thrust(false, Some(1.5))).is_err());
}

/// 手計算: 固定の関節で +Z のパネルを X まわりに 90° 回すと法線は R(X, 90°)·Z = −Y で、太陽指向の +Z の太陽に対して
/// 縁を向け、発電は 0。関節の無いときは日照中ずっと 408.3 W。噴射の結果の最上位に注意 `joint_pose` が付く。
#[test]
fn a_fixed_joint_that_turns_the_panel_edge_on_removes_the_generation() {
    use crate::power::solar::{SolarJoint, SolarJointLaw};
    let t = ThrustLoad {
        maneuver: "RAISE".to_owned(),
        mode: "THRUST".to_owned(),
        sunlit_only: Some(true),
        duty: None,
    };
    let plain = ThrustBalance::run(&ThrustBalanceInput {
        balance: input(Some("BASE")),
        thrusts: vec![t.clone()],
    })
    .unwrap();
    assert!(plain.checks.is_empty());
    assert!(plain.thrusts[0].balance.orbit_average_generation.value() > 100.0);
    let mut balance = input(Some("BASE"));
    balance.array.joints.push(SolarJoint {
        id: "DRIVE".to_owned(),
        parent: None,
        axis: Vec3::X,
        law: SolarJointLaw::Fixed {
            angle: Qty::from_raw(std::f64::consts::FRAC_PI_2),
        },
        range: None,
        max_rate: None,
        panels: vec!["PZ".to_owned()],
        motion: None,
    });
    let turned = ThrustBalance::run(&ThrustBalanceInput {
        balance,
        thrusts: vec![t],
    })
    .unwrap();
    assert!(
        turned.thrusts[0]
            .balance
            .orbit_average_generation
            .value()
            .abs()
            < 1e-9
    );
    assert_eq!(turned.checks[0].key, "joint_pose");
}

#[test]
fn partial_duty_counts_firing_load_during_eclipse() {
    let mut balance = input(Some("BASE"));
    balance.batteries[0].dod_limit = Fraction::new(0.02);
    let out = ThrustBalance::run(&ThrustBalanceInput {
        balance,
        thrusts: vec![thrust(false, Some(0.1))],
    })
    .unwrap();
    let result = &out.thrusts[0].balance;

    // 休止 2 W、噴射 32 W、デューティ 10 % なら蝕中の平均負荷は 5 W。
    assert!(
        (result.load_eclipse.value() - 5.0).abs() < 1e-9,
        "{}",
        result.load_eclipse.value()
    );
    assert!(
        result
            .checks
            .iter()
            .any(|c| c.key == "dod" && c.verdict == crate::spec::Verdict::Violation)
    );
}

#[test]
fn firing_uses_the_mode_attitude_with_or_without_a_sunlight_constraint() {
    use sat_astro::attitude::AttitudeLaw;
    let mut balance = input(Some("BASE"));
    balance.timeline.attitude = AttitudeLaw::SunPointing {
        axis: -Vec3::Z,
        secondary: Vec3::X,
        reference: None,
    };
    balance
        .mode_attitudes
        .insert("THRUST".into(), sun_pointing_z());
    let out = ThrustBalance::run(&ThrustBalanceInput {
        balance,
        thrusts: vec![
            thrust(false, None),
            thrust(true, None),
            thrust(false, Some(0.99)),
        ],
    })
    .unwrap();
    for (result, firing_share) in out.thrusts.iter().zip([1.0, 1.0, 0.99]) {
        let series = &result.balance.series;
        let generation = series
            .channels
            .iter()
            .find(|c| c.key == "generation")
            .unwrap();
        // 日照中のサンプルでは噴射モードの +Z 面に垂直入射し、1361 × 1 × 0.3 W。
        assert!((generation.values[0] - firing_share * 408.3).abs() < 1e-9);
        let panel = series
            .channels
            .iter()
            .find(|c| c.key == "panel:PZ")
            .unwrap();
        assert_eq!(panel.values[0], generation.values[0]);
    }
}
