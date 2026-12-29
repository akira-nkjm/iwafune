//! 軌道ビューアの回転座標系（`OrbitView::rotating_frames`）: 見せる組の規則と、写した位置の導出値による検証。
//! 変換そのものの検証は sat-astro（`cr3bp::frame`）と sat-analysis（`orbit::view::rotating`）にある。ここは組み立て
//! （区間・印・天体・名前）と、デモ・遠い軌道・月のまわり・ラグランジュ点の軌道で規則どおりに出ることを確かめる。
use fune_model::design::{
    CentralBodyKind, HaloBranchKind, LibrationPointKind, OrbitSettings, OrbitSource, Phase,
};
use fune_model::value::{Quantity, Vector3};
use fune_service::dto::{Op, OrbitView, OrbitViewRotatingFrame, OrbitViewRotatingRole};
use fune_service::{Workspace, preview, query};
use sat_astro::constants::{A_MOON, AU};
use sat_astro::ephem::CentralBody;
use sat_astro::orbit::cr3bp::{Cr3bp, LibrationPoint, Secondary};
use sat_astro::time::Epoch;
use std::path::Path;

const EPOCH: &str = "2027-04-01T00:00:00Z";

fn view_with(ops: Vec<Op>) -> OrbitView {
    let ws =
        Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
            .unwrap();
    query::orbit_view_in(&preview::snapshot_with(&ws, &ops).unwrap())
}

fn phase(id: &str, orbit: OrbitSettings) -> Op {
    Op::CreatePhase {
        phase: Phase {
            id: id.into(),
            order: 10,
            orbit: Some(orbit),
            ..Phase::default()
        },
    }
}

/// 月の距離を越える地球まわりの状態ベクトルの軌道（近地点 6700 km、遠地点が 4e5 km ほどのだ円）。
fn far_orbit() -> OrbitSettings {
    let km = |x: f64, y: f64, z: f64, u: &str| Vector3 {
        x,
        y,
        z,
        unit: Some(u.into()),
        frame: None,
    };
    OrbitSettings {
        source: Some(OrbitSource::State),
        epoch: Some(EPOCH.into()),
        central: Some(CentralBodyKind::Earth),
        position: Some(km(6700.0, 0.0, 0.0, "km")),
        velocity: Some(km(0.0, 10.82, 0.0, "km/s")),
        span: Some(Quantity::new(20.0, "d")),
        ..OrbitSettings::default()
    }
}

fn libration(halo: Option<f64>) -> OrbitSettings {
    OrbitSettings {
        source: Some(OrbitSource::Libration),
        epoch: Some(EPOCH.into()),
        primary: Some(CentralBodyKind::Sun),
        secondary: Some(CentralBodyKind::Earth),
        point: Some(LibrationPointKind::L2),
        amplitude_z: halo.map(|z| Quantity::new(z, "km")),
        branch: halo.map(|_| HaloBranchKind::North),
        ..OrbitSettings::default()
    }
}

fn frame_of(v: &OrbitView, primary: CentralBody, origin: CentralBody) -> &OrbitViewRotatingFrame {
    v.rotating_frames
        .iter()
        .find(|f| f.primary == primary && f.origin == origin)
        .unwrap_or_else(|| panic!("no {primary:?} frame about {origin:?}"))
}

