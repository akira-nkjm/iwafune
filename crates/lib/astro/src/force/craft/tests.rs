use super::*;
use crate::constants::{AU, C_LIGHT, R_EARTH, SOLAR_CONSTANT};
use crate::ephem::{Body, position_eci_m};
use crate::force::{ELEMENT_ORBIT_ZONAL_DEGREE, acceleration_breakdown};
use crate::math::Vec3;
use crate::state::OrbitState;
use crate::time::Epoch;

fn craft() -> CraftValues {
    CraftValues {
        mass_kg: Some(8.0),
        drag_area_m2: Some(0.06),
        drag_coefficient: Some(2.2),
        srp_area_m2: Some(0.09),
        reflectivity: Some(1.3),
    }
}

fn build(central: CentralBody, craft: &CraftValues) -> ElementOrbitForces {
    ForceConfig::element_orbit_with_craft(central, ELEMENT_ORBIT_ZONAL_DEGREE, craft)
        .expect("forces")
}

/// 値がそろえば、抗力と太陽輻射圧は設計の値（面積 / 質量・Cd・Cr）で入り、外す力は無い。重力と第三体は既定のまま。
#[test]
fn with_every_value_drag_and_srp_carry_the_craft_numbers() {
    let f = build(CentralBody::Earth, &craft());
    assert!(f.left_out.is_empty());
    let drag = f.forces.drag.expect("drag");
    assert_eq!(drag.cd, 2.2);
    assert_eq!(drag.area_to_mass, 0.06 / 8.0);
    let srp = f.forces.srp.expect("srp");
    assert_eq!(srp.cr, 1.3);
    assert_eq!(srp.area_to_mass, 0.09 / 8.0);
    let plain = ForceConfig::element_orbit_defaults(CentralBody::Earth, 2).expect("plain");
    assert_eq!(
        (f.forces.gravity, &f.forces.third_bodies),
        (plain.gravity, &plain.third_bodies)
    );
    assert_eq!(
        f.forces.describe(),
        "J2 gravity, third bodies Sun and Moon, atmospheric drag, solar radiation pressure"
    );
}

/// 抗力の面積が無ければ抗力だけが外れ、太陽輻射圧は残る（理由つき）。
#[test]
fn without_the_drag_area_only_drag_is_left_out() {
    let f = build(
        CentralBody::Earth,
        &CraftValues {
            drag_area_m2: None,
            ..craft()
        },
    );
    assert!(f.forces.drag.is_none() && f.forces.srp.is_some());
    assert_eq!(
        f.left_out,
        vec![LeftOutForce {
            term: ForceTerm::Drag,
            reason: LeftOutReason::NoDragArea
        }]
    );
    assert_eq!(f.left_out[0].reason.text(), "no drag area");
}

/// 質量が無ければ両方が外れ、重力と第三体だけの既定に戻る。
#[test]
fn without_the_mass_both_are_left_out() {
    let f = build(
        CentralBody::Earth,
        &CraftValues {
            mass_kg: None,
            ..craft()
        },
    );
    let plain = ForceConfig::element_orbit_defaults(CentralBody::Earth, 2).expect("plain");
    assert_eq!(f.forces, plain);
    let reasons: Vec<_> = f.left_out.iter().map(|l| (l.term, l.reason)).collect();
    assert_eq!(
        reasons,
        vec![
            (ForceTerm::Drag, LeftOutReason::NoMass),
            (ForceTerm::SolarRadiationPressure, LeftOutReason::NoMass)
        ]
    );
}

/// 大気のモデルが無い天体（月）の周回は、抗力を外すだけで誤りにしない。太陽輻射圧は残る。
#[test]
fn around_a_body_without_an_atmosphere_model_drag_is_left_out_without_error() {
    let f = build(CentralBody::Moon, &craft());
    assert!(f.forces.drag.is_none() && f.forces.srp.is_some());
    assert_eq!(f.left_out.len(), 1);
    assert_eq!(f.left_out[0].reason, LeftOutReason::NotEarth);
}

/// 太陽輻射圧の加速度は 太陽光の圧力 × Cr × A/m（1 AU で SOLAR_CONSTANT / c = 4.54e-6 N/m²）。手計算の値と一致する。
#[test]
fn the_srp_acceleration_is_pressure_times_cr_area_over_mass() {
    let f = build(CentralBody::Earth, &craft());
    let epoch = Epoch::parse("2027-04-01T00:00:00Z").expect("epoch");
    let r_sun = position_eci_m(Body::Sun, epoch);
    let lit = r_sun.normalized().expect("sun") * (R_EARTH + 550e3);
    let state = OrbitState {
        r_eci: lit,
        v_eci: Vec3::ZERO,
    };
    let srp = acceleration_breakdown(&f.forces, epoch, &state)
        .into_iter()
        .find(|(t, _)| *t == ForceTerm::SolarRadiationPressure)
        .expect("srp term")
        .1;
    // 手計算: P(1 AU) · Cr · A/m に、太陽距離の逆二乗を掛ける
    let at_one_au = SOLAR_CONSTANT / C_LIGHT * 1.3 * (0.09 / 8.0);
    let want = at_one_au * (AU / (r_sun - lit).norm()).powi(2);
    assert!(
        (srp.norm() / want - 1.0).abs() < 1e-12,
        "{} {}",
        srp.norm(),
        want
    );
    assert!((at_one_au - 4.54e-6 * 1.3 * 0.09 / 8.0).abs() < 0.01e-6 * 1.3 * 0.09 / 8.0);
}

/// 係数を渡さなければ既定値（Cd 2.2、Cr 1.3）を当てる。書いた係数はそのまま。
#[test]
fn missing_coefficients_take_the_single_default() {
    let bare = CraftValues {
        drag_coefficient: None,
        reflectivity: None,
        ..craft()
    };
    let f = build(CentralBody::Earth, &bare).forces;
    assert_eq!(f.drag.expect("drag").cd, DEFAULT_DRAG_COEFFICIENT);
    assert_eq!(f.srp.expect("srp").cr, DEFAULT_REFLECTIVITY_COEFFICIENT);
    assert_eq!(
        (DEFAULT_DRAG_COEFFICIENT, DEFAULT_REFLECTIVITY_COEFFICIENT),
        (2.2, 1.3)
    );
    let written = CraftValues {
        drag_coefficient: Some(2.5),
        reflectivity: Some(1.8),
        ..craft()
    };
    let f = build(CentralBody::Earth, &written).forces;
    assert_eq!(
        (f.drag.expect("drag").cd, f.srp.expect("srp").cr),
        (2.5, 1.8)
    );
}
