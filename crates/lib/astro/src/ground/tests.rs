use super::*;
use crate::constants::{MU_EARTH, OMEGA_EARTH, R_EARTH};
use crate::earth::ecef_to_eci;
use crate::orbit::{OrbitSpec, Propagator};

fn station(lat_deg: f64, lon_deg: f64, min_el_deg: f64) -> GroundStation {
    GroundStation {
        id: String::from("GS"),
        latitude: Qty::from_raw(lat_deg.to_radians()),
        longitude: Qty::from_raw(lon_deg.to_radians()),
        altitude: Qty::from_raw(0.0),
        min_elevation: Qty::from_raw(min_el_deg.to_radians()),
    }
}

fn epoch() -> Epoch {
    Epoch::parse("2027-04-01T00:00:00Z").expect("epoch")
}

#[test]
fn look_angles_overhead_and_north() {
    let gs = station(35.0, 139.0, 0.0);
    let e = epoch();
    let up = geodetic_to_ecef(35f64.to_radians(), 139f64.to_radians(), 550e3);
    let la = look_angles(&gs, e, ecef_to_eci(up, e));
    assert!((la.elevation_rad.to_degrees() - 90.0).abs() < 1e-6);
    assert!((la.range_m - 550e3).abs() < 1e-3);
    // 北に少し離れた点は方位 ≈ 0°
    let north = geodetic_to_ecef(36f64.to_radians(), 139f64.to_radians(), 550e3);
    let la = look_angles(&gs, e, ecef_to_eci(north, e));
    let az = la.azimuth_rad.to_degrees();
    assert!(!(1.0..=359.0).contains(&az), "{az}");
    assert!(la.elevation_rad > 0.0);
}

/// 赤道上の局と赤道円軌道（Kepler）: すべて天頂通過、パスの長さは 2λ/(n − ω_E)、cos λ = R/r。
#[test]
fn equatorial_passes_match_closed_form() {
    let gs = station(0.0, 0.0, 0.0);
    let mut orbit = OrbitSpec::circular(
        epoch(),
        Qty::from_raw(550e3),
        Qty::from_raw(0.0),
        Qty::from_raw(0.0),
    );
    orbit.propagator = Propagator::Kepler;
    let passes = find_passes(
        &gs,
        &Trajectory::from(orbit.clone()),
        epoch(),
        86_400.0,
        30.0,
    )
    .expect("passes");
    let r = R_EARTH + 550e3;
    let n = (MU_EARTH / r.powi(3)).sqrt();
    let lambda = (R_EARTH / r).acos();
    let expected = 2.0 * lambda / (n - OMEGA_EARTH);
    let synodic = core::f64::consts::TAU / (n - OMEGA_EARTH);
    let full: Vec<&GroundPass> = passes
        .iter()
        .filter(|p| p.aos.j2000_s > epoch().j2000_s && p.los.j2000_s < epoch().j2000_s + 86_400.0)
        .collect();
    assert!(full.len() >= 13 && passes.len() <= 15, "{}", passes.len());
    for p in &full {
        let d = p.duration.value();
        assert!(
            (d - expected).abs() < 1.0,
            "duration {d} s (expected {expected} s)"
        );
        assert!(p.max_elevation.value().to_degrees() > 89.5);
        assert!(p.aos.j2000_s < p.tca.j2000_s && p.tca.j2000_s < p.los.j2000_s);
    }
    let gap = full[1].aos.j2000_s - full[0].aos.j2000_s;
    assert!((gap - synodic).abs() < 1.0, "{gap} vs {synodic}");
}

#[test]
fn sso_passes_over_tokyo_are_plausible() {
    let gs = station(35.7, 139.7, 5.0);
    let i = crate::orbit::sso_inclination_rad(R_EARTH + 550e3, 0.0);
    let orbit = OrbitSpec::circular(
        epoch(),
        Qty::from_raw(550e3),
        Qty::from_raw(i),
        Qty::from_raw(1.0),
    );
    let coarse = find_passes(
        &gs,
        &Trajectory::from(orbit.clone()),
        epoch(),
        86_400.0,
        60.0,
    )
    .expect("passes");
    let fine = find_passes(
        &gs,
        &Trajectory::from(orbit.clone()),
        epoch(),
        86_400.0,
        10.0,
    )
    .expect("passes");
    assert!((3..=8).contains(&coarse.len()), "{}", coarse.len());
    assert_eq!(coarse.len(), fine.len());
    for (c, f) in coarse.iter().zip(fine.iter()) {
        assert!(c.duration.value() < 12.5 * 60.0);
        assert!((c.aos.j2000_s - f.aos.j2000_s).abs() < 0.05);
        assert!((c.max_elevation.value() - f.max_elevation.value()).abs() < 1e-4);
    }
}

