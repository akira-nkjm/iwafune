//! `orbit.geometry` のテスト。期待値は導出（手計算・上下限）から決める。

use super::*;
use sat_astro::constants::{AU, C_LIGHT, SECONDS_PER_DAY};
use sat_astro::orbit::{OrbitElements, OrbitSpec, Propagator};

fn epoch() -> Epoch {
    Epoch::parse("2027-04-01T00:00:00Z").expect("epoch")
}

fn leo() -> (OrbitSpec, f64) {
    let o = OrbitSpec::circular(
        epoch(),
        Qty::from_raw(550.0e3),
        Qty::from_raw(0.9),
        Qty::from_raw(0.3),
    );
    let a = o.elements.semi_major_axis.value();
    (o, a)
}

/// 日心 1.5 AU の円軌道（黄道面。1 周は約 1.84 年）。
fn cruise() -> OrbitSpec {
    let eps = sat_astro::ephem::ecliptic_normal_eci().z.acos();
    let elements = OrbitElements {
        semi_major_axis: Qty::from_raw(1.5 * AU),
        eccentricity: 0.0,
        inclination: Qty::from_raw(eps),
        raan: Qty::from_raw(0.0),
        arg_perigee: Qty::from_raw(0.0),
        mean_anomaly: Qty::from_raw(0.0),
    };
    let mut o = OrbitSpec::new(epoch(), elements, Propagator::Kepler);
    o.central = CentralBody::Sun;
    o
}

fn leg_input(phase: Option<&str>, orbit: OrbitSpec, days: Option<f64>) -> GeometryLegInput {
    GeometryLegInput {
        phase: phase.map(str::to_owned),
        orbit: orbit.into(),
        duration: days.map(|d| Qty::from_raw(d * SECONDS_PER_DAY)),
    }
}

fn run(legs: Vec<GeometryLegInput>) -> GeometryOutput {
    Geometry::run(&GeometryInput { legs }).expect("run")
}

/// 地球を回る円軌道（1 周）: 地球距離はどこでも軌道半径（最小・最大とも）、光の伝搬時間 = 半径 / 光速、
/// 太陽距離は地球の日心距離 ± 軌道半径 ⊂ AU(1 ± 0.0168) ± 軌道半径。期間は軌道の 1 周で、書かれた期間が無いことを出力が示す。
#[test]
fn leo_one_cycle() {
    let (o, a) = leo();
    let period = o.period_s();
    let out = run(vec![leg_input(None, o, None)]);
    let l = &out.legs[0];
    assert_eq!(l.span_basis, GeometrySpanBasis::OneCycle);
    assert!((l.span.value() - period).abs() < 1e-9);
    assert_eq!(l.central, CentralBody::Earth);
    for d in [&l.earth_distance.min, &l.earth_distance.max] {
        assert!((d.value.value() / a - 1.0).abs() < 1e-9);
    }
    assert!((l.light_time_max.value.value() * C_LIGHT / a - 1.0).abs() < 1e-9);
    for d in [&l.sun_distance.min, &l.sun_distance.max] {
        let v = d.value.value();
        assert!(
            v >= AU * (1.0 - 0.0168) - a && v <= AU * (1.0 + 0.0168) + a,
            "{v}"
        );
    }
    assert!(l.sun_distance.min.value.value() <= l.sun_distance.max.value.value());
    assert_eq!(l.series.t.len(), l.series.channels[0].values.len());
    assert_eq!(l.series.channels.len(), 4);
}

/// 区間の並びは入力の順、期間はフェーズの期間（書かれていれば）。300 日の LEO の太陽距離は 1 年の中の近日点・遠日点の近くまで動く。
#[test]
fn legs_keep_order_and_use_the_phase_duration() {
    let (o, _) = leo();
    let out = run(vec![
        leg_input(Some("LAUNCH"), o.clone(), Some(1.0)),
        leg_input(Some("CRUISE"), cruise(), Some(300.0)),
        leg_input(None, o, None),
    ]);
    let phases: Vec<_> = out.legs.iter().map(|l| l.phase.as_deref()).collect();
    assert_eq!(phases, [Some("LAUNCH"), Some("CRUISE"), None]);
    let cruise = &out.legs[1];
    assert_eq!(cruise.span_basis, GeometrySpanBasis::PhaseDuration);
    assert!((cruise.span.value() - 300.0 * SECONDS_PER_DAY).abs() < 1e-6);
    assert!(
        (cruise.sample_step.value() * SAMPLES_PER_LEG as f64 - cruise.span.value()).abs() < 1e-6
    );
}

