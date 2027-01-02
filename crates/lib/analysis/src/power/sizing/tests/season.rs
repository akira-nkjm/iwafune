//! 季節の候補日: 面積は必要面積が最大の候補日で、容量は必要容量が最大の候補日で決まる（最長蝕の日とは限らない）。
//! 親の天体の影の蝕は電池を決める。姿勢則はモードごと。
use super::*;
use crate::orbit::SeasonCandidateKind as Kind;
use crate::power::energy_balance::{EnergyBalance, EnergyBalanceCase, EnergyBalanceInput};
use crate::power::energy_balance::{EnergyBalanceLoad, LoadGrowth};
use crate::power::orbit_generation::{OrbitGeneration, OrbitGenerationInput};
use crate::power::solar::SolarLife;
use sat_astro::ephem::CentralBody;
use sat_astro::force::{ForceConfig, GravityModel};
use sat_astro::orbit::{OrbitSpec, Propagator};
use sat_astro::shadow::ShadowModel;
use sat_astro::time::Epoch;
use sat_astro::timeline::TimelineSpec;

/// 日照も蝕も同じ負荷（100 W）にして、蝕の長さの違いが負荷の違いに混ざらないようにする。
fn flat_load(mut i: SizingInput) -> SizingInput {
    i.loads.modes[0].eclipse = vec![assignment("on")];
    i.options.sunlit_efficiency = Some(Fraction::new(1.0));
    i.options.eclipse_efficiency = Some(Fraction::new(0.81));
    i.options.battery_efficiency = Some(Fraction::new(0.9));
    i
}

/// 同じ設計・同じ負荷で、候補日の時系列の 1 周あたりの収支（面積 `area`）。
fn margin_on(i: &SizingInput, epoch: Epoch, beta: Qty<sat_units::typed::Angle>, area: f64) -> f64 {
    let t = season_timeline_of(&i.timeline, epoch, beta);
    let mut array = i.array.clone();
    array.panels[0].area = Qty::from_raw(area);
    let mut battery = i.batteries[0].clone();
    battery.capacity = Qty::from_raw(1.0e9);
    let cases = i
        .loads
        .modes
        .iter()
        .map(|m| EnergyBalanceCase {
            id: m.id.clone(),
            label: String::new(),
            load: EnergyBalanceLoad::Mode { mode: m.id.clone() },
            attitude: None,
            max_duration: None,
            timing: Default::default(),
        })
        .collect();
    let out = EnergyBalance::run(&EnergyBalanceInput {
        timeline: t,
        array,
        life: Some(SolarLife::Eol),
        batteries: vec![battery],
        loads: i.loads.clone(),
        load_growth: Some(LoadGrowth::Included),
        eclipse_load_threshold: None,
        cases,
        sequence: Vec::new(),
        sequence_timing: Default::default(),
        base_mode: None,
        mode_attitudes: BTreeMap::new(),
        mode_joint_laws: BTreeMap::new(),
    })
    .unwrap();
    out.cases[0].energy_margin_per_orbit.unwrap().value()
}

fn season_timeline_of(
    t: &TimelineSpec,
    epoch: Epoch,
    beta: Qty<sat_units::typed::Angle>,
) -> TimelineSpec {
    let mut p = EclipseSeasonPoint {
        epoch,
        beta,
        umbra: Qty::ZERO,
        penumbra: Qty::ZERO,
    };
    p.beta = beta;
    worst_season(t, &p)
}