#[test]
fn rejects_bad_inputs() {
    let orbit = OrbitSpec::circular(
        epoch(),
        Qty::from_raw(550e3),
        Qty::from_raw(1.0),
        Qty::from_raw(0.0),
    );
    assert!(
        find_passes(
            &station(0.0, 0.0, 0.0),
            &Trajectory::from(orbit.clone()),
            epoch(),
            3600.0,
            0.0
        )
        .is_err()
    );
    assert!(
        find_passes(
            &station(95.0, 0.0, 0.0),
            &Trajectory::from(orbit.clone()),
            epoch(),
            3600.0,
            10.0
        )
        .is_err()
    );
}

#[test]
fn slant_range_at_zenith_horizon_and_on_the_moon() {
    // 天頂では高度そのもの、地平線では √((R + h)² − R²)（接線の長さ）
    let h = 500.0e3;
    assert!((slant_range_m(R_EARTH, h, std::f64::consts::FRAC_PI_2) - h).abs() < 1e-6);
    let horizon = ((R_EARTH + h).powi(2) - R_EARTH.powi(2)).sqrt();
    assert!((slant_range_m(R_EARTH, h, 0.0) - horizon).abs() < 1e-6);
    // 月（R = 1737.4 km）の高度 100 km を地平線で見る: √(100 × 3574.8) km ≈ 597.9 km
    let moon = slant_range_m(crate::constants::R_MOON, 100.0e3, 0.0);
    assert!((moon - 597.9e3).abs() < 0.1e3, "{moon}");
}

/// 月を回る極軌道（軌道面が地球と月を結ぶ線を含む）: 月の向こう側（元期の位置）では局から見て月の陰で
/// 見えず（余裕 < 0）、手前側（半周後）では見える。局から衛星への線分と球の交わりを 2 次方程式で解いた値と全サンプルで一致する。
#[test]
fn moon_orbiter_behind_the_moon_is_occulted() {
    use crate::ephem::CentralBody;
    let moon = CentralBody::Moon.position_eci_m(epoch());
    let mut orbit = OrbitSpec::circular_about(
        CentralBody::Moon,
        epoch(),
        Qty::from_raw(100.0e3),
        Qty::from_raw(core::f64::consts::FRAC_PI_2),
        Qty::from_raw(moon.y.atan2(moon.x)),
    );
    orbit.propagator = Propagator::Kepler;
    let period = orbit.period_s();
    let gs = station(0.0, 0.0, 0.0);
    let track =
        Track::new(&gs, &Trajectory::from(orbit.clone()), epoch(), period, 60.0).expect("track");
    let hidden = |t: f64| {
        // |S + u d − C|² = R² が u ∈ [0, 1] に解を持つか
        let e = epoch().plus_seconds(t);
        let sat = eci_to_ecef(track.position(t), e);
        let centre = eci_to_ecef(CentralBody::Moon.position_eci_m(e), e);
        let (d, c) = (sat - track.topo.pos, centre - track.topo.pos);
        let (a, b) = (d.dot(d), -2.0 * d.dot(c));
        let k = c.dot(c) - CentralBody::Moon.radius_m().powi(2);
        let disc = b * b - 4.0 * a * k;
        disc >= 0.0 && {
            let u = (-b - disc.sqrt()) / (2.0 * a);
            (0.0..=1.0).contains(&u)
        }
    };
    let mut seen = [false, false];
    for i in 0..=(period / 60.0) as usize {
        let t = i as f64 * 60.0;
        let margin = track.occultation_margin(CentralBody::Moon, t);
        assert_eq!(margin < 0.0, hidden(t), "t = {t}: margin {margin}");
        seen[usize::from(margin < 0.0)] = true;
    }
    assert!(
        seen[0] && seen[1],
        "both occulted and visible samples are expected"
    );
    assert!(track.occultation_margin(CentralBody::Moon, 0.0) < 0.0);
    assert!(track.occultation_margin(CentralBody::Moon, 0.5 * period) > 0.0);
}

