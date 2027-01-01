use super::*;
use crate::constants::R_EARTH;
use crate::ephem::CentralBody;
use crate::ephem::sun_direction_eci;
use crate::orbit::{OrbitSpec, Propagator, beta_angle_rad};
use crate::shadow::central_shadow_factor;

fn polar_orbit_with_beta_zero() -> OrbitSpec {
    let epoch = Epoch::parse("2027-06-01T00:00:00Z").expect("epoch");
    let s = sun_direction_eci(epoch);
    let raan = s.y.atan2(s.x);
    let mut orbit = OrbitSpec::circular(
        epoch,
        Qty::from_raw(550e3),
        Qty::from_raw(90f64.to_radians()),
        Qty::from_raw(raan),
    );
    orbit.propagator = Propagator::Kepler;
    orbit
}

fn spec(shadow: ShadowModel) -> TimelineSpec {
    let orbit = polar_orbit_with_beta_zero();
    let span = orbit.period_s();
    TimelineSpec {
        sampling: OrbitSampling::new(orbit, Qty::from_raw(span), Qty::from_raw(5.0)),
        attitude: AttitudeLaw::SunPointing {
            axis: Vec3::Z,
            secondary: Vec3::Y,
            reference: None,
        },
        shadow,
    }
}

/// 550 km 円軌道・β = 0 の日陰率: 円柱影で (1/π)·acos(√(h²+2Rh)/r) ≈ 0.372。
#[test]
fn eclipse_fraction_at_550_km_beta_zero() {
    let sp = spec(ShadowModel::Cylindrical);
    let orbit = sp.sampling.orbit.elements().expect("elements");
    let beta = beta_angle_rad(orbit, orbit.epoch).expect("β");
    assert!(beta.abs() < 1e-6, "β = {beta}");
    let h = 550e3;
    let r = R_EARTH + h;
    let expected = ((h * h + 2.0 * R_EARTH * h).sqrt() / r).acos() / core::f64::consts::PI;
    let samples = build(&sp).expect("timeline");
    let eclipse = 1.0 - mean_sunlit(&samples);
    assert!(
        (eclipse - expected).abs() < 0.002,
        "{eclipse} vs {expected}"
    );
    assert!((0.37..=0.38).contains(&eclipse), "{eclipse}");
    // 円錐影では半影の分だけわずかに変わるが 0.37〜0.38 の範囲
    let conical = 1.0 - mean_sunlit(&build(&spec(ShadowModel::Conical)).expect("timeline"));
    assert!((0.37..=0.38).contains(&conical), "{conical}");
    // 日陰は 1 区間、長さは約 35.8 分
    let w = shadow_windows(&samples, 0.5);
    assert_eq!(w.len(), 1, "{w:?}");
    let minutes = w[0].duration.value() / 60.0;
    let expected_min = expected * sp.sampling.orbit.cycle().length_s() / 60.0;
    // 端はサンプルの時刻なので刻み（5 s）の分だけ短くなりうる
    assert!((minutes - expected_min).abs() < 0.2, "{minutes} min");
}

#[test]
fn samples_are_consistent() {
    let samples = build(&spec(ShadowModel::Conical)).expect("timeline");
    let last = samples.last().expect("sample");
    assert!((last.t_s - polar_orbit_with_beta_zero().period_s()).abs() < 1e-9);
    for s in samples.iter().step_by(50) {
        assert!((s.sun_dir_eci.norm() - 1.0).abs() < 1e-12);
        // 太陽指向: 機体 +Z が太陽を向く
        let z = s.sun_dir_body();
        assert!((z - Vec3::Z).norm() < 1e-9, "{z:?}");
        let nadir = s.nadir_body();
        assert!((s.to_eci(nadir) + s.r_eci.normalized().expect("nonzero")).norm() < 1e-9);
        assert!(s.sun_distance_m > 1.4e11 && s.sun_distance_m < 1.6e11);
    }
}

