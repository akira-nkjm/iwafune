//! 軌道ビューアの表示（`query::orbit_view`）をデモと、デモに足した遷移・月のまわりの軌道で: 区間・時刻・半径・地上軌跡・蝕・印・天体・見方。
//! 数値の検証は sat-astro（伝播・蝕・座標）と sat-analysis（`orbit::view` のサンプルの取り方）にある。ここは組み立てを確かめる。
use fune_model::design::{
    CentralBodyKind, Maneuver, ManeuverCategory, ManeuverConstraints, ManeuverFlyby,
    ManeuverMethod, ManeuverTarget, ManeuverTransfer, OrbitSettings, OrbitSource, Phase,
};
use fune_model::value::{Quantity, Vector3};
use fune_service::dto::{
    Op, OrbitView, OrbitViewBodyRole, OrbitViewEclipseKind, OrbitViewEventKind, OrbitViewKind,
    OrbitViewPhaseKind,
};
use fune_service::{Workspace, preview, query};
use sat_astro::constants::R_EARTH;
use sat_astro::ephem::CentralBody;
use std::path::Path;

fn demo() -> Workspace {
    Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
        .unwrap()
}

fn view_with(ops: Vec<Op>) -> OrbitView {
    query::orbit_view_in(&preview::snapshot_with(&demo(), &ops).unwrap())
}

fn mars_transfer(flybys: Vec<ManeuverFlyby>, departure: &str, arrival: &str) -> Maneuver {
    Maneuver {
        id: "MARS_TRANSFER".into(),
        label: Some("Mars transfer".into()),
        category: ManeuverCategory::Insertion,
        method: ManeuverMethod::Impulsive,
        thruster: None,
        after: None,
        via_altitude: None,
        delta_v: None,
        target: ManeuverTarget {
            body: Some(CentralBodyKind::Mars),
            perigee_altitude: Some(Quantity::new(300.0, "km")),
            apogee_altitude: Some(Quantity::new(33_000.0, "km")),
            ..ManeuverTarget::default()
        },
        constraints: ManeuverConstraints::default(),
        transfer: Some(ManeuverTransfer {
            departure: Some(departure.into()),
            arrival: Some(arrival.into()),
            departure_by: None,
            flybys,
        }),
    }
}

fn cruise_phase() -> Phase {
    Phase {
        id: "CRUISE".into(),
        order: 10,
        orbit: Some(OrbitSettings {
            source: Some(OrbitSource::Transfer),
            maneuver: Some("MARS_TRANSFER".into()),
            ..OrbitSettings::default()
        }),
        ..Phase::default()
    }
}

pub(crate) fn cruise_ops(flybys: Vec<ManeuverFlyby>, departure: &str, arrival: &str) -> Vec<Op> {
    vec![
        Op::CreateManeuver {
            maneuver: mars_transfer(flybys, departure, arrival),
        },
        Op::CreatePhase {
            phase: cruise_phase(),
        },
    ]
}