/// 日心 1.5 AU の円軌道: 太陽距離は最小・最大とも 1.5 AU、地球距離は [0.5 − e, 2.5 + e] AU（e = 0.0168。地球の日心距離 AU(1 ± e) から）、
/// 最小の SEP は 0° 以上 180° 以下、最大の光の伝搬時間は地球距離の最大 / 光速（日付も同じ）。
#[test]
fn heliocentric_leg_bounds_and_consistency() {
    let out = run(vec![leg_input(
        Some("CRUISE"),
        cruise(),
        Some(2.0 * 365.25),
    )]);
    let l = &out.legs[0];
    for d in [&l.sun_distance.min, &l.sun_distance.max] {
        assert!((d.value.value() / (1.5 * AU) - 1.0).abs() < 1e-9);
    }
    let (min, max) = (
        l.earth_distance.min.value.value(),
        l.earth_distance.max.value.value(),
    );
    assert!(
        min >= (0.5 - 0.0168) * AU && max <= (2.5 + 0.0168) * AU,
        "{} {}",
        min / AU,
        max / AU
    );
    assert!(max > 2.4 * AU && min < 0.6 * AU);
    assert!((l.light_time_max.value.value() - max / C_LIGHT).abs() < 1e-6 * max / C_LIGHT);
    assert!((0.0..=std::f64::consts::PI).contains(&l.sep_min.value.value()));
    assert_eq!(l.ephemeris, EphemerisSource::Analytic);
}

/// 期間の決め方: 1 回限りの期間が最優先、次にフェーズの期間、なければ 1 周。
#[test]
fn span_rule() {
    let periodic = Cycle::Periodic { period_s: 100.0 };
    let d = Some(Qty::from_raw(40.0));
    assert_eq!(
        leg_span(Cycle::OneOff { span_s: 7.0 }, d),
        (7.0, GeometrySpanBasis::OneOff)
    );
    assert_eq!(
        leg_span(periodic, d),
        (40.0, GeometrySpanBasis::PhaseDuration)
    );
    assert_eq!(
        leg_span(periodic, None),
        (100.0, GeometrySpanBasis::OneCycle)
    );
}

#[test]
fn rejects_no_legs_and_bad_spans() {
    assert!(Geometry::run(&GeometryInput { legs: vec![] }).is_err());
    let (o, _) = leo();
    assert!(
        Geometry::run(&GeometryInput {
            legs: vec![leg_input(None, o, Some(0.0))]
        })
        .is_err()
    );
}

/// どこも解析式の暦（読む組の天体の集合を見るためのもの）。
fn analytic_source(_: Body, _: Epoch) -> EphemerisSource {
    EphemerisSource::Analytic
}

/// 軌道が（1 時間の区間で）読む天体（順序は読み始めの順、重複なし）。
fn bodies_read(orbit: &Trajectory) -> Vec<Body> {
    let mut out = Vec::new();
    for (b, _) in reads_of(
        orbit,
        epoch(),
        epoch().plus_seconds(3600.0),
        &analytic_source,
    ) {
        if !out.contains(&b) {
            out.push(b);
        }
    }
    out
}

