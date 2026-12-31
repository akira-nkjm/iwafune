//! 軌道から決める明るい天体（月周回の地球、地球周回の月、衛星の無い天体）のテスト。

use super::*;
use sat_astro::attitude::AttitudeLaw;
use sat_astro::constants::{R_EARTH, R_MOON};
use sat_astro::math::Quat;
use sat_astro::orbit::{OrbitSpec, Propagator};
use sat_astro::time::Epoch;

fn epoch() -> Epoch {
    Epoch::parse("2027-04-01T00:00:00Z").unwrap()
}

/// 慣性固定（機体 = ECI）で `central` を高度 100 km・傾斜角 `incl`・RAAN `raan` の円軌道で 1 周する時系列。
fn inertial_timeline(central: CentralBody, incl: f64, raan: f64, step_s: f64) -> TimelineSpec {
    let mut orbit = OrbitSpec::circular_about(
        central,
        epoch(),
        Qty::from_raw(100e3),
        Qty::from_raw(incl),
        Qty::from_raw(raan),
    );
    orbit.propagator = Propagator::Kepler;
    let span = Qty::from_raw(orbit.period_s());
    TimelineSpec::new(
        orbit,
        AttitudeLaw::Inertial {
            q_body_to_eci: Quat::IDENTITY,
        },
        span,
        Qty::from_raw(step_s),
    )
}

fn sensor(id: &str, boresight: Vec3) -> SensorFovSensor {
    SensorFovSensor {
        id: id.to_owned(),
        boresight,
        fov_half_angle: None,
        exclusion_sun: None,
        exclusion_earth: None,
        // 円盤の縁から 1° 以内を侵入とする
        exclusion_moon: Some(Qty::from_raw(1f64.to_radians())),
        max_intrusion_fraction: None,
        max_intrusion_by_target: Vec::new(),
    }
}

/// 月から見た地球の方向（ECI の単位ベクトル）。暦の月の位置（地心）の符号を変えたもの。
fn earth_from_moon(at: Epoch) -> Vec3 {
    (-CentralBody::Moon.position_eci_m(at))
        .normalized()
        .unwrap()
}

fn find(r: &SensorFovResult, t: SensorFovTarget) -> &SensorFovTargetResult {
    r.targets.iter().find(|x| x.target == t).unwrap()
}

#[test]
fn bodies_follow_the_orbit() {
    use SensorFovTarget::{Earth, EarthLimb, Moon, Sun};
    assert_eq!(
        SensorFovTarget::for_orbit(CentralBody::Earth),
        [Sun, EarthLimb, Moon]
    );
    assert_eq!(
        SensorFovTarget::for_orbit(CentralBody::Moon),
        [Sun, EarthLimb, Earth]
    );
    // 衛星も太陽でない親も無い天体は太陽と縁だけ（惑星の「子」である太陽は数えない）
    for c in [CentralBody::Mars, CentralBody::Jupiter, CentralBody::Sun] {
        assert_eq!(SensorFovTarget::for_orbit(c), [Sun, EarthLimb]);
    }
}

