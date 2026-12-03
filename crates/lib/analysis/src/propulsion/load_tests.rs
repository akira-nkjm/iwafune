//! 書いた搭載量（`PropellantTank::loaded`）を、ロケット方程式の手計算と比べる。
//!
//! 共通の設定: 乾燥 10 kg、化学推進 CHEM（220 s）、1 L・1000 kg/m³ のタンク（容量 1 kg）、直接書いた ΔV のマヌーバ A（20 m/s）・B（30 m/s）、
//! 既定のマージン 0.10（設計の ΔV は 22・33 m/s）と残る割合 0.03。

use super::tests::{DRY, input, maneuver};
use super::*;
use crate::spec::{Analysis, Check, Verdict};
use sat_astro::rocket::exhaust_velocity;
use sat_units::typed::Qty;

fn close(a: f64, b: f64, tol: f64) {
    assert!(
        (a - b).abs() <= tol,
        "difference between {a} and {b} exceeds {tol}"
    );
}

/// 書いた ΔV `dv` [m/s] のマヌーバ（軌道は変えない）をスラスタ `thruster` で。
fn burn(id: &str, thruster: &str, dv: f64) -> ManeuverInput {
    ManeuverInput {
        delta_v: Some(Qty::from_raw(dv)),
        target: OrbitTarget::default(),
        thruster: Some(thruster.to_owned()),
        ..maneuver(
            id,
            DvCategory::StationKeeping,
            TransferMethod::Impulsive,
            0.0,
        )
    }
}

/// マヌーバ A・B と、書いた搭載量 `load` [kg] のタンク 1 つ。
fn written(load: f64) -> PropulsionInput {
    let mut i = input(vec![burn("A", "CHEM", 20.0), burn("B", "CHEM", 30.0)]);
    i.tanks[0].loaded = Some(Qty::from_raw(load));
    i
}

fn check<'a>(checks: &'a [Check], key: &str) -> Option<&'a Check> {
    checks.iter().find(|c| c.key == key)
}

/// 搭載量 0.8 kg を手計算: 設計の ΔV は 22・33 m/s。`m0 = 10.8`、`m1 = m0 e^(−22/v_e)`、`m2 = m1 e^(−33/v_e)`。
/// 各マヌーバの推薬は質量の差、タンクの残りは搭載量から引いていく。残留は 0.03 × 使った量、余りは残り − 残留。
#[test]
fn a_written_load_is_drawn_down_maneuver_by_maneuver() {
    let out = Propellant::run(&written(0.8)).unwrap();
    let ve = exhaust_velocity(220.0);
    let m0 = DRY + 0.8;
    let m1 = m0 * (-22.0 / ve).exp();
    let m2 = m1 * (-33.0 / ve).exp();
    let (pa, pb) = (m0 - m1, m1 - m2);
    assert_eq!(out.load_basis, LoadBasis::Written);
    close(out.wet_mass.value(), m0, 1e-12);
    close(out.loaded_propellant.value(), 0.8, 1e-12);
    close(out.usable_propellant.value(), pa + pb, 1e-12);
    let [a, b] = [&out.maneuver_draws[0], &out.maneuver_draws[1]];
    close(a.mass_before.value(), m0, 1e-12);
    close(a.mass_after.value(), m1, 1e-12);
    close(a.drawn_propellant.value(), pa, 1e-12);
    close(a.tanks[0].drawn_propellant.value(), pa, 1e-12);
    close(a.tanks[0].remaining_propellant.value(), 0.8 - pa, 1e-12);
    close(b.mass_before.value(), m1, 1e-12);
    close(
        b.tanks[0].remaining_propellant.value(),
        0.8 - pa - pb,
        1e-12,
    );
    // 終わりの質量 = 乾燥 + 残り
    close(b.mass_after.value(), DRY + 0.8 - pa - pb, 1e-12);
    let t = &out.tanks[0];
    close(t.used_propellant.value(), pa + pb, 1e-12);
    close(t.remaining_propellant.value(), 0.8 - pa - pb, 1e-12);
    close(t.residual_propellant.value(), 0.03 * (pa + pb), 1e-12);
    close(t.usable_surplus.value(), 0.8 - 1.03 * (pa + pb), 1e-12);
    close(t.fill_ratio.unwrap().value(), 0.8, 1e-12);
    close(out.residual_propellant.value(), 0.03 * (pa + pb), 1e-12);
    // 余りがもたらす ΔV = v_e ln(m_before / m_after)。m_before は列の終わりの質量（乾燥 + 残り）
    let surplus = 0.8 - 1.03 * (pa + pb);
    let m_end = DRY + 0.8 - pa - pb;
    let g = &out.groups[0];
    close(g.usable_surplus.value(), surplus, 1e-12);
    close(
        g.surplus_delta_v.unwrap().value(),
        ve * (m_end / (m_end - surplus)).ln(),
        1e-9,
    );
    // 余裕 = 搭載量 / (1.03 × 使った量) − 1 は大きく、警告も違反も無い
    let margin = check(&out.checks, "propellant_margin").unwrap();
    assert_eq!(margin.verdict, Verdict::Ok);
    close(margin.margin.unwrap(), 0.8 / (1.03 * (pa + pb)) - 1.0, 1e-9);
    assert!(check(&out.checks, "propellant_exhausted").is_none());
}