/// 太陽の方向が軌道面の法線から外れる β が大きい日は、天頂向きの平板の発電が小さい。
///
/// 手計算: ナディア指向（+Z が地心）で法線 −Z（天頂）の平板は、軌道面内の太陽の角度 θ（天頂から）で
/// `F·η·cosβ·max(0, cosθ)` を発電する。蝕は夜側（|θ| > 90°）にあり平板は暗いので、軌道平均は蝕によらず
/// `F·η·cosβ·⟨max(0, cosθ)⟩ = F·η·cosβ/π`（F = 1361 W/m²、η = 0.3·0.9·0.8 の EOL）。
/// 負荷は日照も蝕も同じなので、必要面積は発電の軌道平均にほぼ反比例し、|β| が最大の日が最長蝕の日より大きい。
#[test]
fn the_day_of_the_largest_beta_sizes_a_zenith_panel() {
    let mut i = flat_load(input());
    i.season.duration = Qty::from_raw(365.0 * 86400.0);
    // J2 のない伝播にする（J2 の周期のずれで 1 周の窓が軌道 1 周からずれ、手計算の平均が 0.25 % ほどずれるため）
    let mut kepler = leo();
    kepler.propagator = Propagator::Kepler;
    i.season.orbit = kepler.clone();
    let span = Qty::from_raw(2.0 * kepler.period_s());
    i.timeline = TimelineSpec::new(kepler, nadir_pointing_z(), span, Qty::from_raw(30.0));
    i.timeline.shadow = ShadowModel::Cylindrical;
    i.array = sap(1.0, -Vec3::Z);
    let season = EclipseSeason::run(&i.season).unwrap();
    let o = Sizing::run(&i).unwrap();
    let ts = o.time_series.as_ref().unwrap();
    let c = &ts.candidates;
    assert_eq!(c[0].kinds[0], Kind::LongestEclipse);
    let big = season
        .beta_max
        .beta
        .value()
        .abs()
        .max(season.beta_min.beta.value().abs());
    assert!(big > season.longest.beta.value().abs() + 0.05);
    let governing = c.iter().find(|x| x.governs_area).unwrap();
    assert_eq!(governing.beta.value().abs(), big);
    assert!(!governing.kinds.contains(&Kind::LongestEclipse));
    let longest = &c[0];
    assert!(governing.required_area.unwrap().value() > longest.required_area.unwrap().value());
    assert_eq!(
        o.required_area.value(),
        governing.required_area.unwrap().value()
    );
    // 逆算の日付と β は面積を決めた候補日
    assert_eq!(ts.epoch, governing.epoch);

    // 発電の係数の手計算: 軌道平均 / 1 m² = F·η·cosβ/π。刻み 30 s（周期 5677 s）の台形則の誤差は、
    // 日照の境の折れ目（|θ| = 90°）で `Δθ²/12` 程度（Δθ = 2π·30/5677 = 0.033 rad で 1e-4）。許容は 1e-3。
    let flux_eta = 1361.0 * 0.3 * 0.9 * 0.8;
    for day in [longest, governing] {
        let t = season_timeline_of(&i.timeline, day.epoch, day.beta);
        // 逆算は太陽までの距離を慣例値（1 AU）に固定した太陽光の強さを使うので、同じ値を置く
        let mut array = i.array.clone();
        array.solar_flux = Some(array.flux(Some(AU)));
        let g = OrbitGeneration::run(&OrbitGenerationInput {
            joint_limits: Vec::new(),
            timeline: t,
            array,
            life: Some(SolarLife::Eol),
        })
        .unwrap()
        .orbit_average
        .value();
        let hand = flux_eta * day.beta.value().cos() / std::f64::consts::PI;
        assert!(
            (g / hand - 1.0).abs() < 1e-3,
            "{g} vs {hand} on {} beta {}",
            day.epoch.to_iso(),
            day.beta.value()
        );
    }

    // 最長蝕の日の面積では、β が最大の日の 1 周の収支は負（従来の逆算では足りなかった）。決めた面積では両方とも収支は正。
    let a_long = longest.required_area.unwrap().value();
    assert!(margin_on(&i, longest.epoch, longest.beta, a_long) >= -1e-6);
    assert!(margin_on(&i, governing.epoch, governing.beta, a_long) < 0.0);
    let a = o.required_area.value();
    assert!(margin_on(&i, governing.epoch, governing.beta, a) >= -1e-6);
    assert!(margin_on(&i, longest.epoch, longest.beta, a) > 0.0);
}

/// 2029-06-26 の月食を含む月周回の軌道（日照も蝕も 100 W）と、その中の最長の蝕。
fn lunar_eclipse_input() -> (SizingInput, crate::orbit::ParentEclipse) {
    let epoch = Epoch::parse("2029-06-24T00:00:00Z").unwrap();
    let mut orbit = OrbitSpec::circular_about(
        CentralBody::Moon,
        epoch,
        Qty::from_raw(100e3),
        Qty::from_raw(1.0),
        Qty::ZERO,
    );
    orbit.propagator = Propagator::Kepler;
    let mut i = flat_load(input());
    i.season = EclipseSeasonInput {
        orbit: orbit.clone(),
        duration: Qty::from_raw(4.0 * 86400.0),
        step: None,
        maneuvers: None,
    };
    let span = Qty::from_raw(orbit.period_s() * 2.0);
    let mut t = TimelineSpec::new(orbit.clone(), sun_pointing_z(), span, Qty::from_raw(30.0));
    t.shadow = ShadowModel::Conical;
    i.timeline = t;
    let season = EclipseSeason::run(&i.season).unwrap();
    let event = season.parent_shadow.unwrap().longest.unwrap();
    (i, event)
}

