//! RCS でのアンロードの推薬を、区間（フェーズ）の長さを通して手計算と比べる。

use super::tests::{input, maneuver};
use super::*;
use crate::aocs::RwUnloadingInput;
use crate::aocs::disturbance::{DisturbanceSpacecraft, FiringThruster, ThrustDisturbance};
use crate::aocs::rw_unloading::RwUnloadingRcsInput;
use crate::aocs::thrusters::Thruster;
use crate::aocs::wheels::RwWheel;
use crate::budget::UncountedReason;
use crate::power::testkit::{leo_timeline, nadir_pointing_z};
use crate::spec::{Analysis, Verdict};
use sat_astro::constants::G0;
use sat_astro::math::{Mat3, Vec3};
use sat_units::typed::{Fraction, Qty};

const DAY: f64 = 86_400.0;
const MASS: f64 = 10.0;

fn rcs_thruster(id: &str, position: Vec3, direction: Vec3) -> Thruster {
    Thruster {
        id: id.to_owned(),
        thrust: Qty::from_raw(0.01),
        isp: Qty::from_raw(200.0),
        position,
        direction,
    }
}

/// 機体の各軸 ±x・±y・±z のトルクを 1 本ずつが出す 6 本（腕 0.1 m、推力 10 mN、Isp 200 s）。
fn six_axis_rcs() -> Vec<Thruster> {
    [
        ("XP", Vec3::Y, Vec3::Z),
        ("XM", Vec3::Y, -Vec3::Z),
        ("YP", Vec3::Z, Vec3::X),
        ("YM", Vec3::Z, -Vec3::X),
        ("ZP", Vec3::X, Vec3::Y),
        ("ZM", Vec3::X, -Vec3::Y),
    ]
    .iter()
    .map(|(id, p, d)| rcs_thruster(id, *p * 0.1, *d))
    .collect()
}

/// 推力誤差だけが 1 µN·m で一定に溜まる機体（ナディア指向。軌道面の法線まわりで、慣性空間でも向きが変わらない）。
/// 10 mN のスラスタの推力の線が重心から 0.01 m ずれ、時間の 1 % 噴射する: τ = 0.01 N × 0.01 m × 0.01 = 1e-6 N·m。
fn rw_input(rcs: Option<Vec<Thruster>>) -> RwUnloadingInput {
    let firing = ThrustDisturbance {
        center_of_mass: Vec3::new(-0.01, 0.0, 0.0),
        firing: vec![FiringThruster {
            thruster: rcs_thruster("T", Vec3::new(0.0, 0.0, -0.1), Vec3::Z),
            firing_fraction: Fraction::new(0.01),
        }],
        eclipse_firing: None,
    };
    RwUnloadingInput {
        timeline: leo_timeline(nadir_pointing_z(), 2.0, 10.0),
        spacecraft: DisturbanceSpacecraft {
            inertia: Mat3::diagonal(Vec3::new(0.05, 0.05, 0.05)),
            aero: None,
            srp: None,
            geometry: None,
            residual_dipole: None,
            atmosphere: Default::default(),
            density_scale: None,
            thrust: Some(firing),
            joint_envelope: None,
        },
        wheels: [("RW_X", Vec3::X), ("RW_Y", Vec3::Y), ("RW_Z", Vec3::Z)]
            .iter()
            .map(|(id, axis)| RwWheel {
                id: (*id).to_owned(),
                axis: *axis,
                max_momentum: Qty::from_raw(0.02),
                max_torque: Qty::from_raw(0.002),
            })
            .collect(),
        usable_momentum_fraction: None,
        required_unload_interval: None,
        rcs: rcs.map(|thrusters| RwUnloadingRcsInput {
            thrusters,
            center_of_mass: Vec3::ZERO,
            mass: Qty::from_raw(MASS),
        }),
        joint_drive: None,
    }
}

fn leg(phase: &str, days: Option<f64>, rcs: Option<Vec<Thruster>>) -> UnloadingLeg {
    UnloadingLeg {
        phase: Some(phase.to_owned()),
        rw_unloading: rw_input(rcs),
        duration: days.map(|d| Qty::from_raw(d * DAY)),
    }
}

fn close(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} vs {b}");
}

/// 対角方向では 3 本のトルクをそれぞれ 1/√3 だけ使います。腕 0.1 m・Isp 200 s の推薬は軸方向の √3 倍です。
fn diagonal_propellant(momentum: f64) -> f64 {
    3.0_f64.sqrt() * momentum / (0.1 * 200.0 * G0)
}

