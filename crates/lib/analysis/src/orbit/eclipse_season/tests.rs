use super::*;
use sat_astro::constants::{AU, R_EARTH};
use sat_astro::orbit::{Propagator, j2_secular_rates, raan_from_ltdn, sso_inclination_rad};

fn orbit() -> OrbitSpec {
    let epoch = Epoch::parse("2027-04-01T00:00:00Z").unwrap();
    let mut orbit = OrbitSpec::circular(
        epoch,
        Qty::from_raw(550e3),
        Qty::from_raw(sso_inclination_rad(R_EARTH + 550e3, 0.0)),
        Qty::ZERO,
    );
    orbit.elements.raan = Qty::from_raw(raan_from_ltdn(epoch, 10.5).unwrap());
    orbit
}

#[test]
fn cylindrical_shadow_matches_hand_calculation() {
    // 円軌道の円柱影: acos(sqrt(h²+2Rh)/((R+h) cos β))/π × 周期。
    let mut o = orbit();
    o.propagator = Propagator::Kepler;
    let h: f64 = 550e3;
    let a = R_EARTH + h;
    let normal = o.state_at(0.0).unwrap().orbit_normal();
    let in_plane = o.state_at(0.0).unwrap().r_eci / a;
    for degrees in [0.0_f64, 30.0, 60.0] {
        let beta = degrees.to_radians();
        let sun = (in_plane * beta.cos() + normal * beta.sin()) * AU;
        let (umbra, penumbra) = shadow_durations(&o, 0.0, sun, ShadowModel::Cylindrical).unwrap();
        let fraction =
            ((h * h + 2.0 * R_EARTH * h).sqrt() / (a * beta.cos())).acos() / core::f64::consts::PI;
        assert!((umbra - fraction * o.period_s()).abs() <= 2.0 * SHADOW_STEP_S);
        assert_eq!(penumbra, 0.0);
        // 有限の太陽円盤による円錐本影は円柱より短い。550 km の差は30秒以内。
        let (conical, partial) = shadow_durations(&o, 0.0, sun, ShadowModel::Conical).unwrap();
        assert!((conical - fraction * o.period_s()).abs() < 30.0);
        assert!(conical <= umbra + SHADOW_STEP_S && partial > 0.0);
    }
}

#[test]
fn no_eclipse_above_critical_beta() {
    let mut o = orbit();
    o.propagator = Propagator::Kepler;
    // β=90°: 太陽は軌道の法線方向。円錐影の外に全周がある。
    let normal = o.state_at(0.0).unwrap().orbit_normal();
    assert_eq!(
        shadow_durations(&o, 0.0, normal * AU, ShadowModel::Conical).unwrap(),
        (0.0, 0.0)
    );
    // 円柱影の境界 asin(R/a) を 1° 超えたときも円錐影の外。
    let beta = (R_EARTH / (R_EARTH + 550e3)).asin() + 1.0_f64.to_radians();
    let direction = o.state_at(0.0).unwrap().r_eci / (R_EARTH + 550e3);
    assert_eq!(
        shadow_durations(
            &o,
            0.0,
            (direction * beta.cos() + normal * beta.sin()) * AU,
            ShadowModel::Conical
        )
        .unwrap(),
        (0.0, 0.0)
    );
}

#[test]
fn sso_year_and_solar_precession() {
    let o = orbit();
    // 平均太陽の年周運動: 360° / 365.2422 日 ≈ 0.9856°/日。
    let e = o.kepler_elements().unwrap();
    let rate = j2_secular_rates(e.a_m, e.e, e.i_rad).0.to_degrees() * DEFAULT_STEP_S;
    assert!((rate - 0.9856).abs() < 0.001);
    let result = EclipseSeason::run(&EclipseSeasonInput {
        orbit: o.clone(),
        duration: Qty::from_raw(365.25 * DEFAULT_STEP_S),
        step: None,
        maneuvers: None,
    })
    .unwrap();
    assert_eq!(result.points.len(), 367); // 始点、365日、端数の終点
    assert_eq!(
        result.series.t.last().copied(),
        Some(365.25 * DEFAULT_STEP_S)
    );
    assert!(result.beta_max.beta.value() - result.beta_min.beta.value() > 0.1);
    for p in &result.points {
        assert!((p.beta.value() - beta_angle_rad(&o, p.epoch).unwrap()).abs() < 1e-12);
        assert!(p.umbra.value() >= 0.0 && p.penumbra.value() >= 0.0);
    }
}

