//! 軌道の表示時刻にそろえた自転・可視範囲・地上局のパス。

use fune_model::design::{OrbitSettings, Phase};
use fune_model::value::Quantity;
use fune_service::dto::Op;
use fune_service::{Workspace, preview, query};
use sat_analysis::comm::passes::pass_interval;
use sat_analysis::comm::{Visibility, VisibilityInput};
use sat_analysis::spec::{Analysis, daily_sampling};
use sat_astro::time::Epoch;
use sat_units::typed::Qty;
use std::path::Path;

fn demo() -> Workspace {
    Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
        .unwrap()
}

#[test]
fn earth_spin_matches_sidereal_angle_and_station_longitude_at_j2000() {
    let epoch = "2000-01-01T12:00:00Z";
    let phase = Phase {
        id: "SPIN_TEST".into(),
        order: 10,
        orbit: Some(OrbitSettings {
            epoch: Some(epoch.to_owned()),
            altitude: Some(Quantity::new(550.0, "km")),
            inclination: Some(Quantity::new(0.0, "deg")),
            raan: Some(Quantity::new(0.0, "deg")),
            ..OrbitSettings::default()
        }),
        ..Phase::default()
    };
    let snapshot = preview::snapshot_with(&demo(), &[Op::CreatePhase { phase }]).unwrap();
    let view = query::orbit_view_in(&snapshot);
    let phase = view
        .phases
        .iter()
        .find(|p| p.id.as_deref() == Some("SPIN_TEST"))
        .unwrap();
    assert!(
        phase.missing.is_empty() && phase.error.is_none(),
        "{phase:?}"
    );
    assert_eq!(phase.readouts.as_ref().unwrap().dates[0], epoch);
    let spins = &phase.earth_overlay.as_ref().unwrap().rotation_rad;
    let theta = spins[0];

    // J2000.0 の恒星時は 280.46061837°。東経 λ の地上局は慣性系で経度 θ + λ。
    // API の角は 1 μrad に丸めるので、角の最大誤差はその半分。
    let hand_angle = 280.460_618_37_f64.to_radians();
    assert!((theta - hand_angle).abs() <= 0.5e-6);
    assert!((theta - Epoch::parse(epoch).unwrap().gmst_rad()).abs() <= 0.5e-6);
    assert!(spins.windows(2).all(|w| w[0] < w[1]));
    let station = &view.stations[0];
    let [x, y, _] = station.position_ecef_m;
    let hand_lon = hand_angle + station.longitude_deg.to_radians();
    let longitude = (x * theta.sin() + y * theta.cos()).atan2(x * theta.cos() - y * theta.sin());
    // 局の x, y の丸めによるずれの上限も加える。
    let max_err = 0.5e-6 + (0.5 * 2_f64.sqrt() / x.hypot(y)).asin();
    assert!((longitude - hand_lon).sin().abs() <= max_err);
    assert!((longitude - hand_lon).cos() > 0.0);
}

#[test]
fn demo_station_intervals_match_visibility_analysis_over_viewer_span() {
    let snapshot = demo().snapshot().unwrap();
    let view = query::orbit_view_in(&snapshot);
    let ctx = fune_projection::Context::bare(&snapshot.design, &snapshot.resolved);
    let legs = fune_projection::orbit_view::legs(&ctx);
    let stations = fune_projection::orbit_view::stations(&ctx);
    let mut checked_passes = 0;
    for (phase, leg) in view.phases.iter().zip(legs) {
        let path = phase.path.as_ref().unwrap();
        let overlay = phase.earth_overlay.as_ref().unwrap();
        let readouts = phase.readouts.as_ref().unwrap();
        let orbit = leg.orbit.unwrap();
        let mut sampling = daily_sampling(orbit.clone());
        sampling.span = Qty::from_raw(path.span_s);
        let analyzed = Visibility::run(&VisibilityInput {
            sampling,
            stations: stations.clone(),
        })
        .unwrap();
        assert!(overlay.visibility_error.is_none());
        assert_eq!(overlay.rotation_rad.len(), path.t_s.len());
        assert_eq!(readouts.dates.len(), path.t_s.len());
        assert_eq!(readouts.dates[0], orbit.epoch().to_iso());
        assert_eq!(
            readouts.dates.last().unwrap(),
            &orbit.epoch().plus_seconds(path.span_s).to_iso()
        );
        for footprint in &overlay.footprints {
            assert_eq!(footprint.radius_rad.len(), path.t_s.len());
            assert_eq!(footprint.map_outline.len(), path.t_s.len());
            assert!(footprint.map_outline.iter().all(|s| s.starts_with('M')));
        }
        for (shown, stats) in overlay.visibility.iter().zip(&analyzed.stations) {
            assert_eq!(shown.station_id, stats.station);
            assert_eq!(shown.total_visible.si, stats.total_contact.value());
            assert_eq!(shown.intervals.len(), stats.pass_count as usize);
            checked_passes += shown.intervals.len();
            for (interval, pass) in shown.intervals.iter().zip(
                analyzed
                    .passes
                    .iter()
                    .filter(|p| p.station == shown.station_id),
            ) {
                assert_eq!(
                    (interval.start_s, interval.end_s),
                    pass_interval(pass, orbit.epoch(), path.span_s)
                );
                assert_eq!(interval.max_elevation.si, pass.max_elevation.value());
            }
        }
    }
    assert!(checked_passes > 0);
}