/// 出所の判定に使う天体は、伝播が実際に読む天体。解析的な地球周回は太陽だけ（月を読まない）。数値伝播の既定の地球モデルは月も読み、
/// 太陽だけを覆う部分表では DE440 と言えない。期間つきの軌道は中身を見る（連鎖はすべての弧を見る）。固体潮汐は月を読む。
#[test]
fn the_ephemeris_source_follows_the_bodies_the_propagation_reads() {
    use sat_astro::force::{ForceConfig, GravityModel};
    use sat_astro::math::Vec3;
    use sat_astro::orbit::StateSpec;
    use sat_astro::state::OrbitState;
    let (leo, _) = leo();
    // 解析的な地球周回（J2）: 太陽だけ
    let analytic = Trajectory::Elements(leo.clone());
    assert_eq!(bodies_read(&analytic), vec![Body::Sun]);
    // 数値伝播（要素・既定の第三体は太陽と月）: 月も読む
    let mut numerical = leo.clone();
    numerical.propagator = Propagator::Numerical {
        forces: ForceConfig::deep_space_defaults(CentralBody::Earth),
    };
    assert_eq!(
        bodies_read(&Trajectory::Elements(numerical.clone())),
        vec![Body::Sun, Body::Moon]
    );
    // 状態ベクトルの軌道
    let state = StateSpec::with_defaults(
        epoch(),
        CentralBody::Earth,
        OrbitState {
            r_eci: Vec3::new(7.0e6, 0.0, 0.0),
            v_eci: Vec3::new(0.0, 7.5e3, 0.0),
        },
        3600.0,
        None,
    );
    let state = Trajectory::State(state);
    assert!(bodies_read(&state).contains(&Body::Moon));
    // 期間つきの軌道の中の数値伝播も同じ
    let spanned = Trajectory::Elements(numerical).with_span(3600.0);
    assert!(bodies_read(&spanned).contains(&Body::Moon));
    // 月を第三体に入れない地球周回の数値伝播は太陽だけ。固体潮汐は月を読む
    let mut forces = ForceConfig::gravity_only(GravityModel::J2);
    forces.third_bodies = vec![Body::Sun];
    let mut orbit = leo;
    orbit.propagator = Propagator::Numerical {
        forces: forces.clone(),
    };
    assert_eq!(
        bodies_read(&Trajectory::Elements(orbit.clone())),
        vec![Body::Sun]
    );
    forces.solid_tide = true;
    orbit.propagator = Propagator::Numerical { forces };
    assert!(bodies_read(&Trajectory::Elements(orbit)).contains(&Body::Moon));
    // 太陽を回る軌道: 中心天体の太陽は重ならずに 1 回だけ
    assert_eq!(
        bodies_read(&Trajectory::Elements(cruise())),
        vec![Body::Sun]
    );
}

/// 元期を付け替えた太陽–地球のハローは、位相の基準元期（区間の外。表の外でもありうる）の太陽の位置も読む。
/// 出所の判定は区間の両端だけでなく、この（太陽, 基準元期）の組を含めること。連鎖・期間つきの中のハローも同じ。
#[test]
fn a_rebased_halo_reads_the_sun_at_its_phase_reference_epoch() {
    use sat_astro::orbit::cr3bp::{Branch, LibrationPoint};
    use sat_astro::orbit::{HaloSpec, SynodicSpec};
    let reference = epoch();
    let halo = SynodicSpec::new(
        reference,
        CentralBody::Sun,
        CentralBody::Earth,
        LibrationPoint::L2,
        Some(HaloSpec {
            amplitude_z_m: 120_000e3,
            branch: Branch::North,
        }),
    );
    let start = reference.plus_seconds(100.0 * SECONDS_PER_DAY);
    let end = start.plus_seconds(10.0 * SECONDS_PER_DAY);
    let rebased = Trajectory::Synodic(halo)
        .starting_at(start)
        .expect("rebased halo");
    let reads = reads_of(&rebased, start, end, &analytic_source);
    assert!(reads.contains(&(Body::Sun, reference)), "{reads:?}");
    let spanned = rebased.with_span(10.0 * SECONDS_PER_DAY);
    assert!(reads_of(&spanned, start, end, &analytic_source).contains(&(Body::Sun, reference)));
}