#[test]
fn sample_times_cover_span() {
    assert_eq!(
        sample_times(10.0, 2.5).expect("times"),
        vec![0.0, 2.5, 5.0, 7.5, 10.0]
    );
    assert_eq!(
        sample_times(10.0, 4.0).expect("times"),
        vec![0.0, 4.0, 8.0, 10.0]
    );
    assert_eq!(sample_times(0.0, 4.0).expect("times"), vec![0.0]);
    assert!(sample_times(10.0, 0.0).is_err());
    assert!(sample_times(-1.0, 1.0).is_err());
    assert!(sample_times(1e9, 1e-3).is_err());
}

#[test]
fn contiguous_windows() {
    let t = [0.0, 10.0, 20.0, 30.0, 40.0, 50.0];
    let f = [false, true, true, false, true, true];
    let w = windows(&t, &f);
    assert_eq!(w.len(), 2);
    assert_eq!(w[0].start.value(), 10.0);
    assert_eq!(w[0].end.value(), 20.0);
    assert_eq!(w[1].duration.value(), 10.0);
}

#[test]
fn empty_and_all_true() {
    assert!(windows(&[], &[]).is_empty());
    let w = windows(&[0.0, 5.0], &[true, true]);
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].duration.value(), 5.0);
}

#[test]
fn beta_override_sets_raan_at_start() {
    let mut sp = spec(ShadowModel::Conical);
    sp.sampling.span = Qty::from_raw(600.0);
    for beta_deg in [-30.0_f64, 0.0, 25.0, 60.0] {
        sp.sampling.beta = Some(Qty::from_raw(beta_deg.to_radians()));
        let resolved = sp.resolved_orbit().expect("reaches beta");
        let orbit = resolved.elements().expect("elements");
        let beta = beta_angle_rad(orbit, orbit.epoch).expect("β").to_degrees();
        assert!((beta - beta_deg).abs() < 1e-9, "{beta} vs {beta_deg}");
        // build も同じ軌道を使う
        let first = build(&sp).expect("timeline")[0];
        let expected = orbit.state_at(0.0).expect("state").r_eci;
        assert!((first.r_eci - expected).norm() < 1e-6);
    }
    sp.sampling.beta = None;
    assert_eq!(
        sp.resolved_orbit()
            .expect("as is")
            .elements()
            .expect("elements")
            .elements
            .raan,
        sp.sampling
            .orbit
            .elements()
            .expect("elements")
            .elements
            .raan
    );
}

#[test]
fn time_mean_and_cumulative_trapezoid() {
    let t = [0.0, 1.0, 3.0];
    let v = [0.0, 2.0, 2.0];
    // ∫ = 1 + 4 = 5、期間 3
    assert_eq!(cumulative_trapezoid(&t, &v), vec![0.0, 1.0, 5.0]);
    assert!((time_mean(&t, &v) - 5.0 / 3.0).abs() < 1e-15);
    assert!(time_mean(&[], &[]).is_nan());
    assert_eq!(time_mean(&[2.0], &[7.0]), 7.0);
    assert_eq!(time_mean(&[1.0, 1.0], &[4.0, 9.0]), 4.0);
    assert_eq!(cumulative_trapezoid(&t, &v[..2]).len(), 2);
}

/// サンプルの取り方は JSON では時系列の同じ階層に並ぶ（`orbit`・`span`・`step`・`beta` を `attitude` と並べて書く）。
#[test]
fn sampling_is_flattened_in_json() {
    let mut sp = spec(ShadowModel::Conical);
    sp.sampling.beta = Some(Qty::from_raw(0.5));
    let json = serde_json::to_value(&sp).expect("JSON");
    for key in ["orbit", "span", "step", "beta", "attitude", "shadow"] {
        assert!(json.get(key).is_some(), "{key}: {json}");
    }
    assert!(json.get("sampling").is_none());
    let back: TimelineSpec = serde_json::from_value(json).expect("round trip");
    assert_eq!(back.sampling.beta, sp.sampling.beta);
    assert_eq!(back.sampling.step, sp.sampling.step);
}

