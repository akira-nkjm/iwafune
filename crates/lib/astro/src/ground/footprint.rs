//! 球の近似での地上の可視範囲。

use super::GroundTrackPoint;
use crate::math::Vec3;
use core::f64::consts::{FRAC_PI_2, TAU};

/// 球面の可視範囲の角半径 [rad]。衛星が球の内側または表面なら範囲は無い。
pub fn footprint_radius_rad(radius_m: f64, distance_m: f64, elevation_rad: f64) -> f64 {
    if distance_m <= radius_m {
        return 0.0;
    }
    let elevation_rad = elevation_rad.clamp(0.0, FRAC_PI_2);
    ((radius_m / distance_m * elevation_rad.cos()).acos() - elevation_rad).max(0.0)
}

/// 直下点を中心とした小円の経度・緯度。末尾の点で小円を閉じる。
pub fn footprint_circle(
    center: &GroundTrackPoint,
    radius_rad: f64,
    segments: usize,
) -> Vec<GroundTrackPoint> {
    if radius_rad <= 0.0 || segments < 3 {
        return Vec::new();
    }
    let (lon, lat) = (center.lon_rad, center.lat_rad);
    let normal = Vec3::from_spherical(lon, lat);
    let east = Vec3::from_spherical(lon + FRAC_PI_2, 0.0);
    let north = normal.cross(east);
    let (sin_r, cos_r) = radius_rad.sin_cos();
    let mut circle: Vec<_> = (0..segments)
        .map(|i| {
            let (sin_a, cos_a) = (TAU * i as f64 / segments as f64).sin_cos();
            let p = normal * cos_r + (north * cos_a + east * sin_a) * sin_r;
            GroundTrackPoint {
                lon_rad: p.y.atan2(p.x),
                lat_rad: p.z.atan2(p.x.hypot(p.y)),
                alt_m: 0.0,
                t_s: center.t_s,
            }
        })
        .collect();
    if let Some(&first) = circle.first() {
        circle.push(first);
    }
    circle
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::R_EARTH;

    #[test]
    fn circular_orbit_footprint_matches_the_triangle() {
        let h = 550_000.0;
        let el = 10_f64.to_radians();
        // 地球中心・地上点・衛星の三角形で、地上点の角は π/2 + el。
        // 中心の角を ψ とすると衛星の角は π/2 − el − ψ。
        // 正弦定理から cos(el + ψ) / R = cos(el) / (R + h)。
        let expected = (R_EARTH / (R_EARTH + h) * el.cos()).acos() - el;
        let actual = footprint_radius_rad(R_EARTH, R_EARTH + h, el);
        assert!((actual - expected).abs() < 1e-12);

        let center = GroundTrackPoint {
            t_s: 0.0,
            lat_rad: 82_f64.to_radians(),
            lon_rad: 179_f64.to_radians(),
            alt_m: h,
        };
        let outline = footprint_circle(&center, actual, 24);
        assert_eq!(outline.first(), outline.last());
        let normal = Vec3::from_spherical(center.lon_rad, center.lat_rad);
        for p in outline {
            let direction = Vec3::from_spherical(p.lon_rad, p.lat_rad);
            assert!((normal.dot(direction) - expected.cos()).abs() < 1e-12);
        }
    }
}