/// 月周回: 軌道面の法線を月から見た地球の方向に合わせると、衛星は月の陰に入らない。
/// 視線を地球に向けたセンサは、地球の円盤（見込み半角 asin(R_E/d) ≈ 0.95°）の縁から 1° 以内に周回中ずっといる。
/// 逆向きのセンサは侵入しない。
#[test]
fn lunar_orbit_sensor_sees_the_earth_disc() {
    let u = earth_from_moon(epoch());
    let d = CentralBody::Moon.position_eci_m(epoch()).norm();
    // 手計算: 月まで 36〜41 万 km なので見込み半角は 0.89°〜1.03°
    let rho = (R_EARTH / d).asin();
    assert!(rho.to_degrees() > 0.89 && rho.to_degrees() < 1.03, "{rho}");
    // 軌道の法線 n = (sin i sin Ω, −sin i cos Ω, cos i) = u
    let incl = u.z.acos();
    let raan = u.x.atan2(-u.y);
    let input = SensorFovInput {
        timeline: inertial_timeline(CentralBody::Moon, incl, raan, 20.0),
        sensors: vec![sensor("TOWARD", u), sensor("AWAY", -u)],
        joints: Vec::new(),
    };
    let out = SensorFov::run(&input).unwrap();
    let toward = find(&out.sensors[0], SensorFovTarget::Earth);
    // 視線は月の中心から見た地球の中心。衛星の位置の差（≤ 1838 km / d ≈ 0.27°）と月の動き（周回中 ≈ 1.1°）だけずれる。
    // 縁までの角 = ずれ − ρ は −ρ より大きく、1° − ρ より小さい
    assert!(
        toward.min_angle.value() > -rho * 1.05,
        "{:?}",
        toward.min_angle
    );
    assert!(toward.min_angle.value() < 0.0);
    assert_eq!(toward.intrusion_fraction.value(), 1.0);
    assert_eq!(toward.windows.len(), 1);
    // 時刻 0 のサンプル: 衛星の位置 r から地球まで d' = |−r_moon − r|、縁までの角 = ∠(u, d') − asin(R_E/|d'|)
    let r0 = input.timeline.orbit().state_at(0.0).unwrap().r_eci;
    let to_earth = -CentralBody::Moon.position_eci_m(epoch()) - r0;
    let hand = u.angle_to(to_earth) - (R_EARTH / to_earth.norm()).asin();
    let ch = out
        .series
        .channels
        .iter()
        .find(|c| c.key == "TOWARD:earth")
        .unwrap();
    assert!((ch.values[0] - hand).abs() < 1e-12);
    // 衛星は月の陰に入らず、逆向きのセンサはおよそ 180° − ρ（視線が地球の反対側）で侵入しない
    let away = find(&out.sensors[1], SensorFovTarget::Earth);
    assert_eq!(away.intrusion_fraction.value(), 0.0);
    assert!(away.windows.is_empty());
    assert!(away.min_angle.value() > std::f64::consts::PI - 1.5 * rho - 0.01);
    // 月の縁（中心天体の縁。鍵は `earth_limb`）と、禁止角を与えなかった太陽は結果に出ない
    assert!(
        out.sensors[0]
            .targets
            .iter()
            .all(|t| t.target == SensorFovTarget::Earth)
    );
    assert!(
        out.series
            .channels
            .iter()
            .any(|c| c.key == "TOWARD:earth_limb")
    );
    assert!(out.series.channels.iter().all(|c| c.key != "TOWARD:moon"));
}

/// 軌道面が地球の方向を含むと、衛星は周回の一部で月の陰（月が地球をさえぎる側）に入り、その間は侵入を数えない。
/// 軌道半径 r = R_M + 100 km、月の半径 R_M の円柱の中に入るのは、地球方向からの角 φ が 90° 超で r sin φ < R_M のとき。
/// φ > 180° − asin(R_M / r) = 109.0° から反対側まで 2 × 71.0° = 142° → 周回の 39.4%。
#[test]
fn lunar_orbit_far_side_hides_the_earth() {
    let u = earth_from_moon(epoch());
    // 軌道面が u を含む: 法線 n ⟂ u。n = u × z の向き（u が z と平行でなければよい）
    let n = u.cross(Vec3::Z).normalized().unwrap();
    let incl = n.z.acos();
    let raan = n.x.atan2(-n.y);
    let input = SensorFovInput {
        timeline: inertial_timeline(CentralBody::Moon, incl, raan, 10.0),
        sensors: vec![sensor("TOWARD", u)],
        joints: Vec::new(),
    };
    let out = SensorFov::run(&input).unwrap();
    let r = R_MOON + 100e3;
    let hidden = 2.0 * (R_MOON / r).asin() / std::f64::consts::TAU;
    assert!((hidden - 0.394).abs() < 0.001, "{hidden}");
    let f = find(&out.sensors[0], SensorFovTarget::Earth)
        .intrusion_fraction
        .value();
    // 周回中に月が地球に対して動く（≈ 1.1°）ぶん境界が動くので、手計算の 1 − 0.394 に 0.02 の余裕を見る
    assert!((f - (1.0 - hidden)).abs() < 0.02, "{f}");
}