/// 1e-6 N·m を 100 日: ΔH = 1e-6 × 100 × 86 400 = 8.64 N·m·s。
#[test]
fn hundred_days_of_a_micro_newton_metre_by_hand() {
    let out = unloading::contribution(&UnloadingInput {
        legs: vec![leg("CRUISE", Some(100.0), Some(six_axis_rcs()))],
    })
    .unwrap();
    let u = out.unloading.unwrap();
    close(u.dumped_momentum.value(), 8.64, 1e-6);
    let expect = diagonal_propellant(8.64);
    close(u.propellant.value(), expect, 1e-6);
    // ΔV 換算は 1 日分 v_e ln(m₀ / (m₀ − m_day)) に日数を掛ける（日数に比例とみなす。m_day = m / 100）
    let per_day = 200.0 * G0 * (MASS / (MASS - expect / 100.0)).ln();
    close(u.delta_v.value(), per_day * 100.0, 1e-6);
    let direction = u.legs[0].worst_direction.as_deref().unwrap();
    assert!(direction.contains('x') && direction.contains('y') && direction.contains('z'));
    assert!(out.checks.is_empty() && out.note.is_none());
}

#[test]
fn legs_add_and_a_leg_without_duration_is_listed_but_not_counted() {
    let out = unloading::contribution(&UnloadingInput {
        legs: vec![
            leg("A", Some(100.0), Some(six_axis_rcs())),
            leg("B", None, Some(six_axis_rcs())),
            leg("C", Some(50.0), Some(six_axis_rcs())),
        ],
    })
    .unwrap();
    let u = out.unloading.unwrap();
    assert_eq!(u.legs.len(), 3);
    assert!(u.legs[0].counted && !u.legs[1].counted && u.legs[2].counted);
    assert!(u.legs[1].propellant.is_none() && u.legs[1].duration.is_none());
    // 推薬は日数に比例する: 100 日 + 50 日 = 150 日分
    close(u.covered_duration.value(), 150.0 * DAY, 1e-12);
    close(u.propellant.value(), diagonal_propellant(1.5 * 8.64), 1e-6);
    close(
        u.propellant.value(),
        u.legs[0].propellant.unwrap().value() + u.legs[2].propellant.unwrap().value(),
        1e-12,
    );
    assert!(out.checks.is_empty());
}

#[test]
fn a_leg_without_a_thruster_for_the_direction_is_a_warning_not_a_zero() {
    let out = unloading::contribution(&UnloadingInput {
        legs: vec![
            leg("A", Some(100.0), Some(six_axis_rcs())),
            leg("B", Some(10.0), Some(six_axis_rcs()[..1].to_vec())),
        ],
    })
    .unwrap();
    let u = out.unloading.unwrap();
    assert!(u.legs[0].counted && !u.legs[1].counted);
    close(u.propellant.value(), diagonal_propellant(8.64), 1e-6);
    assert_eq!(out.checks.len(), 1);
    assert_eq!(out.checks[0].verdict, Verdict::Warning);
    assert!(out.checks[0].message.contains("Phase B"));
    // どの区間も捨てられなければ、足さずに理由
    let none = unloading::contribution(&UnloadingInput {
        legs: vec![leg("B", Some(10.0), Some(six_axis_rcs()[..1].to_vec()))],
    })
    .unwrap();
    assert!(none.unloading.is_none());
    assert_eq!(none.note, Some(UnloadingNote::NotUnloadable));
    assert_eq!(none.checks.len(), 1);
}

#[test]
fn no_duration_anywhere_and_no_thrusters_give_notes() {
    let no_duration = unloading::contribution(&UnloadingInput {
        legs: vec![leg("A", None, Some(six_axis_rcs()))],
    })
    .unwrap();
    assert_eq!(no_duration.note, Some(UnloadingNote::NoMissionDuration));
    // スラスタ（RCS）が無い（磁気トルカでのアンロード）→ 推薬の行は増えない
    let none = unloading::contribution(&UnloadingInput {
        legs: vec![leg("A", Some(100.0), None)],
    })
    .unwrap();
    assert!(none.unloading.is_none());
    assert_eq!(none.note, Some(UnloadingNote::NoRcs));
}

