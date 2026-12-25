use super::{
    EnergyBalance, EnergyBalanceLoad, EnergyBalanceOutput, ScaledBalance, constant, input,
    pz_panel, sun_pointing_z,
};
use crate::orbit::{EclipseSeason, EclipseSeasonInput};
use crate::power::testkit::leo;
use crate::spec::{Analysis, ChannelKind, orbit_step_s};
use sat_astro::constants::R_EARTH;
use sat_astro::earth::mean_obliquity_rad;
use sat_astro::ephem::sun_direction_eci;
use sat_astro::math::{Vec3, bisect};
use sat_astro::orbit::{OrbitSpec, Propagator};
use sat_astro::shadow::{SHADOW_EDGE_TOL_S, ShadowModel};
use sat_astro::time::Epoch;
use sat_astro::timeline::{TimelineSpec, Window, cumulative_trapezoid};
use sat_units::typed::{Fraction, Qty};
use std::f64::consts::{PI, TAU};

#[test]
fn long_orbit_eclipse_between_grid_points_matches_cylinder_and_battery() {
    let epoch = Epoch::parse("2027-04-01T00:00:00Z").unwrap();
    let r = 500e6;
    let incl = mean_obliquity_rad(Epoch { j2000_s: 0.0 });
    let y = Vec3::new(0.0, incl.cos(), incl.sin());
    let normal = Vec3::X.cross(y);
    let sun_angles = |t| {
        let sun = sun_direction_eci(epoch.plus_seconds(t));
        (sun.dot(y).atan2(sun.x), sun.dot(normal).asin())
    };
    let mut orbit = OrbitSpec::circular(
        epoch,
        Qty::from_raw(r - R_EARTH),
        Qty::from_raw(incl),
        Qty::ZERO,
    );
    orbit.propagator = Propagator::Kepler;
    let step = orbit_step_s(orbit.cycle());
    let n = TAU / orbit.period_s();
    let phase0 = sun_angles(step / 2.0).0 + PI - n * step / 2.0;
    orbit.elements.mean_anomaly = Qty::from_raw(phase0);

    // 円柱を横切る角度の半幅。軌道の角速度 v/r から太陽の経度の変化を引く。
    let side = |t, sign: f64| {
        let (lon, beta) = sun_angles(t);
        let half_angle = ((1.0 - (R_EARTH / r).powi(2)).sqrt() / beta.cos()).acos();
        phase0 + n * t - lon - PI - sign * half_angle
    };
    assert!(side(0.0, -1.0) < 0.0 && side(step, 1.0) > 0.0);
    let entry = bisect(|t| side(t, -1.0), 0.0, step / 2.0, SHADOW_EDGE_TOL_S, 100).unwrap();
    let exit = bisect(|t| side(t, 1.0), step / 2.0, step, SHADOW_EDGE_TOL_S, 100).unwrap();
    let expected = exit - entry;
    let mut i = input(vec![pz_panel()], vec![constant("load", 19.0)]);
    i.timeline = TimelineSpec::new(
        orbit,
        sun_pointing_z(),
        Qty::from_raw(step),
        Qty::from_raw(step),
    );
    i.timeline.shadow = ShadowModel::Cylindrical;
    assert_eq!(i.timeline.sampling.times().unwrap(), [0.0, step]);
    let out = EnergyBalance::run(&i).unwrap();
    assert_eq!(out.eclipses.len(), 1);
    // 2 回の二分法の中点がそれぞれ幅の半分までずれ、境界の内側に 1 幅の点を置く。
    let time_tol = 4.0 * SHADOW_EDGE_TOL_S;
    assert!((out.eclipses[0].duration.value() - expected).abs() <= time_tol);
    let case = &out.cases[0];
    let discharge = case
        .series
        .channels
        .iter()
        .find(|c| c.kind == ChannelKind::DischargePower)
        .unwrap();
    let bus_j = cumulative_trapezoid(&case.series.t, &discharge.values)
        .last()
        .copied()
        .unwrap();
    assert!((bus_j - 19.0 * expected).abs() <= 19.0 * time_tol);
    let battery = &i.batteries[0];
    let energy = 19.0 * expected / battery.discharge_eff();
    // 混合した境界の刻みでは、最大日照時の発電を含む電力までの積分誤差がありうる。
    let energy_tol = (19.0 / battery.discharge_eff() + 1361.0 * 0.3) * time_tol;
    let dod = energy / battery.capacity.value();
    assert!((case.max_dod.value() - dod).abs() <= energy_tol / battery.capacity.value());
    assert!((case.max_eclipse_dod.value() - dod).abs() <= energy_tol / battery.capacity.value());
}

