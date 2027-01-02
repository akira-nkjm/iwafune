use super::*;
use sat_astro::constants::R_EARTH;
use sat_astro::force::{ForceConfig, GravityModel};
use sat_astro::orbit::{OrbitSpec, OrbitState, Propagator, StateSpec, StateTable, TableSpec};
use sat_units::typed::Qty;

fn epoch() -> Epoch {
    Epoch::parse("2027-04-01T00:00:00Z").expect("epoch")
}

fn leo(altitude_m: f64, inclination_deg: f64) -> Trajectory {
    Trajectory::from(OrbitSpec::circular(
        epoch(),
        Qty::from_raw(altitude_m),
        Qty::from_raw(inclination_deg.to_radians()),
        Qty::from_raw(0.0),
    ))
}

#[test]
fn a_circular_orbit_is_one_period_at_the_orbit_radius() {
    let orbit = leo(550e3, 97.6);
    let v = leg_view(&orbit).expect("view");
    let period = orbit.cycle().length_s();
    assert!(v.path.repeats);
    assert_eq!(v.path.span_s, period);
    assert_eq!(v.path.t_s[0], 0.0);
    assert_eq!(*v.path.t_s.last().expect("last"), period);
    assert!(v.path.t_s.windows(2).all(|w| w[0] < w[1]));
    // 円軌道の半径は R_E + 550 km。解析的な伝播（J2 の永年項だけ）は半径を保つので、ずれは数値の丸めだけ。
    for r in &v.path.r_m {
        assert!((r.norm() - (R_EARTH + 550e3)).abs() < 1.0, "{}", r.norm());
    }
    // 円軌道は向きの変わりが 360°/180 = 2° で上限（3°）より小さいので、点は等分のまま
    assert_eq!(v.path.t_s.len(), BASE_INTERVALS + 1);
}

#[test]
fn the_ground_track_stays_within_the_inclination_and_splits_at_the_date_line() {
    let inc = 51.6_f64;
    let v = leg_view(&leo(550e3, inc)).expect("view");
    let track = v.ground_track.expect("earth orbit");
    // 測地緯度は地心緯度より大きい（扁平 f ≈ 1/298 で、傾斜角 51.6° では約 +0.2°。`ground_track` のテストと同じ見積もり）
    let flattening_margin = (1.0_f64 / 298.0 * (2.0 * inc.to_radians()).sin()).to_degrees();
    for p in &track {
        assert!(
            p.lat_rad.to_degrees().abs() <= inc + flattening_margin,
            "{}",
            p.lat_rad.to_degrees()
        );
    }
    let segments = split_at_date_line(&track);
    for seg in &segments {
        for w in seg.windows(2) {
            assert!((w[1][0] - w[0][0]).abs() <= 180.0, "{w:?}");
        }
        for p in seg {
            assert!(p[0].abs() <= 180.0 && p[1].abs() <= 90.0);
        }
    }
    // 1 周の間に経度は約 −23°（地球の自転）進むだけなので、元期の経度によっては 1 周で日付変更線をまたぐことも、またがないこともある。
    // 点の数は、またぐたびに 2 点だけ増える。
    let crossings = segments.len() - 1;
    let points: usize = segments.iter().map(Vec::len).sum();
    assert_eq!(points, track.len() + 2 * crossings);
}

#[test]
fn the_date_line_split_interpolates_the_crossing_latitude() {
    let p = |lon: f64, lat: f64| GroundTrackPoint {
        t_s: 0.0,
        lat_rad: lat.to_radians(),
        lon_rad: lon.to_radians(),
        alt_m: 0.0,
    };
    // 東向き: 170° → −170° で緯度 10° → 30°。境（180°）は 10° の所で、緯度は (180−170)/20 = 0.5 の位置 = 20°
    let east = split_at_date_line(&[p(170.0, 10.0), p(-170.0, 30.0)]);
    assert_eq!(east.len(), 2);
    assert!((east[0][1][0] - 180.0).abs() < 1e-9);
    assert!((east[0][1][1] - 20.0).abs() < 1e-9);
    assert!((east[1][0][0] + 180.0).abs() < 1e-9);
    assert!((east[1][0][1] - 20.0).abs() < 1e-9);
    // 西向きは逆
    let west = split_at_date_line(&[p(-170.0, 10.0), p(170.0, 30.0)]);
    assert!((west[0][1][0] + 180.0).abs() < 1e-9);
    assert!((west[1][0][0] - 180.0).abs() < 1e-9);
    assert!((west[0][1][1] - 20.0).abs() < 1e-9);
}

