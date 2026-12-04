use super::*;

fn epoch() -> Epoch {
    Epoch::parse("2027-04-01T00:00:00Z").expect("epoch")
}

const SUN_EARTH: RotatingPair = RotatingPair {
    primary: CentralBody::Sun,
    secondary: CentralBody::Earth,
};
const EARTH_MOON: RotatingPair = RotatingPair {
    primary: CentralBody::Earth,
    secondary: CentralBody::Moon,
};

/// 地球まわりの低い軌道は太陽–地球だけ、月の距離の `EARTH_MOON_REACH_FRACTION` 倍に届けば地球–月も。月は地球–月、太陽（日心）は出さない、
/// 惑星は太陽との組。境は「以上」。
#[test]
fn pairs_follow_the_stated_rule() {
    assert_eq!(rotating_pairs(CentralBody::Earth, 7.0e6), vec![SUN_EARTH]);
    let edge = EARTH_MOON_REACH_FRACTION * A_MOON;
    assert_eq!(
        rotating_pairs(CentralBody::Earth, edge * 0.999),
        vec![SUN_EARTH]
    );
    assert_eq!(
        rotating_pairs(CentralBody::Earth, edge),
        vec![SUN_EARTH, EARTH_MOON]
    );
    assert_eq!(rotating_pairs(CentralBody::Moon, 2.0e6), vec![EARTH_MOON]);
    assert!(rotating_pairs(CentralBody::Sun, 2.0e11).is_empty());
    let mars = rotating_pairs(CentralBody::Mars, 1.0e7);
    assert_eq!(
        mars,
        vec![RotatingPair {
            primary: CentralBody::Sun,
            secondary: CentralBody::Mars
        }]
    );
    // 静止軌道（地心 42164 km）は月の距離の 0.11 倍で、規則の下限に届かない
    assert!(42.164e6 < edge);
}

/// 太陽の地心の位置は回転座標系で (−d, 0, 0)（d は 2 天体の距離）。ECI では向きが 1 年で 1 周するが、回転座標系では動かない。
#[test]
fn the_primary_sits_on_minus_x_at_the_pair_distance() {
    let times: Vec<f64> = (0..8).map(|i| i as f64 * 40.0 * 86_400.0).collect();
    let sun: Vec<Vec3> = times
        .iter()
        .map(|&t| {
            let e = epoch().plus_seconds(t);
            CentralBody::Sun.position_eci_m(e) - CentralBody::Earth.position_eci_m(e)
        })
        .collect();
    let rot = to_rotating(SUN_EARTH, epoch(), &times, &sun).expect("rotating");
    for (i, (&t, r)) in times.iter().zip(&rot).enumerate() {
        let d = CentralBody::Earth
            .state_about_parent(epoch().plus_seconds(t))
            .expect("state")
            .r_eci
            .norm();
        assert!((r.x + d).abs() < 1e-6 * d, "{i}: x {} vs -{d}", r.x);
        assert!(r.y.abs() < 1e-9 * d && r.z.abs() < 1e-9 * d, "{i}: {r:?}");
    }
    // ECI では向きが変わっている（変換が何もしていないわけではない）
    assert!(
        sun[0]
            .normalized()
            .expect("n")
            .dot(sun[4].normalized().expect("n"))
            < 0.0
    );
}

/// 地球–月の回転座標系で、地球原点の月は (+d, 0, 0)。
#[test]
fn the_moon_sits_on_plus_x_in_the_earth_moon_frame() {
    let times = [0.0, 5.0 * 86_400.0, 11.0 * 86_400.0];
    let moon: Vec<Vec3> = times
        .iter()
        .map(|&t| CentralBody::Moon.position_eci_m(epoch().plus_seconds(t)))
        .collect();
    let rot = to_rotating(EARTH_MOON, epoch(), &times, &moon).expect("rotating");
    for (r, m) in rot.iter().zip(&moon) {
        assert!((r.x - m.norm()).abs() < 1e-6 * m.norm());
        assert!(r.y.abs() < 1e-9 * m.norm() && r.z.abs() < 1e-9 * m.norm());
    }
}

/// 太陽–地球の回転座標系で、地心の月は地球から月の距離（356000〜407000 km の範囲。月の近地点・遠地点の範囲）のまま、
/// 黄道面からの高さは月の軌道の傾き（約 5.1°）の範囲に収まる。写すことで長さは変わらない。
#[test]
fn the_moon_keeps_its_orbital_radius_in_the_sun_earth_frame() {
    let (t_s, r_eci) = body_path(
        CentralBody::Earth,
        CentralBody::Moon,
        epoch(),
        (0.0, 60.0 * 86_400.0),
        200,
    )
    .expect("moon");
    let rot = to_rotating(SUN_EARTH, epoch(), &t_s, &r_eci).expect("rotating");
    for (a, b) in r_eci.iter().zip(&rot) {
        assert!((a.norm() - b.norm()).abs() < 1e-6 * a.norm());
        assert!((3.56e8..4.07e8).contains(&b.norm()), "{}", b.norm());
        // 軌道面の法線（z）に対する高さの比は sin(傾き) 以下。地球の公転面（黄道）に対する月の軌道の傾きは 5.3° まで
        assert!(
            b.z.abs() <= b.norm() * 5.4_f64.to_radians().sin(),
            "{}",
            b.z
        );
    }
    // 2 か月で月は回転座標系を 2 周ほど回る（x の符号が変わる）
    assert!(rot.iter().any(|p| p.x > 0.0) && rot.iter().any(|p| p.x < 0.0));
}

/// 太陽–地球の線上の点（太陽と反対側、地球から 1.5e9 m、ラグランジュ点 L2 の近く）は、時刻が違っても回転座標系で動かない
/// （ECI では太陽の向きと一緒に回る）。
#[test]
fn a_point_on_the_line_stays_fixed() {
    let k = 1.5e9;
    let times: Vec<f64> = (0..6).map(|i| i as f64 * 61.0 * 86_400.0).collect();
    let pts: Vec<Vec3> = times
        .iter()
        .map(|&t| {
            let e = epoch().plus_seconds(t);
            let sun = CentralBody::Sun.position_eci_m(e) - CentralBody::Earth.position_eci_m(e);
            sun.normalized().expect("dir") * -k
        })
        .collect();
    let rot = to_rotating(SUN_EARTH, epoch(), &times, &pts).expect("rotating");
    for r in &rot {
        assert!((r.x - k).abs() < 1e-6 * k && r.y.abs() < 1e-6 * k && r.z.abs() < 1e-6 * k);
    }
}

/// `rotating_body_path` は `body_path` を同じ時刻で写したもの。
#[test]
fn a_rotating_body_path_is_the_transformed_body_path() {
    let span = (86_400.0, 10.0 * 86_400.0);
    let (t, r) = body_path(CentralBody::Earth, CentralBody::Moon, epoch(), span, 50).expect("eci");
    let (t2, r2) = rotating_body_path(
        SUN_EARTH,
        CentralBody::Earth,
        CentralBody::Moon,
        epoch(),
        span,
        50,
    )
    .expect("rot");
    assert_eq!(t, t2);
    assert_eq!(r2, to_rotating(SUN_EARTH, epoch(), &t, &r).expect("again"));
    assert_eq!(t2[0], 86_400.0);
}
