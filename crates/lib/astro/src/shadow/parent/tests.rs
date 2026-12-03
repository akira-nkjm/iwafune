use super::*;
use crate::constants::{AU, R_EARTH, R_MOON, R_SUN};
use crate::orbit::{OrbitSpec, Trajectory};
use sat_units::typed::Qty;

fn circular_about(central: CentralBody) -> Trajectory {
    let mut o = OrbitSpec::circular(
        Epoch::parse("2029-06-01T00:00:00Z").unwrap(),
        Qty::from_raw(100e3),
        Qty::from_raw(1.0),
        Qty::ZERO,
    );
    o.central = central;
    Trajectory::Elements(o)
}

/// 影を作る天体: 中心天体の親が太陽でないときだけ（月の周回の地球）。地球・惑星の周回は無し。
#[test]
fn caster_is_the_parent_unless_it_is_the_sun() {
    assert_eq!(
        circular_about(CentralBody::Moon).extra_shadow_caster(),
        Some(CentralBody::Earth)
    );
    for c in [CentralBody::Earth, CentralBody::Mars, CentralBody::Venus] {
        assert_eq!(circular_about(c).extra_shadow_caster(), None, "{c:?}");
    }
    // 親が無い（太陽）周回にも無い
    assert_eq!(circular_about(CentralBody::Sun).extra_shadow_caster(), None);
    // 期間を持つ軌道でも同じ
    assert_eq!(
        circular_about(CentralBody::Moon)
            .with_span(3600.0)
            .extra_shadow_caster(),
        Some(CentralBody::Earth)
    );
}

/// 手計算: 地球の本影の円錐は、半径 R_E から太陽との半径差 (R_S − R_E) / D の割合で細る。
/// 月の平均距離 x = 384,400 km での本影の半径は R_E − x (R_S − R_E) / D ≈ 4,607 km。
#[test]
fn earth_umbra_radius_at_the_moon_distance() {
    let x = 384_400e3;
    let radius = R_EARTH - x * (R_SUN - R_EARTH) / AU;
    assert!((radius - 4.607e6).abs() < 2e3, "{radius}");
    let sun = Vec3::new(AU, 0.0, 0.0);
    let at = |perp: f64| {
        body_shadow_factor(
            Vec3::new(-x, perp, 0.0),
            sun,
            Vec3::ZERO,
            R_EARTH,
            ShadowModel::Conical,
        )
    };
    // 半径の内側（1 %）は本影、外側（半影の幅は約 2 × 月の距離 × 太陽の見かけの半径）は半影
    assert_eq!(at(radius * 0.99), 0.0);
    assert!(at(radius * 1.01) > 0.0 && at(radius * 1.01) < 1.0);
    let penumbra = radius + 2.0 * x * (R_SUN / AU);
    assert_eq!(at(penumbra * 1.01), 1.0);
    // 月の円盤が丸ごと本影に入る限界の中心のずれ
    assert!(radius - R_MOON > 2.8e6);
}

/// 全日照の保証と、実際の月食（総月食 2029-06-26、極大 03:23:22 TD、本影食分 1.8436。NASA の月食カタログ LE2001-2100 の値）
/// を含む期間を探せること。
#[test]
fn windows_contain_the_catalogued_lunar_eclipses() {
    let start = Epoch::parse("2029-01-01T00:00:00Z").unwrap();
    let year = 365.0 * 86400.0;
    let w =
        extra_shadow_windows(CentralBody::Moon, CentralBody::Earth, start, year, 2.0e6).unwrap();
    assert!(!w.is_empty());
    for date in ["2029-06-26T03:22:00Z", "2029-12-20T22:41:00Z"] {
        let t = Epoch::parse(date).unwrap().seconds_since(start);
        assert!(w.iter().any(|&(a, b)| a <= t && t <= b), "{date}");
    }
    // 窓の外は、月の中心でも全日照（地球の影が届かない）
    let mut outside_checked = 0;
    for k in 0..(year as usize / 3600) {
        let t = k as f64 * 3600.0;
        if w.iter().any(|&(a, b)| a <= t && t <= b) {
            continue;
        }
        let e = start.plus_seconds(t);
        let sun = CentralBody::Moon.relative_position_m(Body::Sun, e);
        let f = shadow_factors(
            CentralBody::Moon,
            Some(CentralBody::Earth),
            e,
            Vec3::ZERO,
            sun,
            ShadowModel::Conical,
        );
        assert_eq!(f.caster, 1.0, "t = {t}");
        outside_checked += 1;
    }
    assert!(outside_checked > 8000);
    // 半影・本影が月の中心にかかる時間は、窓の中にある
    assert!(w.iter().map(|&(a, b)| b - a).sum::<f64>() < 0.1 * year);
}