#[test]
fn the_demo_view_has_every_phase_with_increasing_times_on_the_orbit_radius() {
    let v = query::orbit_view(&demo()).unwrap();
    let ids: Vec<_> = v.phases.iter().map(|p| p.id.as_deref().unwrap()).collect();
    assert_eq!(ids, ["LEOP", "NOMINAL_OPS", "DISPOSAL"]);
    assert_eq!(v.epoch.as_deref(), Some("2027-04-01T00:00:00Z"));
    for p in &v.phases {
        assert!(p.missing.is_empty() && p.error.is_none(), "{p:?}");
        assert_eq!(p.kind, OrbitViewPhaseKind::Orbit);
        assert_eq!(p.central, CentralBody::Earth);
        let path = p.path.as_ref().unwrap();
        assert!(path.repeats);
        assert!(path.t_s.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(path.t_s.len(), path.position_m.len());
        assert!(p.start_s.unwrap() < p.end_s.unwrap());
    }
    // 軌道の半径は R_E + 高度（円軌道。位置は 1 m に丸めているので、丸めの 1 m の半分ずつの 3 成分が上限）
    let altitude = |id: &str| -> f64 {
        let p = v
            .phases
            .iter()
            .find(|p| p.id.as_deref() == Some(id))
            .unwrap();
        let r: Vec<f64> = p
            .path
            .as_ref()
            .unwrap()
            .position_m
            .iter()
            .map(|q| (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt())
            .collect();
        let (lo, hi) = (
            r.iter().cloned().fold(f64::INFINITY, f64::min),
            r.iter().cloned().fold(0.0, f64::max),
        );
        assert!(hi - lo < 2.0, "{lo} {hi}");
        lo - R_EARTH
    };
    assert!((altitude("NOMINAL_OPS") - 550e3).abs() < 2.0);
    assert!((altitude("DISPOSAL") - 250e3).abs() < 2.0);
    // 期間: 設計の軌道を使うフェーズは `duration`、DISPOSAL も `duration`（180 d）
    let disposal = &v.phases[2];
    assert!((disposal.duration.as_ref().unwrap().si - 180.0 * 86_400.0).abs() < 1.0);
    assert!(disposal.altitude.is_some() && disposal.sun_distance.is_none());
}

#[test]
fn the_demo_ground_track_respects_the_inclination_and_the_wrap() {
    let v = query::orbit_view(&demo()).unwrap();
    for p in &v.phases {
        let track = p.ground_track.as_ref().expect("earth orbit");
        assert!(
            track
                .segments
                .iter()
                .flatten()
                .all(|pt| pt[1].abs() <= 90.0)
        );
        for seg in &track.segments {
            for w in seg.windows(2) {
                assert!((w[1][0] - w[0][0]).abs() <= 180.0, "{w:?}");
            }
            assert!(seg.iter().all(|pt| pt[0].abs() <= 180.0));
        }
    }
    // 逆行軌道（傾斜角 i > 90°）の緯度の最大は 180° − i。測地緯度は地心緯度より扁平 f の分だけ大きい（上限は f·sin(2i) [rad]。
    // `sat_astro` の地上軌跡のテストと同じ見積もり）。太陽同期軌道（550 km）の傾斜角は 97.6°。DISPOSAL の傾斜角は 96.4°（フェーズの `[orbit]`）
    for (phase, inc) in [(1, 97.6_f64), (2, 96.4)] {
        let track = v.phases[phase].ground_track.as_ref().unwrap();
        let max_lat = track
            .segments
            .iter()
            .flatten()
            .map(|pt| pt[1].abs())
            .fold(0.0, f64::max);
        let flattening = (1.0_f64 / 298.0 * (2.0 * inc.to_radians()).sin().abs()).to_degrees();
        assert!(
            max_lat <= 180.0 - inc + flattening + 0.01 && max_lat > 180.0 - inc - 1.0,
            "{phase}: {max_lat}"
        );
    }
}

#[test]
fn the_ground_track_times_match_the_segments_and_run_over_the_path_axis() {
    let v = query::orbit_view(&demo()).unwrap();
    for p in &v.phases {
        let track = p.ground_track.as_ref().expect("earth orbit");
        let path = p.path.as_ref().expect("path");
        assert_eq!(track.segments.len(), track.t_s.len());
        for (seg, ts) in track.segments.iter().zip(&track.t_s) {
            assert_eq!(seg.len(), ts.len());
            assert!(ts.windows(2).all(|w| w[0] <= w[1]));
        }
        // 全体の時刻は昇順（境の点は両側で同じ時刻）で、位置の列と同じ軸（0 から `span_s`）に収まる
        let all: Vec<f64> = track.t_s.iter().flatten().copied().collect();
        assert!(all.windows(2).all(|w| w[0] <= w[1]));
        assert!(all.first().is_some_and(|t| t.abs() < 1e-6));
        assert!(all.last().is_some_and(|t| (t - path.span_s).abs() < 1e-3));
    }
}

#[test]
fn the_demo_frames_bodies_stations_and_eclipses() {
    let v = query::orbit_view(&demo()).unwrap();
    assert_eq!(v.frames.len(), 1);
    let f = &v.frames[0];
    assert_eq!(f.central, CentralBody::Earth);
    assert_eq!(f.views, [OrbitViewKind::Space, OrbitViewKind::GroundTrack]);
    assert_eq!(f.phases, [0, 1, 2]);
    // 描く天体: 地球（原点）と太陽（位置の列）。太陽までの距離は約 1 AU
    let b = &v.bodies[0];
    assert_eq!(b.central, CentralBody::Earth);
    assert_eq!(b.bodies[0].role, OrbitViewBodyRole::Central);
    assert!((b.bodies[0].radius.si - R_EARTH).abs() < 1.0);
    let sun = b
        .bodies
        .iter()
        .find(|x| x.role == OrbitViewBodyRole::Sun)
        .unwrap();
    let path = sun.path.as_ref().unwrap();
    for p in &path.position_m {
        let d = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        assert!((1.45e11..1.55e11).contains(&d), "{d}");
    }
    assert!(path.ecliptic_m.is_none());
    // 地上局
    assert_eq!(v.stations.len(), 1);
    assert_eq!(v.stations[0].id, "TOKYO_GS");
    assert!((v.stations[0].latitude_deg - 35.7126).abs() < 1e-9);
    assert!((v.stations[0].min_elevation_deg - 10.0).abs() < 1e-9);
    // 緯度・経度の表示値は service が持つ（CLI は組み立てない）
    assert_eq!(v.stations[0].latitude.display, "35.7°");
    assert!(v.stations[0].longitude.display.ends_with('°'));
    // 蝕: 550 km の軌道は 1 周に 1 回、本影と半影がある。区間の期間の中で、時刻の順
    let nominal: Vec<_> = v.eclipses.iter().filter(|e| e.phase == 1).collect();
    assert!(
        nominal
            .iter()
            .any(|e| e.kind == OrbitViewEclipseKind::Umbra)
    );
    let span = v.phases[1].path.as_ref().unwrap().span_s;
    for e in &nominal {
        assert!(0.0 <= e.start_s && e.start_s < e.end_s && e.end_s <= span);
        assert_eq!(e.caster, CentralBody::Earth);
    }
    // 日付つきのマヌーバが無いデモには印が無く、マヌーバは印にならないものの一覧に実行の順で並ぶ（ΔV つき）
    assert!(v.events.is_empty());
    let undated: Vec<_> = v.undated_maneuvers.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(undated, ["RAISE", "DEORBIT"]);
    assert!(v.undated_maneuvers.iter().all(|m| m.delta_v.is_some()));
    // 地球の地上軌跡があるので、海岸線が付く
    assert!(!v.coastline.is_empty());
    assert_eq!(v.coastline_unit_sphere.len(), v.coastline.len());
    // 地球のまわりの軌道には、地球への見通しが無い
    assert!(v.phases.iter().all(|p| p.earth_sight.is_none()));
}

#[test]
fn a_heliocentric_transfer_gets_the_ecliptic_view_marks_and_planets() {
    let v = view_with(cruise_ops(
        Vec::new(),
        "2028-12-10T00:00:00Z",
        "2029-09-25T00:00:00Z",
    ));
    let cruise = v
        .phases
        .iter()
        .find(|p| p.id.as_deref() == Some("CRUISE"))
        .unwrap();
    assert_eq!(cruise.kind, OrbitViewPhaseKind::Transfer);
    assert_eq!(cruise.central, CentralBody::Sun);
    assert!(cruise.ground_track.is_none() && cruise.period.is_none());
    let path = cruise.path.as_ref().unwrap();
    assert!(!path.repeats);
    let ecliptic = path.ecliptic_m.as_ref().expect("ecliptic");
    assert_eq!(ecliptic.len(), path.position_m.len());
    // 黄道の座標は軌道の半径を保ち、黄道面の外の成分は小さい（地球 → 火星の巡航は黄道に近い）
    let n = |p: &[f64; 3]| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
    for (a, b) in path.position_m.iter().zip(ecliptic) {
        assert!((n(a) - n(b)).abs() < 3.0);
        assert!(b[2].abs() < 0.1 * n(b), "{b:?}");
    }
    // 光の伝搬時間: 1 au = 149 597 870.7 km を 499.004784 s で進む（IAU の定義値と光速からの手計算）。範囲は出発（地球の近く）から
    // 到着の頃まで。火星までは最大でも約 2.7 au
    let d = cruise
        .readouts
        .as_ref()
        .unwrap()
        .distances
        .as_ref()
        .unwrap();
    let au_time = |m: f64| m / 149_597_870_700.0 * 499.004_784;
    for (time, distance) in [
        (&d.light_time_range.min, &d.earth_range.min),
        (&d.light_time_range.max, &d.earth_range.max),
    ] {
        assert!((time.si - au_time(distance.si)).abs() < 1e-5, "{time:?}");
    }
    assert!(
        (60.0..1350.0).contains(&d.light_time_range.max.si),
        "{:?}",
        d.light_time_range
    );
    assert_eq!(d.light_time.len(), path.t_s.len());
    assert!(cruise.readouts.as_ref().unwrap().altitude.is_none());
    // 火星までの 10 か月の巡航では、地球は太陽の向こうへ回らない
    assert!(cruise.earth_sight.as_ref().unwrap().hidden.is_empty());
    // 印のあるマヌーバは、日付の無いものの一覧に入らない
    assert!(v.undated_maneuvers.iter().all(|m| m.id != "MARS_TRANSFER"));
    let sun_frame = v
        .frames
        .iter()
        .find(|f| f.central == CentralBody::Sun)
        .unwrap();
    assert_eq!(
        sun_frame.views,
        [OrbitViewKind::Space, OrbitViewKind::Ecliptic]
    );
    // 日心のフレームの天体: 太陽（原点）・地球と火星（軌道が届く範囲）。遠い惑星は含まない
    let bodies = &v
        .bodies
        .iter()
        .find(|b| b.central == CentralBody::Sun)
        .unwrap()
        .bodies;
    assert_eq!(bodies[0].role, OrbitViewBodyRole::Central);
    let has = |b: CentralBody| bodies.iter().any(|x| x.body == b);
    assert!(has(CentralBody::Earth) && has(CentralBody::Mars));
    assert!(!has(CentralBody::Neptune) && !has(CentralBody::Jupiter));
    assert!(
        bodies
            .iter()
            .all(|b| b.path.as_ref().is_none_or(|p| p.ecliptic_m.is_some()))
    );
    // 印: 出発（地球）と到着（火星）。巡航の区間に載り、位置はその日の天体の位置（太陽から見て地球・火星の半径）
    let kinds: Vec<_> = v.events.iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [OrbitViewEventKind::Maneuver, OrbitViewEventKind::Arrival]
    );
    let phase_index = v
        .phases
        .iter()
        .position(|p| p.id.as_deref() == Some("CRUISE"))
        .unwrap();
    for e in &v.events {
        assert_eq!(e.phase, Some(phase_index as u32));
        assert_eq!(e.central, Some(CentralBody::Sun));
        assert_eq!(e.name, "Mars transfer");
        let r = n(&e.position_m.unwrap());
        let au = r / 1.495_978_707e11;
        let expected = if e.kind == OrbitViewEventKind::Maneuver {
            1.0
        } else {
            1.52
        };
        assert!((au - expected).abs() < 0.1, "{au}");
    }
    // 印は巡航の期間の始め（軌道の元期は影響圏を出る時刻で、出発の日より後）と終わりの付近
    let t = |k| v.events.iter().find(|e| e.kind == k).unwrap().t_s;
    assert!(t(OrbitViewEventKind::Maneuver) <= cruise.start_s.unwrap());
    assert!(t(OrbitViewEventKind::Arrival) >= cruise.end_s.unwrap() - 3.0 * 86_400.0 * 30.0);
    // 日心の巡航は回転座標系を出さない（出発・到着の天体の組は区間ごとに変わる。規則は `rotating_pairs`）
    assert!(
        v.rotating_frames
            .iter()
            .all(|f| f.origin != CentralBody::Sun)
    );
}

#[test]
fn a_swing_by_adds_a_flyby_mark_on_the_span_of_its_phase() {
    let flyby = ManeuverFlyby {
        body: CentralBodyKind::Venus,
        date: "2028-12-30T00:00:00Z".into(),
        min_altitude: None,
        powered: None,
    };
    let v = view_with(cruise_ops(
        vec![flyby],
        "2028-10-01T00:00:00Z",
        "2030-02-23T00:00:00Z",
    ));
    let cruise = v
        .phases
        .iter()
        .find(|p| p.id.as_deref() == Some("CRUISE"))
        .unwrap();
    let mark = v
        .events
        .iter()
        .find(|e| e.kind == OrbitViewEventKind::Flyby)
        .expect("flyby");
    assert_eq!(mark.body, CentralBody::Venus);
    assert!(cruise.start_s.unwrap() < mark.t_s && mark.t_s < cruise.end_s.unwrap());
    // 通過の日は弧の境なので、位置の列に通過の日の点がある（その日の金星の位置と一致するのは sat-astro のテスト）
    let at = mark.t_s - cruise.start_s.unwrap();
    let path = cruise.path.as_ref().unwrap();
    assert!(path.t_s.iter().any(|t| (t - at).abs() < 1.0), "{at}");
    // 金星も描く天体に入る
    let sun = v
        .bodies
        .iter()
        .find(|b| b.central == CentralBody::Sun)
        .unwrap();
    assert!(sun.bodies.iter().any(|b| b.body == CentralBody::Venus));
}

#[test]
fn a_moon_orbit_has_its_own_frame_with_a_selenographic_ground_track() {
    let moon = Phase {
        id: "LUNAR".into(),
        order: 10,
        orbit: Some(OrbitSettings {
            central: Some(CentralBodyKind::Moon),
            epoch: Some("2027-04-01T00:00:00Z".into()),
            altitude: Some(Quantity::new(100.0, "km")),
            inclination: Some(Quantity::new(90.0, "deg")),
            raan: Some(Quantity::new(0.0, "deg")),
            ..OrbitSettings::default()
        }),
        ..Phase::default()
    };
    let v = view_with(vec![Op::CreatePhase { phase: moon }]);
    let p = v
        .phases
        .iter()
        .find(|p| p.id.as_deref() == Some("LUNAR"))
        .unwrap();
    assert_eq!(p.central, CentralBody::Moon);
    assert!(p.missing.is_empty() && p.error.is_none(), "{p:?}");
    let f = v
        .frames
        .iter()
        .find(|f| f.central == CentralBody::Moon)
        .unwrap();
    assert_eq!(f.views, [OrbitViewKind::Space, OrbitViewKind::GroundTrack]);
    assert!(p.ground_track.is_some());
    // 月の半径は R_moon、高度 100 km（円軌道）
    let alt = p.altitude.as_ref().unwrap();
    assert!(
        (alt.min.si - 100e3).abs() < 2.0 && (alt.max.si - 100e3).abs() < 2.0,
        "{alt:?}"
    );
    let b = v
        .bodies
        .iter()
        .find(|b| b.central == CentralBody::Moon)
        .unwrap();
    assert!(
        b.bodies
            .iter()
            .any(|x| x.role == OrbitViewBodyRole::Sun && x.path.is_some())
    );
    // 地上局があっても月のまわりだけなら、地球の軌道（デモの 3 区間）が同居するので局は残る。月だけの設計では空（下の test）
    assert!(!v.stations.is_empty());
}

#[test]
fn a_phase_whose_orbit_cannot_be_built_is_reported_with_its_reason() {
    // 中心天体が月で高度が無い軌道: 不足入力の理由を持つ区間になり、全体は落ちない
    let broken = Phase {
        id: "BROKEN".into(),
        order: 10,
        orbit: Some(OrbitSettings {
            central: Some(CentralBodyKind::Mars),
            ..OrbitSettings::default()
        }),
        ..Phase::default()
    };
    let v = view_with(vec![Op::CreatePhase { phase: broken }]);
    let p = v
        .phases
        .iter()
        .find(|p| p.id.as_deref() == Some("BROKEN"))
        .unwrap();
    assert!(p.path.is_none() && p.start.is_none());
    assert!(!p.missing.is_empty());
    assert_eq!(p.central, CentralBody::Mars);
    // ほかの区間は作れている
    assert!(v.phases.iter().filter(|p| p.path.is_some()).count() >= 3);
}

#[test]
fn every_central_body_builds_without_a_panic() {
    for kind in [
        CentralBodyKind::Mercury,
        CentralBodyKind::Venus,
        CentralBodyKind::Mars,
        CentralBodyKind::Jupiter,
        CentralBodyKind::Saturn,
        CentralBodyKind::Uranus,
        CentralBodyKind::Neptune,
        CentralBodyKind::Moon,
        CentralBodyKind::Sun,
    ] {
        let phase = Phase {
            id: "X".into(),
            order: 10,
            orbit: Some(OrbitSettings {
                central: Some(kind),
                epoch: Some("2027-04-01T00:00:00Z".into()),
                altitude: Some(Quantity::new(1000.0, "km")),
                inclination: Some(Quantity::new(30.0, "deg")),
                raan: Some(Quantity::new(0.0, "deg")),
                ..OrbitSettings::default()
            }),
            ..Phase::default()
        };
        let v = view_with(vec![Op::CreatePhase { phase }]);
        let p = v
            .phases
            .iter()
            .find(|p| p.id.as_deref() == Some("X"))
            .unwrap();
        // 作れた軌道は地上軌跡が地球・月のときだけ、作れなければ理由か誤りがある
        assert_eq!(
            p.ground_track.is_some(),
            p.path.is_some() && matches!(kind, CentralBodyKind::Moon),
            "{kind:?}"
        );
        assert!(
            p.path.is_some() || !p.missing.is_empty() || p.error.is_some(),
            "{kind:?}"
        );
    }
}

/// 区間に属するマヌーバ: 遷移の巡航は軌道設定が名指すマヌーバを名前つきで持ち、地球まわりの区間は持たない。
/// ΔV は `propulsion.maneuvers` の値（出れば正の速度、解析が回らなければ `None`。ここでは名前と関係だけを確かめる）。
#[test]
fn a_cruise_phase_lists_the_maneuver_it_takes_its_orbit_from() {
    let v = view_with(cruise_ops(
        Vec::new(),
        "2028-12-10T00:00:00Z",
        "2029-09-25T00:00:00Z",
    ));
    for p in &v.phases {
        match p.id.as_deref() {
            Some("CRUISE") => {
                assert_eq!(p.maneuvers.len(), 1);
                let m = &p.maneuvers[0];
                assert_eq!(
                    (m.id.as_str(), m.name.as_str()),
                    ("MARS_TRANSFER", "Mars transfer")
                );
                if let Some(dv) = &m.delta_v {
                    assert!(dv.si > 0.0, "{dv:?}");
                }
            }
            _ => assert!(p.maneuvers.is_empty(), "{:?}", p.id),
        }
    }
}

/// 何周もする 1 回限りの軌道の高度の範囲は、描く点の間も含めた期間の全体の値。遠地点 100000 km から速さ 1.2 km/s で始まる軌道は、
/// a = 1 / (2/r − v²/μ) = 1 / (2/1e5 − 1.44/398600) = 61023 km、近地点 2a − r = 22047 km（高度 15669 km）、周期 1.736 日。
#[test]
fn the_altitude_range_of_many_revolutions_reaches_the_perigee() {
    let v3 = |x: f64, y: f64, unit: &str| Vector3 {
        x,
        y,
        z: 0.0,
        unit: Some(unit.into()),
        frame: None,
    };
    let long = Phase {
        id: "LONG".into(),
        order: 10,
        orbit: Some(OrbitSettings {
            source: Some(OrbitSource::State),
            central: Some(CentralBodyKind::Earth),
            epoch: Some("2030-01-01T00:00:00Z".into()),
            position: Some(v3(100_000.0, 0.0, "km")),
            velocity: Some(v3(0.0, 1.2, "km/s")),
            span: Some(Quantity::new(60.0, "d")),
            ..OrbitSettings::default()
        }),
        ..Phase::default()
    };
    let v = view_with(vec![Op::CreatePhase { phase: long }]);
    let p = v
        .phases
        .iter()
        .find(|p| p.id.as_deref() == Some("LONG"))
        .unwrap();
    let path = p.path.as_ref().unwrap();
    // 60 / 1.736 = 34.6 周 × 60 点と、期間の等分の点
    let n = path.t_s.len();
    assert!((2000..2400).contains(&n), "{n}");
    assert!(path.coarse_turn.is_none());
    // 月と太陽の摂動で近地点は動くので、二体の値から 5%
    let min = p.altitude.as_ref().unwrap().min.si;
    assert!((min / 15_669e3 - 1.0).abs() < 0.05, "{min}");
    // 始めは遠地点: 100000 − 6378.137 = 93621.9 km
    let altitude = p.readouts.as_ref().unwrap().altitude.as_ref().unwrap();
    assert_eq!(altitude.len(), n);
    assert_eq!(altitude[0], "93622 km");
    // 34.6 周なので、35 周目の途中で終わる
    assert_eq!(path.revolution_starts_s.len(), 35);
    let first = path.revolution_starts_s[1] / 86_400.0;
    assert!((first / 1.736 - 1.0).abs() < 0.05, "{first} d");
}