/// 地球周回: 調べる天体と並びは従来どおり（太陽、地球の縁、月）。月は点として扱い、地球は出ない。
#[test]
fn earth_orbit_keeps_sun_limb_and_moon() {
    let timeline = inertial_timeline(CentralBody::Earth, 0.9, 0.3, 60.0);
    let mut s = sensor("S", Vec3::X);
    s.exclusion_sun = Some(Qty::from_raw(0.5));
    s.exclusion_earth = Some(Qty::from_raw(0.5));
    s.exclusion_moon = Some(Qty::from_raw(3.2));
    let out = SensorFov::run(&SensorFovInput {
        timeline: timeline.clone(),
        sensors: vec![s],
        joints: Vec::new(),
    })
    .unwrap();
    let keys: Vec<_> = out.series.channels.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, ["S:sun", "S:earth_limb", "S:moon"]);
    let order: Vec<_> = out.sensors[0].targets.iter().map(|t| t.target).collect();
    assert_eq!(
        order,
        [
            SensorFovTarget::Sun,
            SensorFovTarget::EarthLimb,
            SensorFovTarget::Moon
        ]
    );
    // 月の角は視線 X と衛星から月への方向のなす角そのもの（円盤の半径を引かない）
    let moon = find(&out.sensors[0], SensorFovTarget::Moon);
    let samples = timeline::build(&timeline).unwrap();
    let hand = samples
        .iter()
        .map(|p| {
            let to_moon = CentralBody::Moon.position_eci_m(p.epoch) - p.r_eci;
            Vec3::X.angle_to(to_moon)
        })
        .fold(f64::INFINITY, f64::min);
    assert!((moon.min_angle.value() - hand).abs() < 1e-12);
}

/// 衛星も太陽でない親も無い火星の周回: 太陽と火星の縁だけ。月・地球のキーは出ず、止まらない。
#[test]
fn mars_orbit_checks_only_sun_and_limb() {
    let mut s = sensor("S", Vec3::X);
    s.exclusion_sun = Some(Qty::from_raw(0.5));
    s.exclusion_earth = Some(Qty::from_raw(0.5));
    let out = SensorFov::run(&SensorFovInput {
        timeline: inertial_timeline(CentralBody::Mars, 1.0, 0.0, 60.0),
        sensors: vec![s],
        joints: Vec::new(),
    })
    .unwrap();
    let keys: Vec<_> = out.series.channels.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, ["S:sun", "S:earth_limb"]);
    assert_eq!(out.sensors[0].targets.len(), 2);
    assert!(
        out.checks
            .iter()
            .all(|c| !c.key.ends_with(":moon") && !c.key.ends_with(":earth"))
    );
}

/// 出力は、地球以外を回る軌道のときだけ中心天体を書く（地球周回の出力は従来と同じ。表示名が天体に合うように使われる）。
#[test]
fn the_output_names_a_central_body_only_away_from_the_earth() {
    let run = |central| {
        SensorFov::run(&SensorFovInput {
            timeline: inertial_timeline(central, 0.5, 0.0, 60.0),
            sensors: vec![sensor("S", Vec3::X)],
            joints: Vec::new(),
        })
        .unwrap()
    };
    assert_eq!(run(CentralBody::Earth).central, None);
    assert_eq!(run(CentralBody::Moon).central, Some(CentralBody::Moon));
    let json = serde_json::to_value(run(CentralBody::Earth)).unwrap();
    assert!(json.get("central").is_none());
}