#[test]
fn dv_budget_total_and_margin_include_the_computed_unloading() {
    let mut i = input(vec![maneuver(
        "KEEP",
        DvCategory::Unloading,
        TransferMethod::Impulsive,
        550.0,
    )]);
    let written = DvBudget::run(&i).unwrap();
    let written_dv = written.rows[0].delta_v.value();
    assert!(!written.rows[0].includes_rcs_unloading);
    i.unloading = Some(UnloadingInput {
        legs: vec![leg("CRUISE", Some(100.0), Some(six_axis_rcs()))],
    });
    i.unloading_note = None;
    let out = DvBudget::run(&i).unwrap();
    let u = out.unloading.as_ref().unwrap();
    // 書かれたマヌーバがあれば、同じ区分の行で計算値が足される（置き換えない）
    let row = &out.rows[0];
    assert_eq!(row.category, DvCategory::Unloading);
    assert!(row.includes_rcs_unloading);
    close(row.delta_v.value(), written_dv + u.delta_v.value(), 1e-12);
    close(
        out.total.value(),
        written.total.value() + u.delta_v.value(),
        1e-12,
    );
    close(
        out.total_with_margin.value(),
        out.total.value() * (1.0 + out.margin.value()),
        1e-12,
    );
    assert!(out.unloading_note.is_none());
}

/// 対角方向で噴射する各ペアは別々のタンクから同じ流量を引きます。残る推薬 3 % を含めて `m/2 · 1.03` ずつ積みます。
/// RCS がタンクを名指さなければ、アンロードの推薬はどのタンクにも入りません。
#[test]
fn unloading_propellant_goes_to_the_tanks_the_firing_thrusters_name() {
    let mut i = input(vec![maneuver(
        "KEEP",
        DvCategory::Unloading,
        TransferMethod::Impulsive,
        550.0,
    )]);
    i.tanks[0].id = "MAIN".to_owned();
    let mut second = i.tanks[0].clone();
    second.id = "RCS_B".to_owned();
    let mut first = i.tanks[0].clone();
    first.id = "RCS_A".to_owned();
    i.tanks.extend([first, second]);
    // 同じ向きのスラスタを 2 本ずつにすると、トルクと流量が倍になり、噴射時間が半分になります。
    let doubled: Vec<Thruster> = six_axis_rcs()
        .into_iter()
        .flat_map(|t| {
            let twin = Thruster {
                id: format!("{}B", t.id),
                ..t.clone()
            };
            [t, twin]
        })
        .collect();
    i.unloading = Some(UnloadingInput {
        legs: vec![leg("CRUISE", Some(100.0), Some(doubled.clone()))],
    });
    i.unloading_note = None;
    let without = Propellant::run(&i).unwrap();
    assert_eq!(without.unloading_propellant.value(), 0.0);
    assert!(
        without
            .tanks
            .iter()
            .all(|t| t.unloading_propellant.value() == 0.0)
    );
    i.thruster_tanks = doubled
        .into_iter()
        .map(|t| {
            let tank = if t.id.ends_with('B') {
                "RCS_B"
            } else {
                "RCS_A"
            };
            (t.id, tank.to_owned())
        })
        .collect();
    let out = Propellant::run(&i).unwrap();
    let m = diagonal_propellant(8.64);
    let each = m / 2.0 * 1.03;
    for id in ["RCS_A", "RCS_B"] {
        let t = out.tanks.iter().find(|t| t.id == id).unwrap();
        close(t.unloading_propellant.value(), each, 1e-6);
        close(t.loaded.value(), each, 1e-6);
        assert_eq!(t.thrusters.len(), 6);
    }
    close(out.unloading_propellant.value(), m * 1.03, 1e-6);
    // 総量: マヌーバの分は変わらず、アンロードの積む分が足される
    let added = out.unloading_propellant.value();
    close(
        out.loaded_propellant.value(),
        without.loaded_propellant.value() + added,
        1e-12,
    );
    close(
        out.wet_mass.value(),
        without.wet_mass.value() + added,
        1e-12,
    );
    // 同じ推薬のタンクの必要量と余裕には、アンロードの分も入る。
    let group = &out.groups[0];
    let required = out.tanks.iter().map(|t| t.loaded.value()).sum::<f64>();
    let volume = required / 1000.0;
    close(group.required.value(), required, 1e-12);
    close(group.required_volume.unwrap().value(), volume, 1e-12);
    let check = group
        .checks
        .iter()
        .find(|c| c.key == "tank_volume")
        .unwrap();
    close(check.margin.unwrap(), 3.0e-3 / volume - 1.0, 1e-12);
    // RCS のスラスタはすべて RCS のタンクを使うので、主タンクはマヌーバの推薬だけです。
    let main = out.tanks.iter().find(|t| t.id == "MAIN").unwrap();
    assert_eq!(main.unloading_propellant.value(), 0.0);
}