/// 月の高度 100 km の極軌道（Kepler）。β = 0 の円柱影の手計算は
/// `acos(√(h² + 2Rh)/(R + h))/π × 周期 = 0.3945 × 7 068 s ≈ 2 788 s（約 46 分）`（R = 1 737.4 km）。
/// 軌道の法線は ECI の −y（RAAN 0 の極軌道）なので、1 年の β の最大は 90° − 黄道傾斜角 ≈ 66.6°（太陽は黄道上）で、
/// 蝕が無くなる `asin(R/(R+h)) ≈ 71°` には届かない。
#[test]
fn lunar_orbit_eclipse_season() {
    use sat_astro::constants::R_MOON;
    let epoch = Epoch::parse("2027-04-01T00:00:00Z").unwrap();
    let mut o = OrbitSpec::circular_about(
        CentralBody::Moon,
        epoch,
        Qty::from_raw(100e3),
        Qty::from_raw(90_f64.to_radians()),
        Qty::ZERO,
    );
    o.propagator = Propagator::Kepler;
    let (h, a) = (100e3_f64, R_MOON + 100e3);
    let hand =
        ((h * h + 2.0 * R_MOON * h).sqrt() / a).acos() / core::f64::consts::PI * o.period_s();
    assert!((hand - 2_788.0).abs() < 5.0, "{hand}");
    let s0 = o.state_at(0.0).unwrap();
    let sun = s0.r_eci / a * AU;
    let (umbra, _) = shadow_durations(&o, 0.0, sun, ShadowModel::Cylindrical).unwrap();
    assert!((umbra - hand).abs() <= 2.0 * SHADOW_STEP_S, "{umbra}");
    let year = EclipseSeason::run(&EclipseSeasonInput {
        orbit: o,
        duration: Qty::from_raw(365.0 * 86_400.0),
        step: Some(Qty::from_raw(5.0 * 86_400.0)),
        maneuvers: None,
    })
    .unwrap();
    let longest = year.max_eclipse_duration.value();
    assert!(
        longest <= hand + 60.0 && longest > hand - 120.0,
        "{longest}"
    );
    assert_eq!(year.eclipse_free_samples, 0);
    let beta_max = year.beta_max.beta.value().to_degrees();
    assert!((beta_max - 66.6).abs() < 1.5, "{beta_max}");
}

#[test]
fn invalid_inputs_and_heliocentric_are_rejected() {
    let mut input = EclipseSeasonInput {
        orbit: orbit(),
        duration: Qty::from_raw(1.0),
        step: None,
        maneuvers: None,
    };
    input.orbit.central = CentralBody::Sun;
    assert!(EclipseSeason::run(&input).is_err());
    input.orbit.central = CentralBody::Earth;
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        input.step = None;
        input.duration = Qty::from_raw(bad);
        assert!(EclipseSeason::run(&input).is_err());
        input.duration = Qty::from_raw(1.0);
        input.step = Some(Qty::from_raw(bad));
        assert!(EclipseSeason::run(&input).is_err());
    }
}

