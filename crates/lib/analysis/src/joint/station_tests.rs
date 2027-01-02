//! 地上局を追う関節: 時系列のサンプルでの角度。

use super::*;
use crate::power::testkit::nadir_pointing_z;
use sat_astro::ephem::CentralBody;
use sat_astro::ground::station_in_view;
use sat_astro::orbit::{OrbitSpec, Propagator};
use sat_astro::time::Epoch;
use sat_astro::timeline::{TimelineSample, TimelineSpec, build};

/// 高度 500 km の赤道の円軌道を 1 周あまり（10 s 刻み、機体は地心指向）。
fn samples() -> Vec<TimelineSample> {
    let mut orbit = OrbitSpec::circular_about(
        CentralBody::Earth,
        Epoch::parse("2027-04-01T00:00:00Z").unwrap(),
        Qty::from_raw(500e3),
        Qty::ZERO,
        Qty::ZERO,
    );
    orbit.propagator = Propagator::Kepler;
    let span = Qty::from_raw(1.1 * orbit.period_s());
    build(&TimelineSpec::new(
        orbit,
        nadir_pointing_z(),
        span,
        Qty::from_raw(10.0),
    ))
    .unwrap()
}

fn stations() -> Vec<GroundStation> {
    let at = |id: &str, lat: f64, lon: f64| {
        GroundStation::with_defaults(
            id.to_owned(),
            Qty::from_raw(lat.to_radians()),
            Qty::from_raw(lon.to_radians()),
            None,
            Some(Qty::from_raw(5f64.to_radians())),
        )
    };
    vec![at("A", 5.0, 0.0), at("B", -3.0, 140.0)]
}

fn joint(id: &str, parent: Option<&str>, axis: Vec3, max_rate: Option<f64>) -> ThermalJoint {
    ThermalJoint {
        id: id.to_owned(),
        parent: parent.map(str::to_owned),
        pivot: Vec3::ZERO,
        axis,
        law: SolarJointLaw::StationTracking {
            track: Vec3::Z,
            stations: stations(),
        },
        range: None,
        max_rate: max_rate.map(Qty::from_raw),
        parts: vec![id.to_owned()],
    }
}

/// 局の方向（機体座標）と局の番号。どの局も見えなければ `None`。
fn seen(s: &TimelineSample) -> Option<(usize, Vec3)> {
    let sight = station_in_view(&stations(), s.central, s.epoch, s.r_eci)?;
    Some((sight.station, s.to_body(sight.direction_eci)))
}

/// 2 軸（x、その先に y）の関節は、局が見える間は局をまっすぐ向き、見えない間は最後の角度を保つ。
#[test]
fn a_two_axis_joint_points_at_the_station_in_view_and_then_holds() {
    let samples = samples();
    let joints = [
        joint("ROLL", None, Vec3::X, None),
        joint("PITCH", Some("ROLL"), Vec3::Y, None),
    ];
    let chain = JointChain::new("Test", &joints, ["PITCH"].into_iter()).unwrap();
    let poses = chain.over(samples.iter().map(|s| (s.t_s, s)));
    let mut visited = BTreeSet::new();
    for (k, s) in samples.iter().enumerate() {
        match seen(s) {
            Some((station, direction)) => {
                visited.insert(station);
                let error = chain.normal(0, Vec3::Z, &poses[k]).angle_to(direction);
                // 親の x 軸の関節は自分の軸に垂直な面の中だけで合わせるので、2 つの組で厳密に向く
                assert!(error < 1e-6, "{error} rad at {} s", s.t_s);
            }
            None if k > 0 => {
                for (now, before) in poses[k].iter().zip(&poses[k - 1]) {
                    assert_eq!(now.angle, before.angle);
                }
            }
            None => assert_eq!(poses[k][0].angle, 0.0),
        }
    }
    assert_eq!(visited.len(), 2, "both stations are seen in one orbit");
}

/// 上限が無ければ、局を捉えて向き直す速さは決まらないので角速度に数えず、回数だけを返す。上限があれば、その速さで向き直す。
#[test]
fn the_turn_to_a_new_station_is_not_a_rate_without_a_limit() {
    let samples = samples();
    let at: Vec<(f64, JointTargets)> = samples.iter().map(|s| (s.t_s, s.into())).collect();
    let rates = |max_rate| {
        let joints = [joint("PITCH", None, Vec3::Y, max_rate)];
        let chain = JointChain::new("Test", &joints, std::iter::empty()).unwrap();
        let poses = chain.over(at.iter().copied());
        chain.rates(&at, &poses).remove(0)
    };
    let peak = |r: &JointRates| r.rate.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    let free = rates(None);
    let seen: Vec<_> = samples.iter().map(|s| seen(s).map(|(i, _)| i)).collect();
    let acquired = seen.windows(2).filter(|w| w[1].is_some() && w[0] != w[1]);
    assert_eq!(free.jumps, acquired.count());
    assert!(free.jumps > 0);
    // 直下を通るときの見かけの角速度 v/h ≒ 7.6 km/s / 500 km = 0.015 rad/s を超えない
    assert!(peak(&free) < 0.02, "{}", peak(&free));

    let limit = 0.01;
    let limited = rates(Some(limit));
    assert_eq!(limited.jumps, 0);
    assert!((peak(&limited) - limit).abs() < 1e-9);
}

/// 太陽方向だけを与えた評価では局が見えず、最初の角度のまま。局の無い則は入力の誤り。
#[test]
fn without_an_orbit_the_joint_stays_at_its_first_angle() {
    let mut j = joint("PITCH", None, Vec3::Y, None);
    let chain = JointChain::new("Test", std::slice::from_ref(&j), std::iter::empty()).unwrap();
    assert_eq!(chain.at(0.0, Vec3::X, &[])[0].angle, 0.0);
    j.law = SolarJointLaw::StationTracking {
        track: Vec3::Z,
        stations: Vec::new(),
    };
    let error = JointChain::new("Test", &[j], std::iter::empty()).unwrap_err();
    assert!(error.to_string().contains("no station is given"), "{error}");
}