/// 月周回の円軌道（高度 100 km、Kepler）の検証用の設定。軌道面は元期の月の方向（地心から）を含む（法線 n = u × z、u は月の方向）。
/// 局は元期に月がほぼ天頂に来る位置（経度 = 月の地球固定座標の経度、緯度 = 月の赤緯）か、その裏側（対蹠点）に置く。
struct LunarFixture {
    orbit: Trajectory,
    period_s: f64,
    /// 元期の月の地球固定座標の経度・赤緯 [rad]
    moon_lon: f64,
    moon_decl: f64,
}

fn lunar_fixture() -> LunarFixture {
    use crate::ephem::CentralBody;
    let u = CentralBody::Moon
        .position_eci_m(epoch())
        .normalized()
        .unwrap();
    let n = u.cross(Vec3::Z).normalized().unwrap();
    let mut orbit = OrbitSpec::circular_about(
        CentralBody::Moon,
        epoch(),
        Qty::from_raw(100.0e3),
        Qty::from_raw(n.z.acos()),
        Qty::from_raw(n.x.atan2(-n.y)),
    );
    orbit.propagator = Propagator::Kepler;
    let m = eci_to_ecef(CentralBody::Moon.position_eci_m(epoch()), epoch());
    LunarFixture {
        period_s: orbit.period_s(),
        orbit: Trajectory::from(orbit),
        moon_lon: m.y.atan2(m.x),
        moon_decl: (m.z / m.norm()).asin(),
    }
}

fn station_at(lat: f64, lon: f64, min_el_deg: f64) -> GroundStation {
    station(lat.to_degrees(), lon.to_degrees(), min_el_deg)
}

/// 月が天頂に来る局の、月周回の極軌道（軌道面が月の方向を含む）の 2 周回: 月の裏側に入る間は見えず、手前側では見える。
/// 月の陰に入るのは地球方向からの角が 180° − asin(R_M/r) = 109.0° から反対側まで（r = R_M + 100 km）で、周回の
/// 2·asin(R_M/r)/2π = 39.4 %。局が地心でない（最大で 0.95°、局の自転で動く）ことと月の動き（4 時間で 2°）で境が動くぶんを
/// 境 1 つあたり 2° とみて、2 つの境で 4°（周回の 1.1 %）→ 余裕 0.02 を見る。
/// 2 周回ちょうどを取るので、衛星の位相によらず見える割合は 1 − 0.394（月は 2 周回の間、仰角 30° 以上に残る）。
#[test]
fn lunar_orbiter_passes_follow_the_moon_and_are_cut_behind_it() {
    use crate::ephem::CentralBody;
    let f = lunar_fixture();
    let gs = station_at(f.moon_decl, f.moon_lon, 10.0);
    let span = 2.0 * f.period_s;
    let passes = find_passes(&gs, &f.orbit, epoch(), span, 30.0).expect("passes");
    let contact: f64 = passes.iter().map(|p| p.duration.value()).sum();
    let r = CentralBody::Moon.radius_m() + 100.0e3;
    let hidden = 2.0 * (CentralBody::Moon.radius_m() / r).asin() / core::f64::consts::TAU;
    assert!((hidden - 0.394).abs() < 0.001, "{hidden}");
    let visible = contact / span;
    assert!((visible - (1.0 - hidden)).abs() < 0.02, "{visible}");
    // 周回ごとに見えない区間があるので、パスは 2 本以上に分かれる
    assert!(passes.len() >= 2, "{}", passes.len());
    // 手計算の仰角: 元期に月はほぼ天頂（衛星は月の中心から 1.84e6 m ≒ 0.27° 以内なので、月の仰角 − 0.3° 以上）
    let moon_el = |t: f64| {
        let e = epoch().plus_seconds(t);
        look_angles(&gs, e, CentralBody::Moon.position_eci_m(e)).elevation_rad
    };
    assert!(moon_el(0.0).to_degrees() > 85.0);
    assert!(moon_el(span).to_degrees() > 10.0 + 0.3);
    for p in &passes {
        assert!(p.max_elevation.value() >= gs.min_elevation.value());
    }
}