#[test]
fn extrema_ties_and_eclipse_free_duration_by_hand() {
    let epoch = orbit().epoch;
    let points: Vec<_> = [(0.0, 0.0, 0.0), (10.0, -1.0, 5.0), (20.0, 1.0, 5.0)]
        .into_iter()
        .map(|(t, beta, umbra)| EclipseSeasonPoint {
            epoch: epoch.plus_seconds(t),
            beta: Qty::from_raw(beta),
            umbra: Qty::from_raw(umbra),
            penumbra: Qty::ZERO,
        })
        .collect();
    let out = summarize(points, vec![0.0, 10.0, 20.0], 10.0, SHADOW_STEP_S).unwrap();
    assert_eq!(out.longest.epoch, epoch.plus_seconds(10.0));
    assert_eq!(out.beta_min.epoch, epoch.plus_seconds(10.0));
    assert_eq!(out.beta_max.epoch, epoch.plus_seconds(20.0));
    assert_eq!(out.max_eclipse_duration.value(), 5.0);
    assert_eq!(out.eclipse_free_samples, 1);
    // フラグ [1,0,0] の台形積算: (1+0)/2 ×10 + (0+0)/2 ×10 = 5秒。
    assert_eq!(out.eclipse_free_duration.value(), 5.0);
}

/// 影のサンプル間隔は周期の割合: 100 分（6000 s）までは従来の 5 s、静止軌道（86 164 s）は周期 / 1200（約 71.8 s）で
/// 1 周は 1200 サンプル。550 km の軌道（周期約 5 700 s）は 5 s のまま。
#[test]
fn shadow_step_follows_the_period() {
    assert_eq!(shadow_step_s(orbit().period_s()), SHADOW_STEP_S);
    assert_eq!(shadow_step_s(6000.0), 5.0);
    assert!((shadow_step_s(86_164.0) - 86_164.0 / 1200.0).abs() < 1e-12);
    let geo = OrbitSpec::circular(
        Epoch::parse("2027-04-01T00:00:00Z").unwrap(),
        Qty::from_raw(35_786e3),
        Qty::ZERO,
        Qty::ZERO,
    );
    let n = sample_times(geo.period_s(), shadow_step_s(geo.period_s()))
        .unwrap()
        .len();
    assert!((1200..=1202).contains(&n), "{n}");
}

fn lunar(start: &str, altitude: f64) -> OrbitSpec {
    let mut o = OrbitSpec::circular_about(
        CentralBody::Moon,
        Epoch::parse(start).unwrap(),
        Qty::from_raw(altitude),
        Qty::from_raw(1.0),
        Qty::ZERO,
    );
    o.propagator = Propagator::Kepler;
    o
}

/// 総月食（2029-06-26、極大 03:23:22 TD、本影食分 1.8436、総食の長さ 101.9 分。NASA の月食カタログ LE2001-2100）の周辺 4 日。
/// 高度 100 km の月の極軌道が地球の本影に入る時間を、円錐の幾何の手計算の幅と比べる。
///
/// 手計算（極大の時刻の暦の値から）: 月の距離 x での本影の半径は `R_u = R_E − x (R_S − R_E)/D`（円錐の頂点に向かって細る）。
/// 月が影の軸を横切る速さは `v = 月の速さの軸に垂直な成分 − x·(太陽の見かけの角速度)`。
/// 軌道の半径を `r = R_M + h` とすると、軌道の位置は月の中心から `r` 以内にあるので、本影の中にいる時間は
/// 軌道がまるごと入る間 `2(R_u − r)/v` 以上、軌道のどこかが入りうる間 `2(R_u + r)/v` 以下（衝突係数 0 の弦。中心を通らない食はこれより短い）。
#[test]
fn lunar_eclipse_umbra_time_is_within_the_hand_calculated_bounds() {
    use sat_astro::constants::{R_EARTH, R_MOON, R_SUN};
    let o = lunar("2029-06-24T00:00:00Z", 100e3);
    let r = EclipseSeason::run(&EclipseSeasonInput {
        orbit: o.clone(),
        duration: Qty::from_raw(4.0 * 86400.0),
        step: None,
        maneuvers: None,
    })
    .unwrap();
    let search = r.parent_shadow.expect("the Moon's parent is the Earth");
    assert_eq!(search.bodies, [CentralBody::Earth]);
    assert_eq!(search.events.len(), 1);
    let event = search.longest.clone().unwrap();
    assert_eq!(
        event.shadowed_by,
        vec![CentralBody::Moon, CentralBody::Earth]
    );
    // 極大の時刻（TD と UT の差 77 秒は、幅の評価に効かない）が区間に入る
    let greatest = Epoch::parse("2029-06-26T03:22:00Z").unwrap();
    assert!(event.start.seconds_since(greatest) < 0.0 && event.end.seconds_since(greatest) > 0.0);
    // 区間は 1 周より長い（1 周に切らない）
    assert!(event.duration.value() > o.period_s());
    // 手計算の幅
    let x = CentralBody::Moon.position_eci_m(greatest).norm();
    let ru = R_EARTH - x * (R_SUN - R_EARTH) / AU;
    let vm = CentralBody::Moon.velocity_eci_m_s(greatest);
    let axis = CentralBody::Moon.position_eci_m(greatest) / x;
    let v_perp = (vm - axis * vm.dot(axis)).norm();
    let v = v_perp - x * core::f64::consts::TAU / (365.25 * 86400.0);
    let rad = R_MOON + 100e3;
    let (lower, upper) = (2.0 * (ru - rad) / v, 2.0 * (ru + rad) / v);
    let t = event.parent_umbra.value();
    assert!(t >= lower && t <= upper, "{t} not in {lower}..{upper}");
    // 総食の長さ（月の円盤が丸ごと本影に入る間、NASA の 101.9 分）以上
    assert!(t >= 101.9 * 60.0, "{t}");
    // 本影は半影（本影を含む）の一部、蝕の区間は影の全体を含む
    assert!(event.parent_umbra.value() <= event.parent_shadow.value());
    assert!(event.parent_shadow.value() <= event.duration.value());
}

