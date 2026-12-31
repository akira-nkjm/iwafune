//! 手計算: 赤道の円軌道・赤道の局・地心指向では、局の方向は機体の x-z 面の中にあり、y 軸の関節 1 つで厳密に向く。
//! 緯度のある局では、面から外れる角度がそのままずれになる。

use super::*;
use crate::joint::{SolarJointLaw, SolarJointRange};
use crate::power::testkit::nadir_pointing_z;
use sat_astro::constants::R_EARTH;
use sat_astro::ephem::CentralBody;
use sat_astro::orbit::{OrbitSpec, Propagator};
use sat_astro::time::Epoch;

const ALTITUDE: f64 = 500e3;

/// 緯度 `lat_deg` の局 1 つを、y 軸の関節に載せた +Z のアンテナで追う（最低仰角 10°、半値全幅 20°、1 周あまりを 5 s 刻み）。
fn antenna(lat_deg: f64) -> AntennaPointing {
    let stations = vec![GroundStation::with_defaults(
        "GS".to_owned(),
        Qty::from_raw(lat_deg.to_radians()),
        Qty::from_raw(1.0),
        None,
        Some(Qty::from_raw(10f64.to_radians())),
    )];
    let mut orbit = OrbitSpec::circular_about(
        CentralBody::Earth,
        Epoch::parse("2027-04-01T00:00:00Z").unwrap(),
        Qty::from_raw(ALTITUDE),
        Qty::ZERO,
        Qty::ZERO,
    );
    orbit.propagator = Propagator::Kepler;
    let span = Qty::from_raw(1.2 * orbit.period_s());
    AntennaPointing {
        id: "ANT".to_owned(),
        boresight: Vec3::Z * 2.0,
        beamwidth: Qty::from_raw(20f64.to_radians()),
        joints: vec![ThermalJoint {
            id: "ANT".to_owned(),
            parent: None,
            pivot: Vec3::ZERO,
            axis: Vec3::Y,
            law: SolarJointLaw::StationTracking {
                track: Vec3::Z,
                stations: stations.clone(),
            },
            range: None,
            max_rate: None,
            parts: vec!["ANT".to_owned()],
        }],
        stations,
        timeline: TimelineSpec::new(orbit, nadir_pointing_z(), span, Qty::from_raw(5.0)),
    }
}

fn run(input: &AntennaPointing) -> StationPointing {
    station_pointing(input).unwrap().remove(0).unwrap()
}

#[test]
fn half_a_beamwidth_costs_three_decibels() {
    assert!((pointing_loss_db(0.1, 0.2) - 3.0).abs() < 1e-12);
}

/// 赤道の局は 1 軸でまっすぐ向ける。緯度 2° の局の最大のずれは、真横を通るときの軌道面からの角度
/// `atan(R sin φ / (R + h − R cos φ))`（球の地球）。
#[test]
fn the_error_of_one_axis_is_the_angle_out_of_its_plane() {
    assert!(run(&antenna(0.0)).max_error.value() < 1e-6);
    let p = run(&antenna(2.0));
    let lat = 2f64.to_radians();
    let expected = (R_EARTH * lat.sin()).atan2(R_EARTH * (1.0 - lat.cos()) + ALTITUDE);
    let error = p.max_error.value();
    // 楕円体の半径（この緯度で 26 m 小さい）と刻みのぶん
    assert!((error / expected - 1.0).abs() < 0.01, "{error} {expected}");
    let loss = 12.0 * (error / 20f64.to_radians()).powi(2);
    assert!((p.loss_db.value() - loss).abs() < 1e-9);
    assert_eq!(p.missed, 0);
}

/// 可動範囲の外の局へは端で止まり、残りの角度がずれになる。最低仰角 10° の局は地心方向から `asin(R cos 10° / (R + h))` の角度に見える。
#[test]
fn the_end_of_the_range_leaves_the_rest_as_error() {
    let mut input = antenna(0.0);
    let limit = 40f64.to_radians();
    input.joints[0].range = Some(SolarJointRange {
        min: Qty::from_raw(-limit),
        max: Qty::from_raw(limit),
    });
    let p = run(&input);
    let edge = (R_EARTH * 10f64.to_radians().cos() / (R_EARTH + ALTITUDE)).asin();
    let error = p.max_error.value();
    // 5 s 刻みのサンプルは、最低仰角ちょうどの時刻を少し外す
    assert!(
        error <= edge - limit + 1e-6 && error > edge - limit - 0.02,
        "{error}"
    );
    let link = |result| LinkPointing {
        link: "down".to_owned(),
        station: "GS".to_owned(),
        antenna: "ANT".to_owned(),
        result,
    };
    let checks = pointing_checks(&[
        link(PointingResult::Derived(p)),
        link(PointingResult::Derived(run(&antenna(0.0)))),
        link(PointingResult::NotTracked),
    ]);
    assert_eq!(checks[0].key, "pointing:down@GS");
    let verdicts: Vec<_> = checks.iter().map(|c| c.verdict).collect();
    assert_eq!(verdicts, [Verdict::Warning, Verdict::Ok, Verdict::Warning]);
}

/// 角速度の上限があると、局へ向き直す間は数えず、追い付けない接触は回数に出る。
#[test]
fn the_turn_to_the_station_is_not_an_error() {
    let mut input = antenna(0.0);
    // 真上での見かけの角速度 7.6 km/s / 500 km ≒ 0.015 rad/s より速い駆動
    input.joints[0].max_rate = Some(Qty::from_raw(0.05));
    let p = run(&input);
    assert!(p.max_error.value() < 1e-6, "{p:?}");
    assert_eq!(p.missed, 0);
    // ほとんど動かない駆動は追い付かず、ずれをそのまま数える
    input.joints[0].max_rate = Some(Qty::from_raw(1e-6));
    let p = run(&input);
    assert_eq!(p.missed, p.contacts);
    assert!(p.max_error.value() > 0.5, "{p:?}");
}

/// 見えない局は `None`。
#[test]
fn a_station_that_is_never_tracked_has_no_error() {
    let mut input = antenna(60.0);
    assert_eq!(station_pointing(&input).unwrap(), [None]);
    input.beamwidth = Qty::ZERO;
    assert!(station_pointing(&input).is_err());
}