/// 月が地平線の下にある間（局が月の対蹠点で、2 周回の間 −30° 以下）は、軌道がどこにあっても見えない。
#[test]
fn lunar_orbiter_is_never_seen_while_the_moon_is_below_the_horizon() {
    use crate::ephem::CentralBody;
    let f = lunar_fixture();
    let gs = station_at(-f.moon_decl, f.moon_lon + core::f64::consts::PI, 0.0);
    let span = 2.0 * f.period_s;
    let el = |t: f64| {
        let e = epoch().plus_seconds(t);
        look_angles(&gs, e, CentralBody::Moon.position_eci_m(e)).elevation_rad
    };
    // 月の仰角は元期に −90° 付近で、2 周回の終わりでも −0.3° より下（衛星は月の中心から ≒ 0.27° 以内）
    assert!(el(0.0).to_degrees() < -85.0);
    assert!(el(span).to_degrees() < -0.3);
    assert!(
        find_passes(&gs, &f.orbit, epoch(), span, 30.0)
            .expect("passes")
            .is_empty()
    );
    assert!(
        station_range(&gs, &f.orbit, epoch(), span, 30.0)
            .expect("range")
            .is_none()
    );
}

/// 局から衛星までの距離の範囲: 見える（仰角が最低仰角以上で、局から衛星への線分が月の球に当たらない）サンプルだけの
/// 最大・最小が、全サンプルを別の手順（局の見通し角と、線分と球の交わりの 2 次方程式）で数えた値と一致する。
/// 距離は地心の距離から最大で地球の半径（局の地心距離）しかずれない（三角不等式）。
#[test]
fn station_range_is_the_distance_from_the_station_while_visible() {
    use crate::ephem::CentralBody;
    let f = lunar_fixture();
    let gs = station_at(f.moon_decl, f.moon_lon, 10.0);
    let span = 2.0 * f.period_s;
    let step = 30.0;
    let got = station_range(&gs, &f.orbit, epoch(), span, step)
        .expect("range")
        .expect("visible");
    let times = sample_times(span, step).unwrap();
    let states = f.orbit.states_at(&times).unwrap();
    let (mut lo, mut hi, mut n) = (f64::INFINITY, 0.0_f64, 0);
    for (&t, s) in times.iter().zip(&states) {
        let e = epoch().plus_seconds(t);
        let r_geo = s.r_eci + CentralBody::Moon.position_eci_m(e);
        let look = look_angles(&gs, e, r_geo);
        // 線分 S + u(P − S)（u ∈ [0, 1]）が月の球 |x − C| = R に当たるか（局・衛星・月の中心を地球固定座標で）
        let sat = eci_to_ecef(r_geo, e);
        let centre = eci_to_ecef(CentralBody::Moon.position_eci_m(e), e);
        let st = geodetic_to_ecef(gs.latitude.value(), gs.longitude.value(), 0.0);
        let (d, c) = (sat - st, centre - st);
        let (a, b) = (d.dot(d), -2.0 * d.dot(c));
        let k = c.dot(c) - CentralBody::Moon.radius_m().powi(2);
        let disc = b * b - 4.0 * a * k;
        let blocked = disc >= 0.0 && (0.0..=1.0).contains(&((-b - disc.sqrt()) / (2.0 * a)));
        if look.elevation_rad >= gs.min_elevation.value() && !blocked {
            lo = lo.min(look.range_m);
            hi = hi.max(look.range_m);
            n += 1;
            // 局の地心距離は地球の半径のオーダー（楕円体なので 6357〜6378 km、標高 0）
            assert!((look.range_m - r_geo.norm()).abs() <= 6.4e6, "{t}");
        }
    }
    assert!(
        n > 0 && n == got.visible_samples,
        "{n} {}",
        got.visible_samples
    );
    assert!((got.min_m - lo).abs() < 1e-3 && (got.max_m - hi).abs() < 1e-3);
    assert!(got.min_m <= got.max_m);
    // 月の地心距離 3.56〜4.07 億 m に、軌道半径 1.84e6 m と地球の半径 6.4e6 m を足し引きした範囲
    assert!((3.4e8..4.2e8).contains(&got.min_m) && (3.4e8..4.2e8).contains(&got.max_m));
}