/// 1 年の季節で見つけた月食を、時系列（別の経路）と突き合わせる: 時系列で軌道 1 周より長く続く蝕は月食だけなので、
/// その区間の数と時刻は、季節の探索の区間（1 周より長いもの）と一致する。
#[test]
fn season_events_agree_with_the_timeline() {
    use sat_astro::attitude::AttitudeLaw;
    use sat_astro::math::Vec3;
    use sat_astro::orbit::Trajectory;
    use sat_astro::timeline::{TimelineSpec, build};
    let o = lunar("2029-01-01T00:00:00Z", 100e3);
    let year = 365.0 * 86400.0;
    let r = EclipseSeason::run(&EclipseSeasonInput {
        orbit: o.clone(),
        duration: Qty::from_raw(year),
        step: Some(Qty::from_raw(30.0 * 86400.0)),
        maneuvers: None,
    })
    .unwrap();
    let search = r.parent_shadow.unwrap();
    let long: Vec<_> = search
        .events
        .iter()
        .filter(|e| e.duration.value() > o.period_s())
        .collect();
    assert!(!long.is_empty());
    let sp = TimelineSpec::new(
        Trajectory::Elements(o.clone()),
        AttitudeLaw::SunPointing {
            axis: Vec3::Z,
            secondary: Vec3::Y,
            reference: None,
        },
        Qty::from_raw(year),
        Qty::from_raw(60.0),
    );
    let samples = build(&sp).unwrap();
    // 時系列の、1 周より長く続く蝕の区間
    let mut runs: Vec<(f64, f64)> = Vec::new();
    let mut start = None;
    for s in &samples {
        match (s.sunlit < 1.0, start) {
            (true, None) => start = Some(s.t_s),
            (false, Some(a)) => {
                if s.t_s - a > o.period_s() {
                    runs.push((a, s.t_s));
                }
                start = None;
            }
            _ => {}
        }
    }
    assert_eq!(runs.len(), long.len(), "{runs:?}");
    for (run, e) in runs.iter().zip(&long) {
        let (a, b) = (e.start.seconds_since(o.epoch), e.end.seconds_since(o.epoch));
        // 両者の刻み（60 s と 6 s）の分だけずれうる
        assert!((run.0 - a).abs() <= 60.0 + 6.0, "{run:?} {a} {b}");
        assert!((run.1 - b).abs() <= 60.0 + 6.0, "{run:?} {a} {b}");
    }
}

