//! 月を回る衛星の回線の距離（局から見える間の局からの距離）のテスト。期待値は導出（三角不等式・別の手順の再計算）だけから決め、
//! 許容誤差を値に合わせて調整しない。

use super::tests::uhf_down;
use super::*;
use sat_astro::earth::eci_to_ecef;
use sat_astro::ground::look_angles;
use sat_astro::math::Vec3;
use sat_astro::orbit::OrbitSpec;
use sat_units::typed::Angle;

fn epoch() -> Epoch {
    Epoch::parse("2027-04-01T00:00:00Z").expect("epoch")
}

/// 月周回の円軌道（高度 100 km、Kepler、軌道面が元期の月の方向を含む）。
fn lunar_orbit() -> OrbitSpec {
    let u = CentralBody::Moon
        .position_eci_m(epoch())
        .normalized()
        .unwrap();
    let n = u.cross(Vec3::Z).normalized().unwrap();
    OrbitSpec::circular_about(
        CentralBody::Moon,
        epoch(),
        Qty::from_raw(100.0e3),
        Qty::from_raw(n.z.acos()),
        Qty::from_raw(n.x.atan2(-n.y)),
    )
}

/// 局 `A`。元期に月が天頂に来る位置（経度 = 月の地球固定座標の経度、緯度 = 赤緯）に `antipode` なら裏側（対蹠点）を取る。最低仰角 10°。
fn station(antipode: bool) -> GroundStation {
    let m = eci_to_ecef(CentralBody::Moon.position_eci_m(epoch()), epoch());
    let (mut lat, mut lon) = ((m.z / m.norm()).asin(), m.y.atan2(m.x));
    if antipode {
        (lat, lon) = (-lat, lon + std::f64::consts::PI);
    }
    GroundStation {
        id: "A".to_owned(),
        latitude: Qty::<Angle>::from_raw(lat),
        longitude: Qty::<Angle>::from_raw(lon),
        altitude: Qty::from_raw(0.0),
        min_elevation: Qty::from_raw(10.0_f64.to_radians()),
    }
}

fn run(stations: Vec<GroundStation>) -> LinkBudgetLinkResult {
    let orbit = lunar_orbit();
    let mut link = uhf_down();
    link.central = CentralBody::Moon;
    link.altitude = Some(Qty::from_raw(100.0e3));
    link.elevation = Qty::from_raw(10.0_f64.to_radians());
    // 2 周回ちょうど（月は 2 周回の間、仰角 30° 以上に残る）
    let duration = Qty::from_raw(2.0 * orbit.period_s());
    let input = LinkBudgetInput {
        pointing: vec![],
        links: vec![link],
        required_margin_db: None,
        orbit: Some(orbit.into()),
        duration: Some(duration),
        stations,
    };
    LinkBudget::run(&input).expect("run").links.remove(0)
}

/// 局が分かる月周回の回線は、局から衛星までの距離（見える間の最大・最小）を使う。最大の距離の時刻の値は、別の手順
/// （地心の位置を地球固定座標に直して局の見通し角を求める）で求めた局から衛星までの距離と一致し、同じ時刻の地心距離との差は
/// 局の地心距離（地球の半径 6.4e6 m 以下）を超えない（三角不等式）。
#[test]
fn moon_orbiter_range_is_the_station_to_spacecraft_distance() {
    let gs = station(false);
    let r = run(vec![gs.clone()]);
    assert_eq!(r.distance_model, LinkDistanceModel::StationToBody);
    let t = r.range_max_epoch.expect("epoch of the maximum");
    let orbit = lunar_orbit();
    let s = orbit.state_at(t.seconds_since(epoch())).unwrap();
    let r_geo = s.r_eci + CentralBody::Moon.position_eci_m(t);
    let hand = look_angles(&gs, t, r_geo).range_m;
    assert!((r.slant_range.value() - hand).abs() < 1e-3);
    assert!((r.slant_range.value() - r_geo.norm()).abs() <= 6.4e6);
    // 最小の距離も同じ規則（見える間）で、最大以下。両端が結果に出る
    assert!(r.range_min.value() <= r.slant_range.value());
    assert!(r.range_min_epoch.is_some() && r.margin_db_at_range_min.is_some());
    assert!(
        (r.light_time.value() - r.slant_range.value() / sat_astro::constants::C_LIGHT).abs()
            < 1e-12
    );
}

/// 局からの距離と地心の距離（局の位置が無いときの従来の値）の差は、自由空間損失で 20 log10(1 + R/d) 以下。
/// R ≤ 6.4e6 m、d ≥ 3.4e8 m（月の距離 3.56〜4.07 億 m から軌道半径 1.84e6 m を引いた値より小さい側）なので 0.17 dB 以下。
#[test]
fn the_difference_from_the_earth_centre_range_is_under_a_fraction_of_a_decibel() {
    let from_station = run(vec![station(false)]);
    let from_centre = run(Vec::new());
    assert_eq!(from_centre.distance_model, LinkDistanceModel::EarthToBody);
    let diff = (from_station.fspl_db.value() - from_centre.fspl_db.value()).abs();
    let bound = 20.0 * (1.0 + 6.4e6 / 3.4e8_f64).log10();
    assert!(diff > 0.0 && diff <= bound, "{diff} {bound}");
    assert!(bound < 0.17, "{bound}");
}

/// 局が 2 周回の間一度も見えない（月が地平線の下にある）とき、地心の距離に戻る（距離のモデルがそれを示す）。
#[test]
fn a_station_that_never_sees_the_moon_falls_back_to_the_earth_centre_range() {
    let hidden = run(vec![station(true)]);
    let centre = run(Vec::new());
    assert_eq!(hidden.distance_model, LinkDistanceModel::EarthToBody);
    assert_eq!(hidden.slant_range.value(), centre.slant_range.value());
}

/// 地球を回る衛星は、局が入力にあっても従来の斜距離（高度と仰角から）のまま。
#[test]
fn earth_orbit_ignores_the_station_positions() {
    let mut link = uhf_down();
    link.altitude = Some(Qty::from_raw(1.0e6));
    let with = LinkBudgetInput {
        pointing: vec![],
        links: vec![link.clone()],
        required_margin_db: None,
        orbit: None,
        duration: None,
        stations: vec![station(false)],
    };
    let without = LinkBudgetInput {
        pointing: vec![],
        stations: Vec::new(),
        ..with.clone()
    };
    let (a, b) = (
        LinkBudget::run(&with).unwrap().links.remove(0),
        LinkBudget::run(&without).unwrap().links.remove(0),
    );
    assert_eq!(a.distance_model, LinkDistanceModel::EarthOrbit);
    assert_eq!(a.slant_range.value(), b.slant_range.value());
}