/// サンプルの時刻では、任意の時刻の評価（`TimelineEvaluator::at`）が `build` の点と同じになる。
#[test]
fn evaluator_matches_build_at_sample_times() {
    let sp = spec(ShadowModel::Conical);
    let samples = build(&sp).expect("timeline");
    let ev = TimelineEvaluator::new(&sp).expect("evaluator");
    for s in samples.iter().step_by(37) {
        assert_eq!(ev.at(s.t_s), *s);
    }
}

/// 円柱影の蝕の長さ（日照が 1 → 0 と 0 → 1 に変わる時刻の差）は、半角 asin(R/r) から周期 × asin(R/r)/π。
/// 時刻は日照率の境を二分法で求めるので、サンプルの刻み（60 s）よりずっと小さい誤差で一致する。
#[test]
fn shadow_edges_give_the_analytic_eclipse_duration() {
    let mut sp = spec(ShadowModel::Cylindrical);
    sp.sampling.step = Qty::from_raw(60.0);
    let ev = TimelineEvaluator::new(&sp).expect("evaluator");
    let edges = ev.shadow_edges(0.0, sp.sampling.span.value());
    // 円柱影では本影と半影の接触が重なるので、各接触は 1 回ずつ返す。
    assert_eq!(edges.len(), 2, "{edges:?}");
    let (entry, exit) = (edges[0], edges[1]);
    let r = R_EARTH + 550e3;
    let expected =
        sp.sampling.orbit.cycle().length_s() * (R_EARTH / r).asin() / core::f64::consts::PI;
    assert!(
        (exit - entry - expected).abs() < 1.0,
        "{} vs {expected}",
        exit - entry
    );
}

/// 回転座標系の軌跡（ラグランジュ点）の幾何: 太陽–地球 L2 は地球の向こう側にあり、太陽・地球は探査機から同じ側
/// （太陽–探査機–地球の角 SPE ≈ 0°、地球での太陽–地球–探査機の角 SEP ≈ 180°）。L1 は地球と太陽の間で SPE ≈ 180°、SEP ≈ 0°。
#[test]
fn sun_earth_libration_points_have_the_hand_derived_angles() {
    use crate::ephem::CentralBody;
    use crate::orbit::SynodicSpec;
    use crate::orbit::cr3bp::LibrationPoint;
    let epoch = Epoch::parse("2030-01-01T00:00:00Z").expect("epoch");
    let day = 86_400.0;
    for (point, sep_deg, spe_deg) in [
        (LibrationPoint::L2, 180.0, 0.0),
        (LibrationPoint::L1, 0.0, 180.0),
    ] {
        let orbit = Trajectory::Synodic(SynodicSpec::new(
            epoch,
            CentralBody::Sun,
            CentralBody::Earth,
            point,
            None,
        ));
        let times: Vec<f64> = (0..6).map(|i| f64::from(i) * 60.0 * day).collect();
        for g in geometry::geometry_at(&orbit, epoch, &times).expect("geometry") {
            // L1・L2 は地球の近く（γ·d ≈ 0.01 d）なので、太陽の方向の角のずれは 1e-2 rad 以内の幾何誤差でなく定義どおり 0 か 180°
            assert!(
                (g.sep_rad.to_degrees() - sep_deg).abs() < 1e-6,
                "{point:?} sep {}",
                g.sep_rad.to_degrees()
            );
            assert!(
                (g.spe_rad.to_degrees() - spe_deg).abs() < 1e-3,
                "{point:?} spe {}",
                g.spe_rad.to_degrees()
            );
        }
    }
}