/// 粗い刻みの最初・最後の標本区間の中に収まる短いパス（標本はどれも最低仰角未満）も見つける。
#[test]
fn a_short_pass_inside_the_first_or_last_sample_interval_is_found() {
    let gs = station(0.0, 0.0, 89.0);
    let mut orbit = OrbitSpec::circular(
        epoch(),
        Qty::from_raw(550e3),
        Qty::from_raw(0.0),
        Qty::from_raw(0.0),
    );
    orbit.propagator = Propagator::Kepler;
    let trajectory = Trajectory::from(orbit);
    let fine = find_passes(&gs, &trajectory, epoch(), 86_400.0, 1.0).expect("fine passes");
    let tca = fine[3].tca;
    for (offset, what) in [(20.0, "first interval"), (580.0, "last interval")] {
        // 刻み 60 s・期間 600 s。パスの頂点が標本の間（最初の区間は 20 s、最後の区間は 580 s）に来るように始まりを選ぶ。
        let start = tca.plus_seconds(-offset);
        let passes = find_passes(&gs, &trajectory, start, 600.0, 60.0).expect("coarse passes");
        assert_eq!(passes.len(), 1, "{what}: {passes:?}");
        assert!((passes[0].tca.j2000_s - tca.j2000_s).abs() < 1.0, "{what}");
    }
}

/// 弧の連鎖の境（速度が跳ぶ）をまたぐ標本の間でも、補間は境をまたがず、境の直後の位置は前後の弧の正しい状態に合う。
/// 地球 → 金星（通過）→ 火星の連鎖で、粗い刻み 1 時間の標本の間に境が入る。境をまたいだ Hermite 補間は数百 km ずれる。
#[test]
fn track_interpolation_does_not_cross_an_arc_break() {
    use crate::transfer::{FlybyStop, cruise_trajectory};
    let day = |s: &str| Epoch::parse(s).expect("epoch");
    let orbit = cruise_trajectory(
        CentralBody::Earth,
        CentralBody::Mars,
        day("2028-10-01T00:00:00Z"),
        day("2030-02-23T00:00:00Z"),
        &[FlybyStop {
            body: CentralBody::Venus,
            date: day("2028-12-30T00:00:00Z"),
            min_altitude_m: None,
        }],
    )
    .expect("chain");
    let brk = orbit.breakpoints_s()[0];
    let st = station(35.0, 139.0, 0.0);
    let track = Track::new(&st, &orbit, orbit.epoch(), brk + 7200.0, 3600.0).expect("track");
    let central = orbit.central();
    // 境の 0.3 刻み後（境が標本の間に入る）と前で、補間と厳密な状態を比べる
    for dt in [-1800.0, 1080.0] {
        let t = brk + dt;
        let exact = orbit.state_at(t).expect("state").r_eci
            + central.position_eci_m(orbit.epoch().plus_seconds(t));
        let got = track.position(t);
        assert!(
            (got - exact).norm() < 1.0e3,
            "dt {dt}: {} m",
            (got - exact).norm()
        );
    }
}

/// 弧の連鎖の境は補間のために標本を足すが、`station_range` の集計（見えたサンプルの数・最小・最大）には指定した刻みの標本だけを使う。
/// 最低仰角を −90° にして全標本が見えるようにし、見えたサンプルの数が `sample_times` の数に一致すること。
#[test]
fn station_range_counts_only_the_requested_samples_across_an_arc_break() {
    use crate::transfer::{FlybyStop, cruise_trajectory};
    let day = |s: &str| Epoch::parse(s).expect("epoch");
    let orbit = cruise_trajectory(
        CentralBody::Earth,
        CentralBody::Mars,
        day("2028-10-01T00:00:00Z"),
        day("2030-02-23T00:00:00Z"),
        &[FlybyStop {
            body: CentralBody::Venus,
            date: day("2028-12-30T00:00:00Z"),
            min_altitude_m: None,
        }],
    )
    .expect("chain");
    let brk = orbit.breakpoints_s()[0];
    let st = station(35.0, 139.0, -90.0);
    let span = brk + 7200.0;
    let got = station_range(&st, &orbit, orbit.epoch(), span, 3600.0)
        .expect("range")
        .expect("visible");
    assert_eq!(
        got.visible_samples,
        sample_times(span, 3600.0).unwrap().len()
    );
}