/// 区間のどれにも期間が無ければ、タンクを名指すスラスタの推薬は 0 ではなく分からない。一部の区間だけに無ければ、残りの区間で数える。
#[test]
fn legs_without_any_duration_are_not_zero() {
    let mut i = without_unloading_inputs();
    i.unloading_note = None;
    let legs = |days: [Option<f64>; 2]| UnloadingInput {
        legs: vec![
            leg("A", days[0], Some(six_axis_rcs())),
            leg("B", days[1], Some(six_axis_rcs())),
        ],
    };
    i.unloading = Some(legs([None, None]));
    let u = Propellant::run(&i).unwrap().uncounted_load.unwrap();
    assert_eq!(
        (u.thrusters, u.tanks),
        (vec!["XP".into()], vec!["TANK".into()])
    );
    assert_eq!(u.reason, UncountedReason::NoDuration);
    i.unloading = Some(legs([None, Some(100.0)]));
    assert!(Propellant::run(&i).unwrap().uncounted_load.is_none());
}

/// 推薬の解析を計算できない（残る割合が範囲外）とき: アンロードの推薬が 0 と分かれば未算定にしない。0 でないか分からなければ未算定にする。
#[test]
fn a_failed_propellant_analysis_keeps_a_known_zero() {
    let mut i = without_unloading_inputs();
    i.residual_fraction = Some(sat_units::typed::Fraction::new(-1.0));
    assert!(Propellant::run(&i).is_err());
    let reason = |i: &PropulsionInput| i.uncounted_without_propellant().map(|u| u.reason);
    let unknown = Some(UncountedReason::PropellantNotComputed);
    assert_eq!(reason(&i), unknown);
    i.unloading_note = Some(UnloadingNote::NoRcs);
    assert_eq!(reason(&i), None);
    i.unloading_note = None;
    let legs = |days, rcs| UnloadingInput {
        legs: vec![leg("A", Some(days), rcs)],
    };
    // 期間が 0、または RCS を使わない区間だけなら 0
    i.unloading = Some(legs(0.0, Some(six_axis_rcs())));
    assert_eq!(reason(&i), None);
    i.unloading = Some(legs(100.0, None));
    assert_eq!(reason(&i), None);
    // 区間の推薬は求められても、積む推薬に数えられない
    i.unloading = Some(legs(100.0, Some(six_axis_rcs())));
    i.thruster_tanks = six_axis_rcs()
        .into_iter()
        .map(|t| (t.id, "TANK".to_owned()))
        .collect();
    assert_eq!(reason(&i), unknown);
}

/// スラスタ `XP` がタンクを名指すが、アンロードの入力が足りない設計。
fn without_unloading_inputs() -> PropulsionInput {
    let mut i = input(vec![maneuver(
        "KEEP",
        DvCategory::Unloading,
        TransferMethod::Impulsive,
        550.0,
    )]);
    i.thruster_tanks = [("XP".to_owned(), "TANK".to_owned())].into();
    i.unloading_note = Some(UnloadingNote::UnloadingInputsMissing);
    i
}

fn verdict_of(checks: &[crate::spec::Check], key: &str) -> Verdict {
    checks.iter().find(|c| c.key == key).unwrap().verdict
}

/// RCS のスラスタがタンクを名指しているのに、アンロードの入力が無ければ、推薬は数えずに出力へ残し、タンクの容積を適合にしない。
#[test]
fn a_named_tank_without_unloading_inputs_is_not_confirmed() {
    let out = Propellant::run(&without_unloading_inputs()).unwrap();
    assert_eq!(out.unloading_propellant.value(), 0.0);
    assert_eq!(verdict_of(&out.checks, "unloading_tank"), Verdict::Warning);
    let u = out.uncounted_load.as_ref().unwrap();
    assert_eq!(u.thrusters, ["XP"]);
    assert_eq!(u.tanks, ["TANK"]);
    assert_eq!(u.reason, UncountedReason::InputsMissing);
    // 1 L のタンクにマヌーバの推薬だけなら余裕は大きい（入力がそろっていれば ok）
    let volume = &out.groups[0].checks[0];
    assert_eq!(volume.key, "tank_volume");
    assert!(volume.margin.unwrap() > 0.0);
    assert_eq!(volume.verdict, Verdict::Warning);
}