#[test]
fn the_date_line_split_interpolates_the_crossing_time_and_keeps_the_sample_times() {
    let p = |lon: f64, lat: f64, t: f64| GroundTrackPoint {
        t_s: t,
        lat_rad: lat.to_radians(),
        lon_rad: lon.to_radians(),
        alt_m: 0.0,
    };
    // 170° → −170° を 100 s → 160 s で動く。境（180°）は 10° / 20° = 0.5 の所なので 130 s。両側の線分で同じ時刻
    let seg = split_at_date_line(&[p(170.0, 10.0, 100.0), p(-170.0, 30.0, 160.0)]);
    assert_eq!(seg[0][0][2], 100.0);
    assert!((seg[0][1][2] - 130.0).abs() < 1e-9);
    assert!((seg[1][0][2] - 130.0).abs() < 1e-9);
    assert_eq!(seg[1][1][2], 160.0);
    // 区切りが無ければ、点の時刻はそのまま
    let one = split_at_date_line(&[p(10.0, 0.0, 0.0), p(20.0, 5.0, 30.0)]);
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].iter().map(|x| x[2]).collect::<Vec<_>>(), [0.0, 30.0]);
}

#[test]
fn eclipses_are_ordered_within_the_span() {
    let v = leg_view(&leo(550e3, 51.6)).expect("view");
    assert!(!v.eclipses.is_empty());
    for w in &v.eclipses {
        assert!(w.start_s < w.end_s && w.end_s <= v.path.span_s);
        assert_eq!(w.caster, CentralBody::Earth);
    }
    assert!(v.eclipses.windows(2).all(|w| w[0].start_s <= w[1].start_s));
}