fn norm(p: &[f64; 3]) -> f64 {
    (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt()
}

/// デモは地球まわりの周期的な軌道だけ: 太陽–地球の座標系 1 つ（地球原点）。区間の位置は元の位置と同じ長さ・同じ添字で、
/// 回転は長さを変えない（1 m の丸めの範囲）。太陽は −x、月は軌道の半径のまま。周期的な軌道は 1 周だけの印が付く。
#[test]
fn the_demo_offers_only_the_sun_earth_frame_with_the_norms_kept() {
    let v = view_with(vec![]);
    assert_eq!(v.rotating_frames.len(), 1);
    let f = frame_of(&v, CentralBody::Sun, CentralBody::Earth);
    assert_eq!(f.secondary, CentralBody::Earth);
    assert_eq!(f.name.label_en.as_deref(), Some("Sun–Earth rotating frame"));
    assert_eq!(f.name.label, "太陽–地球 回転座標系");
    assert_eq!(f.phases.len(), v.phases.len());
    for rp in &f.phases {
        let path = v.phases[rp.phase as usize].path.as_ref().unwrap();
        assert!(rp.one_period_only && path.repeats);
        assert_eq!(rp.position_m.len(), path.t_s.len());
        for (r, p) in rp.position_m.iter().zip(&path.position_m) {
            assert!(
                (norm(r) - norm(p)).abs() < 3.0,
                "{} vs {}",
                norm(r),
                norm(p)
            );
        }
    }
    let by = |role| f.bodies.iter().find(|b| b.role == role).unwrap();
    assert_eq!(by(OrbitViewRotatingRole::Origin).body, CentralBody::Earth);
    assert!(by(OrbitViewRotatingRole::Origin).path.is_none());
    let sun = by(OrbitViewRotatingRole::Partner);
    assert_eq!(sun.body, CentralBody::Sun);
    let sp = sun.path.as_ref().unwrap();
    for p in &sp.position_m {
        // 太陽は −x、距離は地球の近日点・遠日点 a(1 ∓ e) の範囲（e = 0.0168 まで）
        assert!(
            p[0] < -AU * (1.0 - 0.0168) && p[0] > -AU * (1.0 + 0.0168),
            "{p:?}"
        );
        assert!(p[1].abs() < 2.0 && p[2].abs() < 2.0, "{p:?}");
    }
    let moon = by(OrbitViewRotatingRole::Companion);
    assert_eq!(moon.body, CentralBody::Moon);
    for p in &moon.path.as_ref().unwrap().position_m {
        assert!((3.56e8..4.07e8).contains(&norm(p)), "{p:?}");
    }
}

/// 月の距離を越える軌道は太陽–地球に加えて地球–月も（地球原点、月が +x）。写した位置の x は地球–月の距離の範囲に届く。
#[test]
fn a_trajectory_past_the_moon_gets_the_earth_moon_frame_too() {
    let v = view_with(vec![phase("FAR", far_orbit())]);
    let far = v
        .phases
        .iter()
        .position(|p| p.id.as_deref() == Some("FAR"))
        .unwrap();
    let path = v.phases[far].path.as_ref().expect("far path");
    let reach = path.position_m.iter().map(norm).fold(0.0, f64::max);
    assert!(reach >= 0.5 * A_MOON, "{reach}");
    assert!(!path.repeats);

    let sun_earth = frame_of(&v, CentralBody::Sun, CentralBody::Earth);
    assert!(sun_earth.phases.iter().any(|p| p.phase as usize == far));
    let em = frame_of(&v, CentralBody::Earth, CentralBody::Earth);
    assert_eq!(em.secondary, CentralBody::Moon);
    assert_eq!(
        em.name.label_en.as_deref(),
        Some("Earth–Moon rotating frame")
    );
    // 規則: 月の距離の半分に届く区間だけ（デモの低い軌道は入らない）
    assert_eq!(
        em.phases
            .iter()
            .map(|p| p.phase as usize)
            .collect::<Vec<_>>(),
        [far]
    );
    let rp = &em.phases[0];
    assert!(!rp.one_period_only);
    assert_eq!(rp.position_m.len(), path.position_m.len());
    for (r, p) in rp.position_m.iter().zip(&path.position_m) {
        assert!((norm(r) - norm(p)).abs() < 3.0);
    }
    // 月は +x（地球原点）で、距離は月の軌道の範囲
    let moon = em
        .bodies
        .iter()
        .find(|b| b.role == OrbitViewRotatingRole::Partner)
        .unwrap();
    assert_eq!(moon.body, CentralBody::Moon);
    for p in &moon.path.as_ref().unwrap().position_m {
        assert!(
            p[0] > 3.56e8 && p[0] < 4.07e8 && p[1].abs() < 2.0 && p[2].abs() < 2.0,
            "{p:?}"
        );
    }
    // 太陽–地球の座標系の月の軌跡は、地球–月の座標系には出ない（月は組のもう一方）
    assert!(
        em.bodies
            .iter()
            .all(|b| b.role != OrbitViewRotatingRole::Companion)
    );
}

/// 月のまわりの軌道は地球–月の座標系（月原点、地球が −x）だけ。
#[test]
fn a_moon_orbit_gets_the_earth_moon_frame_with_the_earth_on_minus_x() {
    let moon = OrbitSettings {
        central: Some(CentralBodyKind::Moon),
        epoch: Some(EPOCH.into()),
        altitude: Some(Quantity::new(100.0, "km")),
        inclination: Some(Quantity::new(90.0, "deg")),
        raan: Some(Quantity::new(0.0, "deg")),
        ..OrbitSettings::default()
    };
    let v = view_with(vec![phase("LUNAR", moon)]);
    let f = frame_of(&v, CentralBody::Earth, CentralBody::Moon);
    assert_eq!(f.secondary, CentralBody::Moon);
    assert_eq!(f.phases.len(), 1);
    let earth = f
        .bodies
        .iter()
        .find(|b| b.role == OrbitViewRotatingRole::Partner)
        .unwrap();
    assert_eq!(earth.body, CentralBody::Earth);
    for p in &earth.path.as_ref().unwrap().position_m {
        assert!(p[0] < -3.56e8 && p[0] > -4.07e8, "{p:?}");
    }
    // 地球のまわりの軌道の座標系（太陽–地球）とは別に出る
    assert!(
        v.rotating_frames
            .iter()
            .any(|f| f.origin == CentralBody::Earth)
    );
}

/// ラグランジュ点（太陽–地球 L2）の軌道は、回転座標系で点にとどまる。点そのものは `d(t)·(x_L2 − (1−μ), 0, 0)`
/// （`d` はその時刻の地球と太陽の距離、x_L2 は正規化した L2 の位置。脈動座標系なので位置は距離に比例する）に一致する。
/// ハロー軌道は点のまわりにとどまる（点と地球の距離の半分の内側）。
#[test]
fn libration_orbits_stay_near_their_point_in_the_sun_earth_frame() {
    let v = view_with(vec![
        phase("L2POINT", libration(None)),
        phase("L2HALO", libration(Some(200_000.0))),
    ]);
    let f = frame_of(&v, CentralBody::Sun, CentralBody::Earth);
    let cr = Cr3bp::from_bodies(CentralBody::Sun, Secondary::EarthMoonSystem).unwrap();
    let l2 = cr.libration_point(LibrationPoint::L2).unwrap();
    let gamma = l2[0] - (1.0 - cr.mu());
    assert!(gamma > 0.0 && gamma < 0.02, "{gamma}");
    let idx = |id: &str| {
        v.phases
            .iter()
            .position(|p| p.id.as_deref() == Some(id))
            .unwrap()
    };
    let start = Epoch::parse(EPOCH).unwrap();
    let rotating = |i: usize| f.phases.iter().find(|p| p.phase as usize == i).unwrap();
    let point = rotating(idx("L2POINT"));
    let t = &v.phases[idx("L2POINT")].path.as_ref().unwrap().t_s;
    // 位置の列は軌跡の表（3 次のエルミート補間。刻みは公転 1 周の 1/100）の補間なので、表の格子の点では厳密で、間では
    // 距離 R に対し R·(2π/100)⁴/384 ≈ 4e-8 R の誤差（地球の軌道が離心なので高々その 2 倍ほど）が出る。許容は R の 1e-7 倍。
    for (i, (r, &t)) in point.position_m.iter().zip(t).enumerate() {
        let d = CentralBody::Earth
            .state_about_parent(start.plus_seconds(t))
            .unwrap()
            .r_eci
            .norm();
        let tol = if i == 0 { 3.0 } else { 1e-7 * gamma * d };
        assert!(
            (r[0] - gamma * d).abs() < tol,
            "{i}: {r:?} vs {}",
            gamma * d
        );
        assert!(r[1].abs() < tol && r[2].abs() < tol, "{i}: {r:?}");
    }
    let halo = rotating(idx("L2HALO"));
    let th = &v.phases[idx("L2HALO")].path.as_ref().unwrap().t_s;
    for (r, &t) in halo.position_m.iter().zip(th) {
        let d = CentralBody::Earth
            .state_about_parent(start.plus_seconds(t))
            .unwrap()
            .r_eci
            .norm();
        let centre = [gamma * d, 0.0, 0.0];
        let off = norm(&[r[0] - centre[0], r[1] - centre[1], r[2] - centre[2]]);
        assert!(off < 0.5 * gamma * d, "{off} vs {}", 0.5 * gamma * d);
    }
    assert!(halo.position_m.iter().all(|r| r[0] > 0.0));
}

/// 原点のまわりを回る天体（月）の輪は、見せる期間の始めから公転 1 周だけ（期間が何周分あっても）。組のもう一方（太陽）の列は
/// 期間の全体のまま。1 周の点の数は `body_path_points`（周期を 1 周とした点の数）で、payload は有界。
#[test]
fn the_companion_ring_is_one_revolution_however_long_the_span() {
    let long = OrbitSettings {
        span: Some(Quantity::new(120.0, "d")),
        ..far_orbit()
    };
    let v = view_with(vec![phase("FAR", long)]);
    let f = frame_of(&v, CentralBody::Sun, CentralBody::Earth);
    let from = f
        .phases
        .iter()
        .map(|p| v.phases[p.phase as usize].start_s.unwrap())
        .fold(f64::INFINITY, f64::min);
    let to = f
        .phases
        .iter()
        .map(|p| v.phases[p.phase as usize].end_s.unwrap())
        .fold(f64::NEG_INFINITY, f64::max);
    let period = CentralBody::Moon.orbital_period_s().expect("moon period");
    assert!(to - from > 3.0 * period, "{}", to - from);
    let by = |role| f.bodies.iter().find(|b| b.role == role).unwrap();
    let ring = by(OrbitViewRotatingRole::Companion).path.as_ref().unwrap();
    assert_eq!(ring.t_s.len(), ring.position_m.len());
    assert!(
        (ring.t_s[0] - from).abs() < 1e-6,
        "{} vs {from}",
        ring.t_s[0]
    );
    let last = *ring.t_s.last().unwrap();
    assert!((last - ring.t_s[0] - period).abs() < 1e-6 * period);
    assert!(
        ring.t_s.len() >= 120 && ring.t_s.len() <= 2000,
        "{}",
        ring.t_s.len()
    );
    // 月の距離の範囲に収まり、軌道の半径（原点からの距離）は 1 周で保たれる
    for p in &ring.position_m {
        assert!((3.56e8..4.07e8).contains(&norm(p)), "{p:?}");
    }
    // 区間の時刻の月の位置は、輪が終わった後も期間の終わりまで続き、始めは輪の始めと重なる
    let far = f
        .phases
        .iter()
        .find(|p| v.phases[p.phase as usize].id.as_deref() == Some("FAR"))
        .unwrap();
    let path = v.phases[far.phase as usize].path.as_ref().unwrap();
    let [moon] = far.companions.as_slice() else {
        panic!("{:?}", far.companions);
    };
    assert_eq!(moon.body, CentralBody::Moon);
    assert_eq!(moon.t_s.len(), moon.position_m.len());
    assert_eq!(moon.t_s[0], 0.0);
    assert!((moon.t_s.last().unwrap() - path.span_s).abs() < 1e-6 * path.span_s);
    for p in &moon.position_m {
        assert!((3.56e8..4.07e8).contains(&norm(p)), "{p:?}");
    }
    // 組のもう一方（太陽）の列は期間の全体
    let sun = by(OrbitViewRotatingRole::Partner).path.as_ref().unwrap();
    assert!((sun.t_s[0] - from).abs() < 1e-6);
    assert!((sun.t_s.last().unwrap() - to).abs() < 1e-6 * (to - from));
}