/// マヌーバにも使うスラスタだけがタンクを名指すときも、RCS なら同じ（`thrusters` に載っていても見落とさない）。
/// マヌーバのスラスタだけがタンクを名指し、RCS が名指さないなら、アンロードの推薬は元からどのタンクにも数えない。
#[test]
fn a_thruster_shared_by_maneuvers_and_unloading_is_not_overlooked() {
    let mut i = without_unloading_inputs();
    i.thruster_tanks = [("CHEM".to_owned(), "TANK".to_owned())].into();
    let out = Propellant::run(&i).unwrap();
    assert!(out.uncounted_load.is_none() && out.checks.is_empty());
    i.rcs_with_tank = vec!["CHEM".to_owned()];
    let out = Propellant::run(&i).unwrap();
    assert_eq!(out.uncounted_load.as_ref().unwrap().thrusters, ["CHEM"]);
}

/// どの区間でも RCS を使わない（`NoRcs`）なら 0 で、分からないのではない。注意は残すが、判定は変えない。
#[test]
fn an_idle_rcs_is_zero_not_unknown() {
    let mut i = without_unloading_inputs();
    i.unloading_note = Some(UnloadingNote::NoRcs);
    let out = Propellant::run(&i).unwrap();
    assert!(out.uncounted_load.is_none() && out.uncounted_use.is_none());
    assert_eq!(verdict_of(&out.checks, "unloading_tank"), Verdict::Warning);
    assert_eq!(out.groups[0].checks[0].verdict, Verdict::Ok);
}

/// 100 日の区間 A は手計算どおり数え、捨てる向きのスラスタが無い区間 B は 0 とせずに名指しで残す。期間の無い区間 C は寄与 0。
#[test]
fn a_leg_that_cannot_unload_is_named() {
    let mut i = without_unloading_inputs();
    i.unloading_note = None;
    let only_x: Vec<Thruster> = six_axis_rcs().into_iter().take(1).collect();
    i.thruster_tanks = six_axis_rcs()
        .into_iter()
        .map(|t| (t.id, "TANK".to_owned()))
        .collect();
    i.unloading = Some(UnloadingInput {
        legs: vec![
            leg("A", Some(100.0), Some(six_axis_rcs())),
            leg("B", Some(10.0), Some(only_x.clone())),
            leg("C", None, Some(only_x)),
        ],
    });
    let out = Propellant::run(&i).unwrap();
    let expect = diagonal_propellant(8.64) * 1.03;
    close(out.unloading_propellant.value(), expect, 1e-6);
    let u = out.uncounted_load.as_ref().unwrap();
    assert_eq!(u.reason, UncountedReason::NotUnloadable);
    assert_eq!(u.uncounted_phases, ["B"]);
    assert!(u.message().contains("phase B"));
}

/// 長さ 0 の区間と、タンクを名指さない RCS だけを使う区間は、向きを満たせなくてもタンクの推薬に影響しない。
#[test]
fn legs_that_draw_nothing_from_the_tank_are_not_a_gap() {
    let mut i = without_unloading_inputs();
    i.unloading_note = None;
    let one =
        |id: &str| -> Vec<Thruster> { six_axis_rcs().into_iter().filter(|t| t.id == id).collect() };
    let mut run = |b: UnloadingLeg| {
        i.unloading = Some(UnloadingInput {
            legs: vec![leg("A", Some(100.0), Some(six_axis_rcs())), b],
        });
        Propellant::run(&i).unwrap().uncounted_load
    };
    // タンクを名指すのは XP だけ
    assert!(run(leg("B", Some(0.0), Some(one("XP")))).is_none());
    assert!(run(leg("B", Some(10.0), Some(one("YP")))).is_none());
    let gap = run(leg("B", Some(10.0), Some(one("XP")))).unwrap();
    assert_eq!(gap.thrusters, ["XP"]);
}