/// 月周回の軌道で、地球の影の蝕（数時間）が電池を決める。
///
/// 手計算: 負荷は日照も蝕も 100 W、放電効率 0.9、DoD 上限 0.3、満充電から。蝕の間は太陽電池が発電せず電池が 100/0.9 W を出す。
/// 最深の放電は、連続した蝕の間の放電 `D`。地球の本影に入り続ける間（発電 0）は `100·T_umbra/0.9` 以上（その前後の半影の間に
/// 月の影に入る分は、間の日照で充電しうるので下限に数えない）、蝕の全体（本影 + 半影）の間は
/// `100·T_event/0.9` 以下なので、容量 `C = D/0.3` は `100·T_umbra/(0.9·0.3)` 以上 `100·T_event/(0.9·0.3)` 以下。
#[test]
fn a_parent_body_eclipse_sizes_the_battery() {
    let (i, event) = lunar_eclipse_input();
    let period = i.season.orbit.period_s();
    let o = Sizing::run(&i).unwrap();
    let ts = o.time_series.as_ref().unwrap();
    let parent = ts.candidates.last().unwrap();
    assert_eq!(parent.kinds, vec![Kind::ParentEclipse]);
    assert_eq!(parent.eclipse_length, event.duration);
    // 面積は決めない候補日（1 周の収支は連続した蝕の間は成り立たない）。容量はこの日が決める
    assert!(parent.required_area.is_none() && !parent.governs_area);
    assert!(parent.governs_capacity);
    // 期間は、蝕の前の入力の期間（2 周）+ 蝕の長さ + あとの 1 周を含む整数周回
    assert!(parent.span.value() >= event.duration.value() + 3.0 * period);
    assert!(
        (parent.span.value() / period).fract().abs() < 1e-9
            || (parent.span.value() / period).fract() > 1.0 - 1e-9
    );
    let c = o.required_capacity.value();
    let low = 100.0 * event.parent_umbra.value() / (0.9 * 0.3);
    let high = 100.0 * event.duration.value() / (0.9 * 0.3);
    assert!(c >= low && c <= high, "{low} <= {c} <= {high}");
    assert!(
        event.duration.value() > 3.0 * period,
        "a multi-orbit eclipse"
    );
    // 親の天体の影を数えないとき（サンプル日の候補だけ）の容量はずっと小さい
    let others = ts
        .candidates
        .iter()
        .filter(|x| !x.kinds.contains(&Kind::ParentEclipse));
    assert!(
        others
            .map(|x| x.required_capacity.value())
            .fold(0.0, f64::max)
            < 0.5 * c
    );
    // 条件の注意に、容量を決めた日が書かれる
    let note = o.checks.iter().find(|c| c.key == "condition").unwrap();
    assert!(
        note.message.contains("involving a second body"),
        "{}",
        note.message
    );
}

/// 入力の期間を延ばしても、ほかの天体の影の候補日の必要容量は小さくならない（満充電から始めるとき）。蝕の前の周回が増えるだけで、
/// 最長継続時間のあるモードの開始は蝕の前後で調べるため。
///
/// 手計算の下限: 基本のモード（100 W）の上で MISSION（+200 W、1800 s）が地球の本影の中で動くとき、本影の間の放電は
/// `(100·T_umbra + 200·1800)/0.9`、容量はその 1/0.3 倍以上。
#[test]
fn a_longer_span_still_searches_starts_around_the_eclipse() {
    let (mut i, event) = lunar_eclipse_input();
    let mode = |id: &str, sunlit: &str, eclipse: &str| {
        let mut m = i.loads.modes[0].clone();
        m.id = id.into();
        m.assignments = vec![assignment(sunlit)];
        m.eclipse = vec![assignment(eclipse)];
        m
    };
    // BUSY は日照中だけ負荷が大きく、面積を大きくする（蝕のあと、電池がすぐに満充電に戻る）
    let added = [mode("MISSION", "high", "high"), mode("BUSY", "high", "on")];
    i.loads.modes.extend(added);
    let part = &mut i.loads.parts[0];
    part.states.push("high".into());
    part.power
        .by_state
        .insert("high".into(), Qty::from_raw(300.0));
    i.base_mode = Some("NOMINAL".into());
    i.max_durations
        .insert("MISSION".into(), Qty::from_raw(1800.0));
    let mission = |i: &SizingInput| {
        let o = Sizing::run(i).unwrap();
        let ts = o.time_series.unwrap();
        let target = ts.targets.iter().find(|t| t.id == "MISSION").unwrap();
        (
            target.required_capacity.value(),
            ts.candidates.last().unwrap().span.value(),
        )
    };
    let (short, span) = mission(&i);
    let low = (100.0 * event.parent_umbra.value() + 200.0 * 1800.0) / (0.9 * 0.3);
    assert!(short >= low, "{short} >= {low}");
    let period = i.season.orbit.period_s();
    i.timeline.sampling.span = Qty::from_raw(6.0 * period);
    let (long, long_span) = mission(&i);
    assert!((long_span - span - 4.0 * period).abs() < 1.0);
    assert!(long >= short * (1.0 - 1e-6), "{long} >= {short}");
}