/// 惑星の周回は中心天体しか影を落とさないので、もう 1 つの天体の影の探索は行わず出力にも出ない。
#[test]
fn planet_orbit_has_no_second_shadow_search() {
    let mut o = orbit();
    o.central = CentralBody::Mars;
    let r = EclipseSeason::run(&EclipseSeasonInput {
        orbit: o,
        duration: Qty::from_raw(10.0 * 86400.0),
        step: None,
        maneuvers: None,
    })
    .unwrap();
    assert!(r.parent_shadow.is_none());
    assert!(!serde_json::to_string(&r).unwrap().contains("parent_shadow"));
}

/// 地球の周回では、月の影を含む蝕を探す。2027-08-02 の日食（食の最大 10:07 UT 頃）の日の低軌道で見つけた区間の、
/// 月の影の中の時間は、同じ期間の時系列（別の経路）で月の影に入っていた時間と一致する。蝕は 1 周より短い。
#[test]
fn earth_orbit_finds_the_moon_shadow_of_a_solar_eclipse() {
    use sat_astro::attitude::AttitudeLaw;
    use sat_astro::timeline::{TimelineSpec, build, time_mean};
    let mut o = orbit();
    o = o
        .rebased_at(Epoch::parse("2027-08-01T12:00:00Z").unwrap())
        .unwrap();
    let span = 2.0 * 86400.0;
    let input = EclipseSeasonInput {
        orbit: o.clone(),
        duration: Qty::from_raw(span),
        step: None,
        maneuvers: None,
    };
    let search = EclipseSeason::run(&input).unwrap().parent_shadow.unwrap();
    assert_eq!(search.bodies, [CentralBody::Moon]);
    assert!(!search.events.is_empty());
    let greatest = Epoch::parse("2027-08-02T10:07:00Z").unwrap();
    for e in &search.events {
        // 月の影が地球の近くにあるのは、食の最大の前後およそ 3 時間
        assert!(e.start.seconds_since(greatest).abs() < 4.0 * 3600.0);
        assert!(e.duration.value() < o.period_s());
        assert!(e.shadowed_by.contains(&CentralBody::Moon));
        // 本影に入らない区間の時間は 0（-0 と表示しない）
        assert!(e.parent_umbra.value().is_sign_positive());
    }
    let samples = build(&TimelineSpec::new(
        o.clone(),
        AttitudeLaw::SunPointing {
            axis: Vec3::Z,
            secondary: Vec3::Y,
            reference: None,
        },
        Qty::from_raw(span),
        Qty::from_raw(10.0),
    ))
    .unwrap();
    let t: Vec<f64> = samples.iter().map(|s| s.t_s).collect();
    let dark: Vec<f64> = samples
        .iter()
        .map(|s| f64::from(u8::from(s.shadow.caster < 1.0)))
        .collect();
    let timeline = time_mean(&t, &dark) * span;
    let season: f64 = search.events.iter().map(|e| e.parent_shadow.value()).sum();
    // 影の端ごとに刻み（10 s）の半分まで
    let tol = 10.0 * search.events.len() as f64;
    assert!((timeline - season).abs() <= tol, "{timeline} vs {season}");
    // 途中の時刻に付け替えた軌道は、元の軌道のその時刻の状態と同じ
    let at = search.events[0].start;
    let (before, lead) = input.orbit_before(at, o.period_s()).unwrap();
    assert!((lead - o.period_s()).abs() < 1e-6);
    let moved = before.state_at(lead).unwrap().r_eci;
    let same = o.state_at(at.seconds_since(o.epoch)).unwrap().r_eci;
    assert!((moved - same).norm() < 1.0);
}