/// 搭載量を書いてあれば、積む推薬は書いた量なので質量は足りている。必要な量との余裕だけが確かめられない。
#[test]
fn a_written_load_keeps_the_mass_but_not_the_margin() {
    let mut i = without_unloading_inputs();
    i.tanks[0].loaded = Some(Qty::from_raw(0.9));
    let out = Propellant::run(&i).unwrap();
    assert!(out.uncounted_load.is_none());
    assert!(out.uncounted_use.is_some());
    let margin = out
        .checks
        .iter()
        .find(|c| c.key == "propellant_margin")
        .unwrap();
    assert!(margin.margin.unwrap() > 0.1);
    assert_eq!(margin.verdict, Verdict::Warning);
    assert!(margin.message.contains("Not confirmed"));
    let tank = out.checks.iter().find(|c| c.key == "unloading_tank");
    let text = &tank.unwrap().message;
    assert!(text.contains("written load") && !text.contains("may be higher"));
    assert_eq!(
        verdict_of(&out.groups[0].checks, "tank_volume"),
        Verdict::Ok
    );
}

/// 搭載量を書いたタンクと書いていないタンクが混ざるとき、書いていないタンクの分は積む推薬に足りない。文とスラスタもタンクごとに分ける。
#[test]
fn a_mixed_load_lacks_the_propellant_of_the_unwritten_tank() {
    let mut i = without_unloading_inputs();
    let mut second = i.tanks[0].clone();
    second.id = "RCS".into();
    second.propellant = Some("nitrogen".into());
    i.tanks[0].loaded = Some(Qty::from_raw(0.9));
    i.tanks.push(second);
    i.thruster_tanks = [
        ("XP".to_owned(), "TANK".to_owned()),
        ("YP".to_owned(), "RCS".to_owned()),
    ]
    .into();
    let out = Propellant::run(&i).unwrap();
    let used = out.uncounted_use.as_ref().unwrap();
    assert_eq!(
        (used.thrusters[0].as_str(), used.tanks[0].as_str()),
        ("XP", "TANK")
    );
    assert_eq!((used.thrusters.len(), used.tanks.len()), (1, 1));
    let load = out.uncounted_load.as_ref().unwrap();
    assert_eq!(
        (load.thrusters.as_slice(), load.tanks.as_slice()),
        (&["YP".to_owned()][..], &["RCS".to_owned()][..])
    );
    let text: Vec<&str> = out
        .checks
        .iter()
        .filter(|c| c.key == "unloading_tank")
        .map(|c| c.message.as_str())
        .collect();
    assert_eq!(text.len(), 2);
    assert!(text[0].contains("in tank RCS (") && text[0].contains("may be higher"));
    assert!(text[1].contains("from tank TANK ") && text[1].contains("written load"));
    // 求められない区間も、そのタンクを使うものだけを挙げる
    let one =
        |id: &str| -> Vec<Thruster> { six_axis_rcs().into_iter().filter(|t| t.id == id).collect() };
    let mut by_leg = i.clone();
    by_leg.unloading_note = None;
    by_leg.unloading = Some(UnloadingInput {
        legs: vec![
            leg("A", Some(10.0), Some(one("XP"))),
            leg("B", Some(10.0), Some(one("YP"))),
        ],
    });
    let out = Propellant::run(&by_leg).unwrap();
    assert_eq!(out.uncounted_use.unwrap().uncounted_phases, ["A"]);
    assert_eq!(out.uncounted_load.unwrap().uncounted_phases, ["B"]);
    // 空のタンクは 0 kg と書けば、質量は決まる。数えた使う量が 0 のタンクも、余裕は確かめられない
    i.tanks[1].loaded = Some(Qty::from_raw(0.0));
    let out = Propellant::run(&i).unwrap();
    assert!(out.uncounted_load.is_none() && out.uncounted_use.is_some());
    let margins = out.checks.iter().filter(|c| c.key == "propellant_margin");
    let held: Vec<_> = margins.map(|c| c.verdict).collect();
    assert_eq!(held, [Verdict::Warning, Verdict::Warning]);
}

#[test]
fn unloading_reports_daily_propellant_exceeding_spacecraft_mass() {
    let mut event = leg("CRUISE", Some(1.0), Some(six_axis_rcs()));
    let rcs = event.rw_unloading.rcs.as_mut().unwrap();
    rcs.mass = Qty::from_raw(0.0005);
    assert!(diagonal_propellant(0.0864) > rcs.mass.value());
    let out = unloading::contribution(&UnloadingInput { legs: vec![event] }).unwrap();
    assert!(out.unloading.is_none());
    assert_eq!(out.checks[0].verdict, Verdict::Warning);
    assert!(
        out.checks[0].message.contains("spacecraft mass"),
        "{:?}",
        out.checks
    );
}