/// 窓 `[from, to]` の中の `body` だけが DE440 の暦の出所。
fn covered_in(from: Epoch, to: Epoch, covered: Body) -> impl Fn(Body, Epoch) -> EphemerisSource {
    move |b, e| {
        if b == covered && e.seconds_since(from) >= 0.0 && to.seconds_since(e) >= 0.0 {
            EphemerisSource::De440
        } else {
            EphemerisSource::Analytic
        }
    }
}

/// 読む組がすべて暦の DE440 の範囲か（`source_for_reads` と同じ規則）。
fn all_de440(reads: &[(Body, Epoch)], source: &dyn Fn(Body, Epoch) -> EphemerisSource) -> bool {
    !reads.is_empty()
        && reads
            .iter()
            .all(|(b, t)| source(*b, *t) == EphemerisSource::De440)
}

/// 連鎖で、後の弧だけが使う天体（火星の摂動）は、その弧の期間で読む。火星の表が後の弧だけを覆うなら、前の弧の始めで火星を
/// 読まないので、読む組はすべて DE440 の範囲になる（全体の両端で見ると前の弧の始めが表の外で解析式になる）。
#[test]
fn a_body_only_a_later_arc_uses_is_read_over_that_arcs_period_only() {
    use sat_astro::force::{ForceConfig, GravityModel};
    let (leo, _) = leo();
    let day = SECONDS_PER_DAY;
    let first = Trajectory::Elements(leo.clone()).with_span(day);
    let mut second_spec = Trajectory::Elements(leo)
        .starting_at(epoch().plus_seconds(day))
        .expect("rebased")
        .elements()
        .cloned()
        .expect("elements");
    let mut forces = ForceConfig::gravity_only(GravityModel::J2);
    forces.third_bodies = vec![Body::Sun, Body::Mars];
    second_spec.propagator = Propagator::Numerical { forces };
    let second = Trajectory::Elements(second_spec).with_span(day);
    let chain = Trajectory::chain(vec![first, second]).expect("chain");
    let (start, end) = (epoch(), epoch().plus_seconds(2.0 * day));
    let mid = epoch().plus_seconds(day);
    let source = |b: Body, e: Epoch| match b {
        Body::Mars => covered_in(mid, end, Body::Mars)(b, e),
        _ => EphemerisSource::De440,
    };
    let reads = reads_of(&chain, start, end, &source);
    assert!(reads.contains(&(Body::Mars, mid)), "{reads:?}");
    assert!(reads.contains(&(Body::Mars, end)), "{reads:?}");
    assert!(!reads.contains(&(Body::Mars, start)), "{reads:?}");
    assert!(all_de440(&reads, &source), "{reads:?}");
}

/// 2 天体の回転座標系の軌道は、副天体の主天体まわりの速度を暦の差分（前後 60 秒の位置）から取る。差分の前後が表の外なら、
/// 位置の読みが表の内でも出所は DE440 ではない。短い部分表（元期の 10 秒前から 20 秒後まで）では解析式になる。
#[test]
fn the_velocity_difference_reads_count_toward_the_source() {
    use sat_astro::orbit::cr3bp::{Branch, LibrationPoint};
    use sat_astro::orbit::{HaloSpec, SynodicSpec};
    let halo = SynodicSpec::new(
        epoch(),
        CentralBody::Sun,
        CentralBody::Earth,
        LibrationPoint::L2,
        Some(HaloSpec {
            amplitude_z_m: 120_000e3,
            branch: Branch::North,
        }),
    );
    let (start, end) = (epoch(), epoch().plus_seconds(10.0));
    let source = covered_in(
        epoch().plus_seconds(-10.0),
        epoch().plus_seconds(20.0),
        Body::Sun,
    );
    let reads = reads_of(&Trajectory::Synodic(halo), start, end, &source);
    assert!(
        reads
            .iter()
            .all(|(_, t)| t.seconds_since(start).abs() <= 70.0)
    );
    assert!(
        reads.iter().any(|(_, t)| t.seconds_since(start) <= -60.0),
        "{reads:?}"
    );
    assert!(!all_de440(&reads, &source), "{reads:?}");
}