/// 日陰を作る天体: 地球–月系の L1（地球と月の間）は、月食のとき地球の本影に入る。中心天体（月）だけを見ると日照 1 のまま
/// （地球は影を作る天体として足されている）。2022-11-08 の皆既月食の最大の時刻（約 10:59 UTC。月の暦の精度で本影の中心から 0.5 本影半径以内）。
#[test]
fn earth_moon_l1_is_in_the_earth_umbra_during_a_total_lunar_eclipse() {
    use crate::ephem::CentralBody;
    use crate::orbit::SynodicSpec;
    use crate::orbit::cr3bp::LibrationPoint;
    let epoch = Epoch::parse("2022-11-08T10:59:00Z").expect("epoch");
    let orbit = Trajectory::Synodic(SynodicSpec::new(
        epoch,
        CentralBody::Earth,
        CentralBody::Moon,
        LibrationPoint::L1,
        None,
    ));
    assert_eq!(orbit.central(), CentralBody::Moon);
    let sp = TimelineSpec::new(
        orbit,
        AttitudeLaw::SunPointing {
            axis: Vec3::Z,
            secondary: Vec3::Y,
            reference: None,
        },
        Qty::from_raw(0.0),
        Qty::from_raw(60.0),
    );
    let s = &build(&sp).expect("timeline")[0];
    assert_eq!(s.sunlit, 0.0);
    // 中心天体（月）だけなら、月の影は月の向こう側に伸びるので、手前の L1 は月の影の外で日照
    let r_sun = CentralBody::Moon.relative_position_m(Body::Sun, epoch);
    assert_eq!(
        central_shadow_factor(CentralBody::Moon, s.r_eci, r_sun, sp.shadow),
        1.0
    );
}

/// 低い月周回軌道の時系列の作り方。時刻 `start` から `hours` 時間の間 30 s ごと。
fn lunar_spec(start: &str, hours: f64) -> TimelineSpec {
    let epoch = Epoch::parse(start).expect("epoch");
    let mut o = OrbitSpec::circular_about(
        CentralBody::Moon,
        epoch,
        Qty::from_raw(100e3),
        Qty::from_raw(1.0),
        Qty::ZERO,
    );
    o.propagator = Propagator::Kepler;
    TimelineSpec::new(
        Trajectory::Elements(o),
        AttitudeLaw::SunPointing {
            axis: Vec3::Z,
            secondary: Vec3::Y,
            reference: None,
        },
        Qty::from_raw(hours * 3600.0),
        Qty::from_raw(30.0),
    )
}

/// 低い月周回軌道の日照率（[`lunar_spec`] の時系列）。
fn lunar_sunlit(start: &str, hours: f64) -> Vec<f64> {
    build(&lunar_spec(start, hours))
        .expect("timeline")
        .iter()
        .map(|s| s.sunlit)
        .collect()
}

/// 総月食（2029-06-26、極大 03:23:22 TD、本影食分 1.8436。NASA の月食カタログ LE2001-2100）の間、
/// 低い月周回軌道は地球の本影に入り続け、1 週間後には（月自身の影の蝕だけで）入らない。
#[test]
fn lunar_orbiter_enters_the_earth_umbra_during_a_lunar_eclipse() {
    // 本影は月の裏側ではなく、地球が太陽を隠す間ずっと続く。軌道 1 周（約 2 時間）の間に月の日陰を出ても、本影の中なので 0 のまま。
    let during = lunar_sunlit("2029-06-26T02:00:00Z", 2.0);
    assert!(
        during.iter().all(|&f| f == 0.0),
        "umbra throughout totality"
    );
    // 1 週間後は、軌道の一部が月自身の影に入るだけで、全周が蝕にはならない
    let week = lunar_sunlit("2029-07-03T02:00:00Z", 2.0);
    assert!(week.contains(&1.0));
}