/// 候補日: 最長蝕の日が先頭で、β の最大・最小・|β| の最小の日は季節の点から選ばれ、同じ日は 1 つにまとまる。
/// 手計算: 候補の β は季節の点の β の最大・最小、|β| 最小の候補の |β| は全点の |β| の最小（点を数え直して比べる）。
#[test]
fn season_candidates_are_the_extreme_days() {
    let r = EclipseSeason::run(&EclipseSeasonInput {
        orbit: orbit(),
        duration: Qty::from_raw(365.0 * 86400.0),
        step: None,
        maneuvers: None,
    })
    .unwrap();
    let c = r.candidates();
    assert!(c[0].is(SeasonCandidateKind::LongestEclipse));
    assert_eq!(c[0].epoch, r.longest.epoch);
    let of = |k| c.iter().find(|x| x.is(k)).unwrap();
    let betas: Vec<f64> = r.points.iter().map(|p| p.beta.value()).collect();
    let max = betas.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let min = betas.iter().copied().fold(f64::INFINITY, f64::min);
    let abs_min = betas.iter().map(|b| b.abs()).fold(f64::INFINITY, f64::min);
    assert_eq!(of(SeasonCandidateKind::BetaMax).beta.value(), max);
    assert_eq!(of(SeasonCandidateKind::BetaMin).beta.value(), min);
    assert_eq!(
        of(SeasonCandidateKind::BetaAbsMin).beta.value().abs(),
        abs_min
    );
    // 同じ日は 1 つ（日付が重ならない）で、種類は空でない
    for (i, a) in c.iter().enumerate() {
        assert!(!a.kinds.is_empty());
        assert!(c[i + 1..].iter().all(|b| b.epoch != a.epoch));
    }
    // 月の影を含む最長の蝕は最後の候補で、区間を持つのはこれだけ
    assert!(c.last().unwrap().is(SeasonCandidateKind::ParentEclipse));
    assert_eq!(c.iter().filter(|x| x.parent.is_some()).count(), 1);
}

/// 月周回: 親の天体（地球）の影を含む最長の蝕が最後の候補で、区間をそのまま持つ。
#[test]
fn lunar_orbit_has_a_parent_eclipse_candidate() {
    let r = EclipseSeason::run(&EclipseSeasonInput {
        orbit: lunar("2029-06-24T00:00:00Z", 100e3),
        duration: Qty::from_raw(4.0 * 86400.0),
        step: None,
        maneuvers: None,
    })
    .unwrap();
    let event = r.parent_shadow.as_ref().unwrap().longest.clone().unwrap();
    let last = r.candidates().pop().unwrap();
    assert_eq!(last.kinds, vec![SeasonCandidateKind::ParentEclipse]);
    assert_eq!(last.epoch, event.start);
    assert_eq!(last.eclipse, event.duration);
    assert_eq!(last.parent.unwrap().end, event.end);
}

/// `first` から始め、`second` の元期に `second` へ移る推移。
fn history_of(first: &OrbitSpec, second: &OrbitSpec) -> OrbitHistory {
    use crate::propulsion::OrbitSegment;
    let mut history = OrbitHistory::constant(first.clone());
    history.segments.push(OrbitSegment {
        start: Qty::from_raw(second.epoch.seconds_since(first.epoch)),
        maneuver: Some("TRANSFER".into()),
        thrusting: false,
        estimated: false,
        mass: None,
        orbit: second.clone(),
    });
    history
}

fn assert_same_event(a: &ParentEclipse, b: &ParentEclipse) {
    assert!(a.start.seconds_since(b.start).abs() < 1e-3);
    assert!((a.duration.value() - b.duration.value()).abs() < 1e-3);
    assert_eq!(a.shadowed_by, b.shadowed_by);
}

/// 低軌道から静止軌道の高さへ上げる推移では、上げたあとにだけ届く月の影を、初めから高い軌道にいたときと同じに見つける。
/// 上げる時刻が蝕の数日前でも、探す期間の途中（蝕の 1 時間前）でも、蝕の途中でもよい。
#[test]
fn a_raised_orbit_finds_the_shadow_only_it_reaches() {
    let day = 86400.0;
    let span = 6.0 * day;
    let low = orbit()
        .rebased_at(Epoch::parse("2027-06-01T00:00:00Z").unwrap())
        .unwrap();
    let mut high = low.clone();
    high.elements.semi_major_axis = Qty::from_raw(42_164e3);
    high.elements.raan = Qty::ZERO;
    // この新月（2027-06-04）の月の影は、低軌道には届かない
    let stay = parent::search(&OrbitHistory::constant(low.clone()), span).unwrap();
    assert_eq!(stay.unwrap().windows, 0);
    let expected = parent::search(&OrbitHistory::constant(high.clone()), span)
        .unwrap()
        .unwrap();
    assert_eq!(expected.events.len(), 1);
    let event = &expected.events[0];
    let raise_at = |at: Epoch| {
        let history = history_of(&low, &high.rebased_at(at).unwrap());
        let mut found = parent::search(&history, span).unwrap().unwrap().events;
        assert_eq!(found.len(), 1);
        found.remove(0)
    };
    assert_same_event(&raise_at(low.epoch.plus_seconds(day)), event);
    assert_same_event(&raise_at(event.start.plus_seconds(-3600.0)), event);
    // 蝕の途中で上げると、上げた時刻から始まる
    let middle = event.start.plus_seconds(event.duration.value() / 2.0);
    let half = raise_at(middle);
    assert!(half.end.seconds_since(event.end).abs() < 1e-3);
    assert!(half.start.seconds_since(middle).abs() < 1e-3);
}