#[test]
fn power_eclipse_agrees_with_season_on_the_same_orbit_and_date() {
    let orbit = leo();
    let span = Qty::from_raw(orbit.period_s());
    let season = EclipseSeason::run(&EclipseSeasonInput {
        orbit: orbit.clone(),
        duration: span,
        step: Some(span),
        maneuvers: None,
    })
    .unwrap();
    let mut i = input(vec![pz_panel()], vec![constant("load", 19.0)]);
    i.timeline = TimelineSpec::new(orbit, sun_pointing_z(), span, Qty::from_raw(span.value()));
    let power = EnergyBalance::run(&i).unwrap();
    assert_eq!(power.eclipses.len(), 1);
    let duration = power.eclipses[0].duration.value();
    let point = &season.points[0];
    // 電力は日照率 0.5 の接触を数えるので、季節の本影と半影を含む境界の間に入る。
    // 低軌道の 1 周における太陽の移動は、半影の幅より小さい。
    assert!(duration >= point.umbra.value());
    assert!(duration <= point.umbra.value() + point.penumbra.value());
}

/// 蝕の負荷に切り替えるしきい値: 蝕の負荷をかけた時間は、0 なら本影、1 なら半影を含む影の区間の長さに等しい。
/// 省略は 0.5 と同じ結果で、しきい値を変えても蝕の区間と日照の割合は変わらない。
#[test]
fn eclipse_load_threshold_moves_only_the_load_switch() {
    let run = |threshold: Option<f64>| {
        let mut i = input(vec![pz_panel()], vec![constant("nominal", 0.0)]);
        i.cases[0].load = EnergyBalanceLoad::Mode {
            mode: "nominal".into(),
        };
        // 日照 30 W、蝕 15 W
        i.loads = serde_json::from_value(serde_json::json!({
            "parts":[{"id":"CPU","power":{"by_state":{"on":30,"idle":15}}}],
            "modes":[{"id":"nominal","label":"","assignments":[{"part":"CPU","state":"on"}],"eclipse":[{"part":"CPU","state":"idle"}]}]
        }))
        .unwrap();
        i.timeline.shadow = ShadowModel::Conical; // 円柱影には半影が無い
        i.eclipse_load_threshold = threshold.map(Fraction::new);
        EnergyBalance::run(&i).unwrap()
    };
    let eclipse_load_s = |out: &EnergyBalanceOutput| {
        let series = &out.cases[0].series;
        let load = &series.channels.iter().find(|c| c.key == "load").unwrap();
        let eclipse: Vec<f64> = load.values.iter().map(|w| (30.0 - w) / 15.0).collect();
        *cumulative_trapezoid(&series.t, &eclipse).last().unwrap()
    };
    let length = |w: &[Window]| w.iter().map(|w| w.duration.value()).sum::<f64>();
    let (none, half) = (run(None), run(Some(0.5)));
    assert_eq!(none.eclipse_load_threshold.value(), 0.5);
    assert_eq!(
        serde_json::to_value(&none).unwrap(),
        serde_json::to_value(&half).unwrap()
    );
    let (umbra, outer) = (run(Some(0.0)), run(Some(1.0)));
    let tol = |w: &[Window]| 8.0 * SHADOW_EDGE_TOL_S * w.len() as f64;
    // 影の端では、日照率が UMBRA_LIMIT だけ内側の値を横切る数ミリ秒ぶんだけずれうる（半影は 8.6 秒ほど）
    let edge_tol = |w: &[Window]| tol(w) + 0.01 * w.len() as f64;
    let shadow = &umbra.series.shadows[0];
    assert!((eclipse_load_s(&umbra) - length(&shadow.umbra)).abs() <= edge_tol(&shadow.umbra));
    let shadow = &outer.series.shadows[0];
    assert!((eclipse_load_s(&outer) - length(&shadow.outer)).abs() <= edge_tol(&shadow.outer));
    assert!(eclipse_load_s(&umbra) + 1.0 < eclipse_load_s(&half));
    assert!(eclipse_load_s(&half) + 1.0 < eclipse_load_s(&outer));
    // しきい値を上げるほど蝕の負荷の時間は延びる（影の端の近くでも、丸めで切り替わりがずれない）
    let swept = [0.0, 1e-3, 0.1, 0.5, 0.9, 0.999, 1.0].map(|t| eclipse_load_s(&run(Some(t))));
    assert!(swept.is_sorted(), "{swept:?}");
    for out in [&umbra, &outer] {
        assert!((length(&out.eclipses) - length(&half.eclipses)).abs() <= tol(&out.eclipses));
        let change = out.sunlit_fraction.value() - half.sunlit_fraction.value();
        assert!(change.abs() < 1e-6, "{change}");
    }
    let mut bad = input(vec![pz_panel()], vec![constant("load", 1.0)]);
    for value in [1.5, -0.1, f64::NAN] {
        bad.eclipse_load_threshold = Some(Fraction::new(value));
        assert!(EnergyBalance::run(&bad).is_err());
        assert!(ScaledBalance::new(&bad).is_err());
    }
}