#[test]
fn an_eccentric_orbit_gets_extra_points_near_perigee_within_the_cap() {
    let mut spec = OrbitSpec::circular(
        epoch(),
        Qty::from_raw(500e3),
        Qty::from_raw(63.4_f64.to_radians()),
        Qty::from_raw(0.0),
    );
    spec.elements.eccentricity = 0.7;
    let v = leg_view(&Trajectory::from(spec)).expect("view");
    assert!(v.path.t_s.len() > BASE_INTERVALS + 1);
    assert!(v.path.t_s.len() <= MAX_POINTS);
    assert!(v.path.t_s.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn a_body_path_runs_from_the_origin_over_the_span() {
    let (t, r) = body_path(
        CentralBody::Earth,
        CentralBody::Moon,
        epoch(),
        (0.0, 27.3 * 86_400.0),
        BODY_PATH_POINTS,
    )
    .expect("path");
    assert_eq!(t.len(), BODY_PATH_POINTS);
    // 月は地心から約 36〜41 万 km（近地点・遠地点の範囲）
    for p in &r {
        assert!((3.5e8..4.1e8).contains(&p.norm()), "{}", p.norm());
    }
}

#[test]
fn body_path_points_follow_the_period_within_the_limits() {
    let year = heliocentric_period_s(CentralBody::Earth).expect("period");
    // 地球の公転周期は 1 年（回帰年）
    assert!(
        (year / 86_400.0 - 365.24).abs() < 0.5,
        "{}",
        year / 86_400.0
    );
    // 月は地球と同じ（太陽のまわりの公転）
    assert_eq!(heliocentric_period_s(CentralBody::Moon), Some(year));
    assert_eq!(heliocentric_period_s(CentralBody::Sun), None);
    assert_eq!(body_path_points(0.5 * year, Some(year)), BODY_PATH_POINTS);
    assert_eq!(body_path_points(5.0 * year, Some(year)), 240);
    assert_eq!(body_path_points(1e3 * year, Some(year)), MAX_POINTS);
    assert_eq!(body_path_points(5.0 * year, None), BODY_PATH_POINTS);
}

/// 1.2 au の円軌道（黄道面、順行）の探査機が、太陽をはさんで地球の正反対から始まる。見えないのは、線と太陽の中心の距離
/// `1.2 × 1.0 / (1.2 + 1.0) × δ` au（δ は正反対からのずれの角）が太陽の半径 0.00465 au より短い間で、δ < 0.489°。
/// 角速度の差は 360°/365.25 d × (1 − 1.2^(−3/2)) = 0.236°/d なので、始めから 2.07 日。地球の速さの季節変動（±3.4%）を見込んで 15%。
#[test]
fn the_sun_hides_the_earth_from_a_probe_at_the_opposite_side() {
    let start = epoch();
    let earth = CentralBody::Earth.position_eci_m(start) - CentralBody::Sun.position_eci_m(start);
    let out = earth.normalized().expect("direction");
    let later = start.plus_seconds(86_400.0);
    let next = CentralBody::Earth.position_eci_m(later) - CentralBody::Sun.position_eci_m(later);
    let normal = earth.cross(next).normalized().expect("normal");
    let radius = 1.2 * 1.495_978_707e11;
    let orbit = Trajectory::State(StateSpec::with_defaults(
        start,
        CentralBody::Sun,
        OrbitState {
            r_eci: -out * radius,
            v_eci: -normal.cross(out) * (CentralBody::Sun.gm() / radius).sqrt(),
        },
        60.0 * 86_400.0,
        None,
    ));
    let hidden = leg_view(&orbit)
        .expect("view")
        .earth_hidden
        .expect("heliocentric");
    assert_eq!(hidden.len(), 1, "{hidden:?}");
    assert_eq!(hidden[0].start, 0.0);
    let days = hidden[0].end / 86_400.0;
    assert!((days - 2.07).abs() < 0.15 * 2.07, "{days}");
    // 地球のまわりの軌道は、この区間を持たない
    assert!(
        leg_view(&leo(550e3, 97.6))
            .expect("view")
            .earth_hidden
            .is_none()
    );
}

/// 何周もする軌道でも、太陽が地球を隠す区間は落とさない。
/// 0.1 au の円軌道（周期 0.1^1.5 = 0.03162 年）を地球の公転面に置くと、会合周期 1 / (1/0.03162 − 1) = 0.03266 年ごとに 1 回隠れる。
/// 隠れる回数は 15 / 0.03266 = 459.3。
#[test]
fn no_occultation_is_lost_over_many_revolutions() {
    let year = 365.25 * 86_400.0;
    let start = epoch();
    let earth_at = |t: f64| {
        let e = start.plus_seconds(t);
        CentralBody::Earth.position_eci_m(e) - CentralBody::Sun.position_eci_m(e)
    };
    let out = earth_at(0.0).normalized().expect("earth");
    let normal = earth_at(0.0)
        .cross(earth_at(30.0 * 86_400.0))
        .normalized()
        .expect("normal");
    let radius = 0.1 * 1.495_978_707e11;
    let orbit = Trajectory::State(StateSpec::with_defaults(
        start,
        CentralBody::Sun,
        OrbitState {
            r_eci: out * radius,
            v_eci: normal.cross(out) * (CentralBody::Sun.gm() / radius).sqrt(),
        },
        15.0 * year,
        None,
    ));
    let view = leg_view(&orbit).expect("view");
    assert!(view.path.t_s.len() <= MANY_TURN_MAX_POINTS);
    let hidden = view.earth_hidden.expect("heliocentric");
    assert!((459..=460).contains(&hidden.len()), "{}", hidden.len());
    // 地球の速さの季節変動のぶん、間隔は会合周期の前後に振れる
    for w in hidden.windows(2) {
        let gap = (w[1].start - w[0].start) / year;
        assert!((gap - 0.03266).abs() < 0.05 * 0.03266, "{gap}");
    }
}

/// 期間を持たせた要素の軌道（`Trajectory::Spanned`）では、表の刻みは期間の 1/100 で、内側の軌道の周期より長くなる。それでも隠れる区間は
/// 落とさず、同じ軌道を状態ベクトルで書いたときと一致する。0.02 au の円軌道（周期 0.02^1.5 = 0.002828 年）を黄道面（赤道から 23.44°）に
/// 置くと、会合周期 1 / (1/0.002828 − 1) = 0.0028365 年ごとに 1 回隠れ、2 年で 705.1 回。
#[test]
fn a_spanned_orbit_is_scanned_at_the_step_of_the_orbit_inside() {
    let span_s = 2.0 * 365.25 * 86_400.0;
    let mut spec = OrbitSpec::circular(
        epoch(),
        Qty::from_raw(0.0),
        Qty::from_raw(23.44_f64.to_radians()),
        Qty::from_raw(0.0),
    );
    spec.central = CentralBody::Sun;
    spec.elements.semi_major_axis = Qty::from_raw(0.02 * 1.495_978_707e11);
    let spanned = Trajectory::from(spec).with_span(span_s);
    assert!(matches!(spanned, Trajectory::Spanned { .. }));
    let state = Trajectory::State(StateSpec::with_defaults(
        epoch(),
        CentralBody::Sun,
        spanned.state_at(0.0).expect("state"),
        span_s,
        None,
    ));
    let hidden = |orbit: &Trajectory| {
        leg_view(orbit)
            .expect("view")
            .earth_hidden
            .expect("heliocentric")
    };
    let (a, b) = (hidden(&spanned), hidden(&state));
    assert!((705..=706).contains(&a.len()), "{}", a.len());
    assert_eq!(a.len(), b.len());
    // 隠れる時間は 1 回あたり約 1.9 時間。2 つの伝播の差は、2 年の終わりでもその 1% より小さい
    for (x, y) in a.iter().zip(&b) {
        assert!((x.start - y.start).abs() < 60.0, "{x:?} {y:?}");
        assert!((x.end - y.end).abs() < 60.0, "{x:?} {y:?}");
    }
}

/// 位置を引くだけの列は、短い期間なら両端の 2 点、長い期間なら形を描く列と同じ密度。
#[test]
fn position_points_follow_the_period_with_no_floor() {
    let month = 27.3 * 86_400.0;
    assert_eq!(body_position_points(5_700.0, Some(month)), 2);
    assert_eq!(body_position_points(10.0 * month, Some(month)), 480);
    assert_eq!(body_position_points(1e12, Some(month)), MAX_POINTS);
    assert_eq!(body_path_points(5_700.0, Some(month)), BODY_PATH_POINTS);
}

/// 地球のまわりの、近点が 7000 km・離心率 `e` の軌道を `revolutions` 周する、状態ベクトルの軌道（点質量の重力だけ）。
fn many_revolutions(e: f64, revolutions: f64) -> Trajectory {
    let mu = CentralBody::Earth.gm();
    let q = 7.0e6;
    let a = q / (1.0 - e);
    let period = std::f64::consts::TAU * (a.powi(3) / mu).sqrt();
    let start = OrbitState {
        r_eci: Vec3::new(-a * (1.0 + e), 0.0, 0.0),
        v_eci: Vec3::new(0.0, -(mu / a * (1.0 - e) / (1.0 + e)).sqrt(), 0.0),
    };
    Trajectory::State(StateSpec {
        forces: sat_astro::force::ForceConfig::gravity_only(
            sat_astro::force::GravityModel::PointMass,
        ),
        ..StateSpec::with_defaults(
            epoch(),
            CentralBody::Earth,
            start,
            revolutions * period,
            None,
        )
    })
}

/// 隣り合う点の、中心から見た角の最大 [deg]。周回を数え落とさないよう、時刻の間の周回の数も確かめる（呼ぶ側）。
fn largest_turn_deg(path: &SampledPath) -> f64 {
    path.r_m
        .windows(2)
        .map(|w| (w[0].dot(w[1]) / (w[0].norm() * w[1].norm())).clamp(-1.0, 1.0))
        .fold(0.0_f64, |m, c| m.max(c.acos().to_degrees()))
}

#[test]
fn many_revolutions_keep_the_turn_limit() {
    let v = leg_view(&many_revolutions(0.7, 40.0)).expect("view");
    assert_eq!(v.path.coarse_turn_rad, None);
    // 40 周 × 360° / 6° = 2400 点に、期間の等分の点が加わる
    let n = v.path.t_s.len();
    assert!((2400..=2400 + BASE_INTERVALS + 1).contains(&n), "{n}");
    // 角は走査の刻みの間を線形に補間して合わせるので、わずかに超えることがある
    let turn = largest_turn_deg(&v.path);
    assert!(turn < MANY_TURN_DEG * 1.02, "{turn}");
    // どの隣り合う点も、半周より短い時間しか離れていない（角の見落としが無い）
    let period = v.path.span_s / 40.0;
    assert!(v.path.t_s.windows(2).all(|w| w[1] - w[0] < 0.5 * period));
}

#[test]
fn the_point_cap_widens_the_turn_and_reports_it() {
    let v = leg_view(&many_revolutions(0.1, 200.0)).expect("view");
    let n = v.path.t_s.len();
    assert!(n <= MANY_TURN_MAX_POINTS, "{n}");
    // 200 周を、上限から期間の等分の点を除いた 7819 点で割る
    let expected = 200.0 * 360.0 / (MANY_TURN_MAX_POINTS - BASE_INTERVALS - 1) as f64;
    let turn = v.path.coarse_turn_rad.expect("coarse").to_degrees();
    assert!((turn - expected).abs() < 0.01 * expected, "{turn}");
    assert!(largest_turn_deg(&v.path) < turn * 1.02);
}

/// 近点 7000 km・離心率 0.7 の軌道の距離は、近点の 7000 km から遠点の 7000 × 1.7 / 0.3 km まで。
#[test]
fn the_radius_range_runs_from_periapsis_to_apoapsis() {
    let v = leg_view(&many_revolutions(0.7, 40.0)).expect("view");
    assert!((v.radius_m.min - 7.0e6).abs() < 50.0, "{}", v.radius_m.min);
    let apoapsis = 7.0e6 * 1.7 / 0.3;
    assert!(
        (v.radius_m.max - apoapsis).abs() < 50.0,
        "{}",
        v.radius_m.max
    );
}

/// 1 周だけ描く離心軌道の点: 期間の等分の点と、隣り合う 2 点の角が 3° を超える所に等分の時刻で足した点。
#[test]
fn one_revolution_is_sampled_at_equal_steps_with_points_added_in_between() {
    let mut spec = OrbitSpec::circular(
        epoch(),
        Qty::from_raw(500e3),
        Qty::from_raw(0.5),
        Qty::from_raw(0.0),
    );
    spec.elements.eccentricity = 0.7;
    let orbit = Trajectory::from(spec);
    let v = leg_view(&orbit).expect("view");
    let step = v.path.span_s / BASE_INTERVALS as f64;
    for k in 0..BASE_INTERVALS {
        let (from, to) = (k as f64 * step, (k + 1) as f64 * step);
        let at = |t: f64| orbit.state_at(t).expect("state").r_eci;
        let (a, b) = (at(from), at(to));
        let turn = (a.dot(b) / (a.norm() * b.norm())).clamp(-1.0, 1.0).acos();
        let parts = (turn.to_degrees() / MAX_TURN_DEG).ceil().max(1.0) as usize;
        let inside = v
            .path
            .t_s
            .iter()
            .filter(|t| **t > from + 1e-6 && **t < to - 1e-6)
            .count();
        assert_eq!(inside, parts - 1, "interval {k}");
    }
    assert_eq!(v.path.coarse_turn_rad, None);
}

/// 谷と山がどれもサンプルの間にある波で、いちばん深い谷と高い山を取る。`cos(t) (1 + 0.001 t)` は 0〜60 rad で、
/// 最後の谷 `t ≈ 19π` が約 −1.0597、最後の山 `t ≈ 18π` が約 1.0565。
#[test]
fn an_extent_finds_the_deepest_valley_between_the_samples() {
    let t: Vec<f64> = (0..=300).map(|k| k as f64 * 0.2).collect();
    let e = extent(&t, |t| t.cos() * (1.0 + 0.001 * t));
    let pi = std::f64::consts::PI;
    assert!((e.min + 1.0 + 0.019 * pi).abs() < 1e-6, "{e:?}");
    assert!((e.max - 1.0 - 0.018 * pi).abs() < 1e-6, "{e:?}");
}

#[test]
fn the_revolution_time_is_the_period_or_the_mean_of_the_turns() {
    let orbit = leo(550e3, 97.6);
    let v = leg_view(&orbit).expect("view");
    assert_eq!(v.path.revolution_s, Some(v.path.span_s));
    // 点質量の重力で 40 周なら、期間の 1/40
    let v = leg_view(&many_revolutions(0.7, 40.0)).expect("view");
    let mean = v.path.revolution_s.expect("revolutions");
    assert!((mean * 40.0 / v.path.span_s - 1.0).abs() < 1e-3, "{mean}");
    // 1 周に満たない軌道は持たない
    let v = leg_view(&many_revolutions(0.7, 0.8)).expect("view");
    assert_eq!(v.path.revolution_s, None);
}

/// 近点が 7000 km・離心率 0.7 の軌道を 40.5 周する: 境はケプラーの周期ごとで、最後の周回は半分で終わる。
#[test]
fn revolutions_start_every_period() {
    let v = leg_view(&many_revolutions(0.7, 40.5)).expect("view");
    let starts = &v.path.revolution_starts_s;
    let period = v.path.span_s / 40.5;
    assert_eq!(starts.len(), 41);
    for (k, t) in starts.iter().enumerate() {
        // 走査の刻みの間は線形補間なので、周期の 1/1000 まで合う
        assert!((t - k as f64 * period).abs() < 1e-3 * period, "{k}: {t}");
    }
    // 繰り返す軌道は代表の 1 周だけで、1 周に満たない軌道も 1 つ
    let one = |orbit: &Trajectory| leg_view(orbit).expect("view").path.revolution_starts_s;
    assert_eq!(one(&leo(550e3, 97.6)), [0.0]);
    assert_eq!(one(&many_revolutions(0.7, 0.5)), [0.0]);
}

/// 静止軌道より高い円軌道（周期 8 日、点の間隔は 6° ごとの 3.2 時間）: 地上軌跡は地球の自転 45° ごとに点を足し、軌道の点と
/// 同じ時刻の点は元の並びのまま引ける。経度は毎日ほぼ 1 回転（360° − 45° = 315°）西へ進む。
#[test]
fn the_ground_track_of_a_slow_orbit_has_extra_points() {
    let day = 86_400.0;
    let mu = CentralBody::Earth.gm();
    let radius = (mu * (8.0 * day / std::f64::consts::TAU).powi(2)).cbrt();
    let orbit = Trajectory::State(StateSpec {
        forces: sat_astro::force::ForceConfig::gravity_only(
            sat_astro::force::GravityModel::PointMass,
        ),
        ..StateSpec::with_defaults(
            epoch(),
            CentralBody::Earth,
            OrbitState {
                r_eci: Vec3::new(radius, 0.0, 0.0),
                v_eci: Vec3::new(0.0, (mu / radius).sqrt(), 0.0),
            },
            400.0 * day,
            None,
        )
    });
    let v = leg_view(&orbit).expect("view");
    let track = v.ground_track.as_ref().expect("earth orbit");
    let limit = TRACK_SPIN_DEG / 360.0 * 86_164.1;
    let widest = |t: &[f64]| t.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    assert!(widest(&v.path.t_s) > limit);
    let times: Vec<f64> = track.iter().map(|p| p.t_s).collect();
    assert!(widest(&times) <= limit * (1.0 + 1e-6));
    let same: Vec<f64> = v.track_at_samples().map(|p| p.t_s).collect();
    assert_eq!(same, v.path.t_s);
    // 日付変更線をまたぐ回数: 400 日で 400 × (366.24 / 365.24 − 1 / 8) = 351.1 回転
    let crossings = split_at_date_line(track).len() - 1;
    assert!((350..=352).contains(&crossings), "{crossings}");
    // 低い軌道には足さない
    let low = leg_view(&leo(550e3, 51.6)).expect("view");
    assert_eq!(low.ground_track.expect("track").len(), low.path.t_s.len());
}

/// 谷が始めの刻みと終わりの刻みの中にあっても取る。`−cos(t − 0.03)` の谷は `t = 0.03` と `t = 0.03 + 2π` で、
/// どちらの端の値も隣の値より低い。
#[test]
fn an_extent_finds_a_valley_inside_the_first_and_last_intervals() {
    let tau = std::f64::consts::TAU;
    let first = extent(&[0.0, 0.1, 1.0, 2.0], |t| -(t - 0.03).cos());
    assert!((first.min + 1.0).abs() < 1e-9, "{first:?}");
    let end = tau + 0.05;
    let last = extent(&[4.0, 5.0, end - 0.1, end], |t| -(t - 0.03).cos());
    assert!((last.min + 1.0).abs() < 1e-9, "{last:?}");
    // 山も同じ
    let peak = extent(&[0.0, 0.1, 1.0, 2.0], |t| (t - 0.03).cos());
    assert!((peak.max - 1.0).abs() < 1e-9, "{peak:?}");
}

/// 行の間隔が走査の刻みより細かい表でも、範囲は行の値と描く点を含む（速度と位置が合わない表で、7000 km の行の間に 8000 km の行がある）。
#[test]
fn the_radius_range_includes_every_row_of_a_table() {
    let times = vec![0.0, 50.4, 50.5, 50.6, 100.0];
    let states = [7.0e6, 7.0e6, 8.0e6, 7.0e6, 7.0e6]
        .map(|x| OrbitState {
            r_eci: Vec3::new(x, 0.0, 0.0),
            v_eci: Vec3::ZERO,
        })
        .to_vec();
    let table = StateTable::new(times, states).expect("table");
    let orbit = Trajectory::Table(TableSpec::new(epoch(), CentralBody::Earth, table));
    let v = leg_view(&orbit).expect("view");
    assert!((v.radius_m.max - 8.0e6).abs() < 1.0, "{:?}", v.radius_m);
    assert!((v.radius_m.min - 7.0e6).abs() < 1.0, "{:?}", v.radius_m);
    for r in &v.path.r_m {
        assert!((v.radius_m.min..=v.radius_m.max).contains(&r.norm()));
    }
}

/// 行の間の補間の山も範囲に入る。50.05 s と 50.45 s の行は半径がほぼ同じで、半径の速度が ±10 km/s なので、間の 3 次の補間は
/// `10 km/s × 0.4 s / 4 = 1 km` だけ高くなる。その後の行はわずかに高く、行と走査の点だけでは山に見えない。
#[test]
fn the_radius_range_includes_a_peak_between_two_rows() {
    let rows = [
        (0.0, 7.0e6, 0.0),
        (50.05, 7.0e6, 1.0e4),
        (50.45, 7.0001e6, -1.0e4),
        (50.52, 7.0002e6, 0.0),
        (100.0, 7.0002e6, 0.0),
    ];
    let states = rows
        .map(|(_, x, v)| OrbitState {
            r_eci: Vec3::new(x, 0.0, 0.0),
            v_eci: Vec3::new(v, 0.0, 0.0),
        })
        .to_vec();
    let table = StateTable::new(rows.map(|r| r.0).to_vec(), states).expect("table");
    let orbit = Trajectory::Table(TableSpec::new(epoch(), CentralBody::Earth, table));
    let v = leg_view(&orbit).expect("view");
    // 行の半径の差 100 m の補間があるので、山は中点の 7000.05 + 1 km よりわずかに高い
    let peak = 7.0e6 + 50.0 + 1000.0;
    assert!((v.radius_m.max - peak).abs() < 10.0, "{:?}", v.radius_m);
}

/// 走査が細かくなりすぎる数値伝播の軌道は、刻みごとの表を作る前に断る（表は約 1.4 × 10⁸ 行になり、作ると終わらない）。
#[test]
fn a_numerical_orbit_with_too_fine_a_scan_is_refused_before_the_table() {
    let mut spec = OrbitSpec::circular(
        epoch(),
        Qty::from_raw(500e3),
        Qty::from_raw(0.0),
        Qty::from_raw(0.0),
    );
    spec.elements.eccentricity = 0.9999;
    spec.propagator = Propagator::Numerical {
        forces: ForceConfig::gravity_only(GravityModel::PointMass),
    };
    let error = leg_view(&Trajectory::from(spec)).expect_err("too many samples");
    assert!(error.to_string().contains("Too many samples"), "{error}");
}