/// 公称の列（`propulsion.maneuvers`）も同じ乾燥 + 書いた搭載量から始まり、ΔV は書いた値（20・30 m/s）。
#[test]
fn the_nominal_sequence_starts_from_the_same_loaded_mass() {
    let out = Maneuvers::run(&written(0.8)).unwrap();
    let ve = exhaust_velocity(220.0);
    close(out.initial_mass.value(), 10.8, 1e-12);
    close(
        out.maneuvers[1].mass_after.value(),
        10.8 * (-50.0 / ve).exp(),
        1e-12,
    );
}

/// 極限: 書いた搭載量を、書かないときの積む量にそろえると、使った量・質量・残りは書かないときの結果に一致する（残る = 残留）。
/// 書かないときの初期質量は 1e-12 の相対の収束で決まるので、差はその程度（1e-10 で比べる）。
#[test]
fn writing_the_required_load_reproduces_the_required_result() {
    let base = input(vec![burn("A", "CHEM", 20.0), burn("B", "CHEM", 30.0)]);
    let req = Propellant::run(&base).unwrap();
    assert_eq!(req.load_basis, LoadBasis::Required);
    let mut w = base.clone();
    w.tanks[0].loaded = Some(req.loaded_propellant);
    let out = Propellant::run(&w).unwrap();
    close(out.wet_mass.value(), req.wet_mass.value(), 1e-10);
    close(
        out.usable_propellant.value(),
        req.usable_propellant.value(),
        1e-10,
    );
    close(
        out.residual_propellant.value(),
        req.residual_propellant.value(),
        1e-10,
    );
    close(
        out.remaining_propellant.value(),
        req.residual_propellant.value(),
        1e-10,
    );
    close(out.usable_surplus.value(), 0.0, 1e-10);
    for (a, b) in out.maneuver_draws.iter().zip(&req.maneuver_draws) {
        close(a.mass_before.value(), b.mass_before.value(), 1e-10);
        close(a.mass_after.value(), b.mass_after.value(), 1e-10);
    }
    // 書かないときは余りが 0（残り = 残留）
    close(req.usable_surplus.value(), 0.0, 0.0);
    assert!(check(&out.checks, "propellant_exhausted").is_none());
}

/// 足りない搭載量 0.15 kg: A は完了し（`1.03 m_pA = 0.106 < 0.15`）、B で 0.15 を超える。足りない量は `1.03 (m_pA + m_pB) − 0.15`。
#[test]
fn a_short_load_names_the_first_maneuver_that_cannot_complete() {
    let out = Propellant::run(&written(0.15)).unwrap();
    let ve = exhaust_velocity(220.0);
    let m0 = DRY + 0.15;
    let m1 = m0 * (-22.0 / ve).exp();
    let m2 = m1 * (-33.0 / ve).exp();
    let (pa, pb) = (m0 - m1, m1 - m2);
    assert!(1.03 * pa < 0.15 && 1.03 * (pa + pb) > 0.15);
    let shortfall = 1.03 * (pa + pb) - 0.15;
    let c = check(&out.checks, "propellant_exhausted").unwrap();
    assert_eq!(c.verdict, Verdict::Violation);
    assert!(
        c.message.starts_with("Maneuver B cannot be completed"),
        "{}",
        c.message
    );
    let text = crate::spec::quantity_text::<sat_units::typed::Mass>(shortfall);
    assert!(c.message.contains(&text), "{} / {text}", c.message);
    close(out.tanks[0].usable_surplus.value(), -shortfall, 1e-12);
}

/// 容量（1 kg）を超える搭載量 1.2 kg は容積の違反（容量 / 搭載量 − 1 = −1/6）。密度が無ければ警告（容積は判定しない）。
#[test]
fn a_load_above_the_capacity_is_a_violation() {
    let out = Propellant::run(&written(1.2)).unwrap();
    let c = check(&out.groups[0].checks, "tank_volume").unwrap();
    assert_eq!(c.verdict, Verdict::Violation);
    close(c.margin.unwrap(), 1.0 / 1.2 - 1.0, 1e-12);
    assert!(c.message.contains("loaded"), "{}", c.message);
    close(out.groups[0].fill_ratio.unwrap().value(), 1.2, 1e-12);
    let mut i = written(0.8);
    i.tanks[0].density = None;
    let out = Propellant::run(&i).unwrap();
    assert_eq!(
        check(&out.groups[0].checks, "density").unwrap().verdict,
        Verdict::Warning
    );
    assert!(out.tanks[0].fill_ratio.is_none());
}