/// 月の影の蝕が季節の元期から 1 周以内に始まるときは、時系列を元期から始める（数値伝播の軌道は元期より前へ戻れない）。
/// 期間は、蝕の始めまで + 蝕 + 1 周を含む整数周回。
#[test]
fn an_eclipse_just_after_the_epoch_starts_the_series_at_the_epoch() {
    let mut i = flat_load(input());
    // 2027-08-02 の日食（食の最大 10:07 UT 頃）の途中から始める
    let epoch = Epoch::parse("2027-08-02T09:20:00Z").unwrap();
    let mut orbit = i.season.orbit.rebased_at(epoch).unwrap();
    orbit.propagator = Propagator::Numerical {
        forces: ForceConfig::gravity_only(GravityModel::PointMass),
    };
    i.season = EclipseSeasonInput {
        orbit: orbit.clone(),
        duration: Qty::from_raw(0.5 * 86400.0),
        step: None,
        maneuvers: None,
    };
    let period = orbit.period_s();
    let mut t = TimelineSpec::new(
        orbit,
        sun_pointing_z(),
        Qty::from_raw(period),
        Qty::from_raw(30.0),
    );
    t.shadow = ShadowModel::Conical;
    i.timeline = t;
    let search = EclipseSeason::run(&i.season).unwrap().parent_shadow;
    let event = search.unwrap().longest.unwrap();
    let lead = event.start.seconds_since(epoch);
    assert!((0.0..period).contains(&lead), "{lead}");
    assert!(
        i.season
            .orbit
            .rebased_at(event.start.plus_seconds(-period))
            .is_err()
    );
    let o = Sizing::run(&i).unwrap();
    let ts = o.time_series.as_ref().unwrap();
    let day = ts.candidates.last().unwrap();
    assert_eq!(day.kinds, vec![Kind::ParentEclipse]);
    let needed = lead + event.duration.value() + period;
    assert!(day.span.value() >= needed && day.span.value() < needed + period);
    assert!(day.required_capacity.value() > 0.0);

    // 入力の期間（10 周）より短くはしない。蝕までの期間が短くても、4 周続くモードの開始が期間に収まる
    i.timeline.sampling.span = Qty::from_raw(10.0 * period);
    let mut long = i.loads.modes[0].clone();
    long.id = "LONG".into();
    i.loads.modes.push(long);
    i.base_mode = Some("NOMINAL".into());
    i.max_durations
        .insert("LONG".into(), Qty::from_raw(4.0 * period));
    let ts = Sizing::run(&i).unwrap().time_series.unwrap();
    let day = ts.candidates.last().unwrap();
    assert!(day.span.value() >= 10.0 * period * (1.0 - 1e-9));
}

/// モードごとの姿勢則で逆算する: 2 モード（太陽指向と天頂向きの平板のナディア指向）の面積は、それぞれの姿勢則で
/// 単独に逆算した面積と一致する（二分法の許容差の範囲）。
#[test]
fn each_mode_is_sized_with_its_own_attitude_law() {
    let mut i = flat_load(input());
    i.array = sap(1.0, -Vec3::Z);
    let mut second = i.loads.modes[0].clone();
    second.id = "SECOND".into();
    i.loads.modes.push(second);
    i.mode_laws
        .insert("NOMINAL".into(), sun_pointing_z_for_zenith());
    i.mode_laws.insert("SECOND".into(), nadir_pointing_z());
    let both = Sizing::run(&i).unwrap();
    let ts = both.time_series.as_ref().unwrap();
    let area = |id: &str| {
        ts.targets
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .required_area
            .value()
    };
    assert!(
        area("SECOND") > 1.5 * area("NOMINAL"),
        "{} {}",
        area("SECOND"),
        area("NOMINAL")
    );
    for (mode, law) in [
        ("NOMINAL", sun_pointing_z_for_zenith()),
        ("SECOND", nadir_pointing_z()),
    ] {
        let mut alone = i.clone();
        alone.loads.modes.retain(|m| m.id == mode);
        alone.mode_laws.clear();
        alone.timeline.attitude = law;
        let single = Sizing::run(&alone).unwrap();
        let a = single.time_series.as_ref().unwrap().required_area.value();
        assert!(
            (a / area(mode) - 1.0).abs() <= 2.0 * AREA_TOLERANCE,
            "{mode}: {a} {}",
            area(mode)
        );
    }
}

/// 天頂向き（−Z）の平板を太陽に向ける太陽指向（−Z を太陽へ）。
fn sun_pointing_z_for_zenith() -> sat_astro::attitude::AttitudeLaw {
    sat_astro::attitude::AttitudeLaw::SunPointing {
        axis: -Vec3::Z,
        secondary: Vec3::X,
        reference: None,
    }
}