/// 部分月食（2035-08-19、極大 01:11 UT 頃）の日の月周回: 月の影と地球の影が別の区間として出る。
/// 区間は蝕の境界の探索（`eclipse_intervals`）と一致し（端はサンプルの時刻なので、基本格子の刻みまで内側）、
/// 月の影は縁が急（半影は数十秒）、地球の半影は数時間続く。
#[test]
fn caster_windows_separate_the_moon_and_earth_shadows() {
    let sp = lunar_spec("2035-08-18T22:00:00Z", 6.0);
    let orbit = sp.resolved_orbit().expect("orbit");
    let samples = build(&sp).expect("timeline");
    let shadows = caster_windows(&orbit, &samples);
    let casters: Vec<_> = shadows.iter().map(|w| (w.caster, w.central)).collect();
    assert_eq!(
        casters,
        [(CentralBody::Moon, true), (CentralBody::Earth, false)]
    );
    let span = sp.sampling.span.value();
    let track = orbit.track(span, orbit.table_step_s()).expect("track");
    let exact = eclipse_intervals(&orbit, &track, span, sp.shadow).expect("intervals");
    for (got, want) in shadows.iter().zip(&exact) {
        assert_eq!(got.caster, want.caster);
        for (g, w) in [(&got.outer, &want.outer), (&got.umbra, &want.umbra)] {
            assert_eq!(g.len(), w.len(), "{:?}", got.caster);
            for (g, w) in g.iter().zip(w) {
                assert!((g.start.value() - w.start).abs() <= 30.0);
                assert!((g.end.value() - w.end).abs() <= 30.0);
            }
        }
    }
    let (moon, earth) = (&shadows[0], &shadows[1]);
    for u in &moon.umbra {
        let o = moon
            .outer
            .iter()
            .find(|o| o.start <= u.start && u.end <= o.end)
            .expect("the umbra is inside a penumbra window");
        assert!(o.duration.value() - u.duration.value() < 120.0);
    }
    assert!(
        earth
            .outer
            .iter()
            .any(|o| o.duration.value() > 2.0 * 3600.0)
    );
}

/// 新月の近くでない地球の周回で影を落とすのは地球だけ。影に入らない期間では何も返さない。
#[test]
fn caster_windows_of_an_earth_orbit_hold_the_earth_only() {
    let sp = spec(ShadowModel::Conical);
    let samples = build(&sp).expect("timeline");
    let shadows = caster_windows(sp.orbit(), &samples);
    assert_eq!(shadows.len(), 1);
    assert!(shadows[0].central && shadows[0].caster == CentralBody::Earth);
    assert_eq!(shadows[0].umbra.len(), 1);
    // 全日照の区間だけなら、影を落とした天体は無い
    let lit: Vec<_> = samples.into_iter().filter(|s| s.sunlit >= 1.0).collect();
    assert!(caster_windows(sp.orbit(), &lit).is_empty());
}

/// 日食（2027-08-02、食の最大 10:07 UT 頃）のころ、静止軌道の高さの極軌道の衛星は月の影に入る: 日照率は月の影の分だけ下がり、
/// 影の区間は月のものとして出て、探索の区間と時系列のサンプルが一致する。月を数えない（中心天体だけの）日照率は、その間も 1。
#[test]
fn an_earth_orbiter_enters_the_moon_shadow_during_a_solar_eclipse() {
    let epoch = Epoch::parse("2027-08-02T04:00:00Z").expect("epoch");
    // 食の最大の時刻に、太陽の方向（月の影の軸はその近くを通る）に来る極軌道
    let greatest = Epoch::parse("2027-08-02T10:07:00Z").expect("epoch");
    let sun = sun_direction_eci(greatest);
    let mut o = OrbitSpec::circular(
        epoch,
        Qty::from_raw(35_786e3),
        Qty::from_raw(90f64.to_radians()),
        Qty::from_raw(sun.y.atan2(sun.x)),
    );
    o.propagator = Propagator::Kepler;
    let n = core::f64::consts::TAU / o.period_s();
    o.elements.mean_anomaly = Qty::from_raw(sun.z.asin() - n * greatest.seconds_since(epoch));
    let sp = TimelineSpec::new(
        Trajectory::Elements(o),
        AttitudeLaw::SunPointing {
            axis: Vec3::Z,
            secondary: Vec3::Y,
            reference: None,
        },
        Qty::from_raw(12.0 * 3600.0),
        Qty::from_raw(60.0),
    );
    let orbit = sp.resolved_orbit().expect("orbit");
    let samples = build(&sp).expect("timeline");
    let shadows = caster_windows(&orbit, &samples);
    let moon = shadows
        .iter()
        .find(|w| w.caster == CentralBody::Moon)
        .expect("the Moon's shadow");
    assert!(!moon.central);
    let inside: Vec<_> = samples.iter().filter(|s| s.shadow.caster < 1.0).collect();
    assert!(
        inside
            .iter()
            .all(|s| s.shadow.central == 1.0 && s.sunlit == s.shadow.caster)
    );
    let track = orbit
        .track(sp.sampling.span.value(), orbit.table_step_s())
        .expect("track");
    let exact =
        eclipse_intervals(&orbit, &track, sp.sampling.span.value(), sp.shadow).expect("intervals");
    assert_eq!(moon.outer.len(), exact[1].outer.len());
    for (g, w) in moon.outer.iter().zip(&exact[1].outer) {
        assert!((g.start.value() - w.start).abs() <= 60.0);
        assert!((g.end.value() - w.end).abs() <= 60.0);
    }
}