/// 2 つのタンクとそれぞれを名指すスラスタ: A（CHEM, 220 s）は T1 から、B（CHEM2, 300 s）は T2 から引く。
#[test]
fn thrusters_naming_tanks_draw_from_their_own_tank() {
    let mut i = input(vec![burn("A", "CHEM", 20.0), burn("B", "CHEM2", 30.0)]);
    let mut chem2 = i.thrusters[0].clone();
    chem2.id = "CHEM2".to_owned();
    chem2.isp = Qty::from_raw(300.0);
    i.thrusters.push(chem2);
    i.tanks[0].id = "T1".to_owned();
    let mut t2 = i.tanks[0].clone();
    t2.id = "T2".to_owned();
    i.tanks.push(t2);
    i.tanks[0].loaded = Some(Qty::from_raw(0.5));
    i.tanks[1].loaded = Some(Qty::from_raw(0.4));
    i.thruster_tanks.insert("CHEM".to_owned(), "T1".to_owned());
    i.thruster_tanks.insert("CHEM2".to_owned(), "T2".to_owned());
    let out = Propellant::run(&i).unwrap();
    let (v1, v2) = (exhaust_velocity(220.0), exhaust_velocity(300.0));
    let m0 = DRY + 0.9;
    let m1 = m0 * (-22.0 / v1).exp();
    let m2 = m1 * (-33.0 / v2).exp();
    let [a, b] = [&out.maneuver_draws[0], &out.maneuver_draws[1]];
    assert_eq!(a.tanks.len(), 1);
    assert_eq!(a.tanks[0].tank, "T1");
    close(a.tanks[0].drawn_propellant.value(), m0 - m1, 1e-12);
    close(
        a.tanks[0].remaining_propellant.value(),
        0.5 - (m0 - m1),
        1e-12,
    );
    assert_eq!(b.tanks.len(), 1);
    assert_eq!(b.tanks[0].tank, "T2");
    close(b.tanks[0].drawn_propellant.value(), m1 - m2, 1e-12);
    close(
        b.tanks[0].remaining_propellant.value(),
        0.4 - (m1 - m2),
        1e-12,
    );
    close(out.tanks[0].used_propellant.value(), m0 - m1, 1e-12);
    close(out.tanks[1].used_propellant.value(), m1 - m2, 1e-12);
    close(out.loaded_propellant.value(), 0.9, 1e-12);
}

/// 名指さないスラスタは、同じ推薬のタンクから容積の比（1 : 3）で引く。
#[test]
fn an_unnamed_thruster_draws_by_volume_from_the_tanks() {
    let mut i = input(vec![burn("A", "CHEM", 20.0)]);
    i.tanks[0].id = "T1".to_owned();
    let mut t2 = i.tanks[0].clone();
    t2.id = "T2".to_owned();
    t2.volume = Qty::from_raw(3e-3);
    i.tanks.push(t2);
    i.tanks[0].loaded = Some(Qty::from_raw(0.2));
    i.tanks[1].loaded = Some(Qty::from_raw(0.6));
    let out = Propellant::run(&i).unwrap();
    let pa = out.maneuver_draws[0].drawn_propellant.value();
    let d = &out.maneuver_draws[0].tanks;
    close(d[0].drawn_propellant.value(), 0.25 * pa, 1e-12);
    close(d[1].drawn_propellant.value(), 0.75 * pa, 1e-12);
    close(d[1].remaining_propellant.value(), 0.6 - 0.75 * pa, 1e-12);
}

/// 書いたタンクと書かないタンクが混ざると、推薬が要る書かないタンクは違反（空は 0 と書く）。
#[test]
fn a_tank_without_a_written_load_next_to_a_written_one_is_refused() {
    let mut i = input(vec![burn("A", "CHEM", 20.0)]);
    i.tanks[0].id = "T1".to_owned();
    let mut t2 = i.tanks[0].clone();
    t2.id = "T2".to_owned();
    i.tanks.push(t2);
    i.tanks[0].loaded = Some(Qty::from_raw(0.5));
    let out = Propellant::run(&i).unwrap();
    let c = check(&out.checks, "load_unwritten").unwrap();
    assert_eq!(c.verdict, Verdict::Violation);
    assert!(c.message.contains("T2"), "{}", c.message);
}

/// 書かなければこれまでどおり: 搭載量は必要な量、余りは 0、残りは残留。
#[test]
fn without_a_written_load_the_load_is_the_required_one() {
    let out = Propellant::run(&input(vec![burn("A", "CHEM", 20.0)])).unwrap();
    assert_eq!(out.load_basis, LoadBasis::Required);
    assert_eq!(out.tanks[0].load_basis, LoadBasis::Required);
    assert_eq!(out.usable_surplus.value(), 0.0);
    close(
        out.remaining_propellant.value(),
        out.residual_propellant.value(),
        1e-10,
    );
    assert!(check(&out.checks, "propellant_margin").is_none());
}