/// 軌道を上げたあとの時刻では、さかのぼる時間の下限は上げたあとの軌道の 1 周（初めの軌道の 1 周ではない）。
/// 上げてから 1 周たっていなければ、上げた時刻まで。
#[test]
fn a_raised_orbit_is_followed_back_over_its_own_period() {
    let low = orbit();
    let mut high = low.clone();
    high.elements.semi_major_axis = Qty::from_raw(42_164e3);
    let raised = 86_400.0;
    let history = history_of(
        &low,
        &high.rebased_at(low.epoch.plus_seconds(raised)).unwrap(),
    );
    let lead_at = |t: f64, before_s: f64| {
        let (o, lead) = orbit_before(&history, low.epoch.plus_seconds(t), t, before_s).unwrap();
        assert_eq!(o.elements.semi_major_axis, high.elements.semi_major_axis);
        lead
    };
    let period = high.period_s();
    let late = raised + 5.0 * period;
    assert!((lead_at(late, 2.0 * low.period_s()) - period).abs() < 1e-3);
    assert!((lead_at(late, 3.0 * period) - 3.0 * period).abs() < 1e-3);
    assert!((lead_at(raised + 600.0, 0.0) - 600.0).abs() < 1e-3);
}

/// 蝕の途中で区間が変わっても、軌道が同じなら蝕は 1 つのまま（境界で分かれない）。
#[test]
fn an_eclipse_across_a_segment_boundary_stays_whole() {
    let low = orbit()
        .rebased_at(Epoch::parse("2027-08-02T00:00:00Z").unwrap())
        .unwrap();
    let span = 86400.0;
    let whole = parent::search(&OrbitHistory::constant(low.clone()), span)
        .unwrap()
        .unwrap();
    let longest = whole.longest.as_ref().unwrap();
    let middle = longest.start.plus_seconds(longest.duration.value() / 2.0);
    let history = history_of(&low, &low.rebased_at(middle).unwrap());
    let split = parent::search(&history, span).unwrap().unwrap();
    assert_eq!(split.events.len(), whole.events.len());
    for (a, b) in split.events.iter().zip(&whole.events) {
        assert_same_event(a, b);
    }
}

/// 地球の周回から月の周回へ移る推移では、移ったあとは月の周回に落ちる地球の影を探す。
#[test]
fn a_change_of_central_body_changes_the_shadowing_body() {
    let moon = lunar("2029-06-24T00:00:00Z", 100e3);
    let span = 4.0 * 86400.0;
    let expected = parent::search(&OrbitHistory::constant(moon.clone()), span)
        .unwrap()
        .unwrap();
    assert!(!expected.events.is_empty());
    let day = 86400.0;
    let earth = orbit().rebased_at(moon.epoch.plus_seconds(-day)).unwrap();
    let found = parent::search(&history_of(&earth, &moon), span + day)
        .unwrap()
        .unwrap();
    assert_eq!(found.bodies, [CentralBody::Moon, CentralBody::Earth]);
    assert_eq!(found.events.len(), expected.events.len());
    for (a, b) in found.events.iter().zip(&expected.events) {
        assert_same_event(a, b);
    }
}