/// `eclipse_intervals` の本影の端は、同じ軌道の時系列のサンプルに入る蝕の境界と同じ時刻で、区間の中のサンプルは日照率 0、
/// 外側のサンプルは 0 より大きい（端の許容は境界を詰める時刻幅 `SHADOW_EDGE_TOL_S`）。
#[test]
fn eclipse_intervals_agree_with_the_timeline_samples() {
    let sp = spec(ShadowModel::Conical);
    let orbit = sp.sampling.orbit.clone();
    let span = orbit.cycle().length_s();
    let track = orbit.track(span, orbit.table_step_s()).expect("track");
    let shadows = eclipse_intervals(&orbit, &track, span, ShadowModel::Conical).expect("intervals");
    assert_eq!(shadows.len(), 2);
    assert_eq!(shadows[0].caster, CentralBody::Earth);
    assert_eq!(shadows[0].umbra.len(), 1);
    // 新月の近くではないので、月の影には入らない
    assert_eq!(shadows[1].caster, CentralBody::Moon);
    assert!(shadows[1].outer.is_empty());
    let samples = build(&sp).expect("timeline");
    let tol = crate::shadow::SHADOW_EDGE_TOL_S;
    for u in &shadows[0].umbra {
        for edge in [u.start, u.end] {
            assert!(
                samples.iter().any(|s| (s.t_s - edge).abs() <= tol),
                "no sample at the umbra edge {edge}"
            );
        }
        for s in samples
            .iter()
            .filter(|s| s.t_s > u.start + tol && s.t_s < u.end - tol)
        {
            assert!(s.sunlit < 1e-9, "{} at {}", s.sunlit, s.t_s);
        }
        for s in samples
            .iter()
            .filter(|s| s.t_s < u.start - tol || s.t_s > u.end + tol)
        {
            assert!(s.sunlit > 0.0, "{} at {}", s.sunlit, s.t_s);
        }
    }
    // 外側（半影を含む）の区間は本影を含む
    let o = &shadows[0].outer[0];
    assert!(o.start <= shadows[0].umbra[0].start && shadows[0].umbra[0].end <= o.end);
}

/// 蝕の接触を足さないとき（日陰の無い β）の `samples` は、構築済みの表（`at`）から求めても、軌道を伝播し直した基本格子の状態と同じ。
/// 数値伝播（J2）で、基本格子の点は表の格子の点に重なるので、補間を通さず一致する（許容 1 mm）。
#[test]
fn samples_without_eclipse_contacts_equal_a_fresh_propagation_of_the_base_grid() {
    use crate::force::{ForceConfig, GravityModel};
    let mut sp = spec(ShadowModel::Conical);
    sp.sampling.beta = Some(Qty::from_raw(1.18)); // 日陰の無い β（最大 68.1° の内側で、日陰が出る 67° より上）
    sp.sampling.orbit.elements_mut().expect("el").propagator = Propagator::Numerical {
        forces: ForceConfig::gravity_only(GravityModel::J2),
    };
    let ev = TimelineEvaluator::new(&sp).expect("evaluator");
    let got = ev.samples().expect("samples");
    let base = sp.sampling.states().expect("states");
    assert_eq!(got.len(), base.len());
    for (g, p) in got.iter().zip(&base) {
        assert!((g.state().r_eci - p.state.r_eci).norm() < 1e-3);
        assert_eq!(g.t_s, p.t_s);
    }
}
