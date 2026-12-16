//! 面への入射（太陽・中心天体）。**電源（発電）と熱（入熱）で共有する。**

use crate::constants::{AU, SOLAR_CONSTANT};
use crate::math::Vec3;

/// 太陽光の入射係数 = max(0, n·s) × 日照率。`normal` と `sun_dir` は同じ座標系の単位ベクトル。
pub fn solar_incidence(normal: Vec3, sun_dir: Vec3, shadow_factor: f64) -> f64 {
    normal.dot(sun_dir).max(0.0) * shadow_factor.clamp(0.0, 1.0)
}

/// 太陽からの距離 `sun_distance_m` [m] での太陽光の強さ [W/m²] = SOLAR_CONSTANT·(AU/d)²。
///
/// 距離が 0 以下（太陽の中心。物理的にありえず、呼び出し側は位置の大きさか 1 AU の慣例値しか渡さない）のときは
/// 0 割りを避けて 1 AU の値 [`SOLAR_CONSTANT`] を返す。太陽が中心天体の軌道でも距離は軌道半径で正。
pub fn solar_flux_w_m2(sun_distance_m: f64) -> f64 {
    if sun_distance_m <= 0.0 {
        return SOLAR_CONSTANT;
    }
    let ratio = AU / sun_distance_m;
    SOLAR_CONSTANT * ratio * ratio
}

/// 太陽距離が分かればその距離の太陽光の強さ、分からなければ 1 AU の値 [`SOLAR_CONSTANT`]（慣例）。
/// **「距離が無いときは 1 AU」の規則はここだけ**（電源の太陽電池が使う）。
pub fn solar_flux_or_nominal_w_m2(sun_distance_m: Option<f64>) -> f64 {
    sun_distance_m.map_or(SOLAR_CONSTANT, solar_flux_w_m2)
}

/// 平板が半径 `body_radius_m` の中心天体（地球・月・惑星）を見る形態係数（0〜1）。`normal_eci` は面の外向き法線、
/// `r_eci_m` は中心天体の中心から衛星への位置 [m]（同じ座標系）。
///
/// 球に対する傾いた平板の形態係数（Lambert 面、片面）。天体の見込み半角を λ（sin λ = R/r）、
/// 法線とナディアのなす角を θ とすると:
/// - θ ≤ π/2 − λ（天体全体が面の前にある）: F = cos θ · sin² λ
/// - θ ≥ π/2 + λ（天体が面の裏）: F = 0
/// - その間（地平線が面を横切る）: 部分的に見える場合の厳密式（Howell, View Factor Catalog C-9）
pub fn body_view_factor(normal_eci: Vec3, r_eci_m: Vec3, body_radius_m: f64) -> f64 {
    let r = r_eci_m.norm();
    let (Some(n), Some(nadir)) = (normal_eci.normalized(), (-r_eci_m).normalized()) else {
        return 0.0;
    };
    if r <= body_radius_m {
        // 地表以下は地表の値で打ち切る。天体は下半分の半空間を埋めるので、平板が見る割合は (1 + cos θ)/2
        // （地表のすぐ上の厳密式の r → R の極限と連続）。
        return 0.5 * (1.0 + n.dot(nadir).clamp(-1.0, 1.0));
    }
    let h = r / body_radius_m; // H = r/R
    let sin_lambda = 1.0 / h;
    let lambda = sin_lambda.asin();
    let cos_theta = n.dot(nadir).clamp(-1.0, 1.0);
    let theta = cos_theta.acos();
    let half_pi = core::f64::consts::FRAC_PI_2;
    if theta <= half_pi - lambda {
        return cos_theta * sin_lambda * sin_lambda;
    }
    if theta >= half_pi + lambda {
        return 0.0;
    }
    partial_view_factor(h, theta)
}

/// 直下点の太陽天頂角の cos（夜側は 0 に切る）。`r_eci_m` は中心天体の中心から衛星への位置 [m]、`sun_dir` は同じ座標系の太陽方向（単位ベクトル）。
/// 中心天体のアルベドと、天体の赤外放射（月の昼側）が使う。位置が 0 なら 0。
pub fn sub_satellite_sun_cos(r_eci_m: Vec3, sun_dir: Vec3) -> f64 {
    r_eci_m
        .normalized()
        .map_or(0.0, |u| u.dot(sun_dir).max(0.0))
}

/// 中心天体のアルベド（反射した太陽光）の面への入射 [W/m²] = `coefficient · flux · albedo · F · cos_sun`。
/// `F` は面の形態係数（[`body_view_factor`]）、`cos_sun` は直下点の太陽天頂角の cos（[`sub_satellite_sun_cos`]）。
/// `coefficient` は入射に掛ける係数（熱は太陽光の吸収率、電源はセルの反射光への感度。1 なら入射そのもの）。
/// **アルベドの入射の式はここだけ**（熱の外面と電源の太陽電池が使う。掛ける順は呼び出し側の結果を変えないよう固定）。
pub fn albedo_irradiance_w_m2(
    coefficient: f64,
    flux_w_m2: f64,
    albedo: f64,
    view_factor: f64,
    cos_sun: f64,
) -> f64 {
    coefficient * flux_w_m2 * albedo * view_factor * cos_sun
}

/// [`albedo_irradiance_w_m2`] を、面の外向き法線 `normal_eci`・衛星の位置 `r_eci_m`・天体の半径・太陽方向から求める。
/// `normal_eci`・`r_eci_m`・`sun_dir` は同じ座標系（機体座標系でも ECI でもよい）。
pub fn body_albedo_irradiance_w_m2(
    coefficient: f64,
    flux_w_m2: f64,
    albedo: f64,
    normal_eci: Vec3,
    r_eci_m: Vec3,
    body_radius_m: f64,
    sun_dir: Vec3,
) -> f64 {
    albedo_irradiance_w_m2(
        coefficient,
        flux_w_m2,
        albedo,
        body_view_factor(normal_eci, r_eci_m, body_radius_m),
        sub_satellite_sun_cos(r_eci_m, sun_dir),
    )
}

/// 地平線が面を横切る場合の形態係数（Howell C-9 の式）。
fn partial_view_factor(h: f64, theta: f64) -> f64 {
    let pi = core::f64::consts::PI;
    let (sin_t, cos_t) = theta.sin_cos();
    let x = (h * h - 1.0).sqrt();
    let y = -x * cos_t / sin_t;
    let y_clamped = y.clamp(-1.0, 1.0);
    let term1 = (1.0 / (pi * h * h))
        * (cos_t * y_clamped.acos() - x * sin_t * (1.0 - y * y).max(0.0).sqrt());
    let term2 = (1.0 / pi) * (sin_t * (1.0 - y * y).max(0.0).sqrt() / x).atan();
    (term1 + term2).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{R_EARTH, R_MOON};

    fn earth_view_factor(n: Vec3, r: Vec3) -> f64 {
        body_view_factor(n, r, R_EARTH)
    }

    #[test]
    fn incidence_is_cosine_and_clipped() {
        assert!((solar_incidence(Vec3::X, Vec3::X, 1.0) - 1.0).abs() < 1e-15);
        assert_eq!(solar_incidence(Vec3::X, -Vec3::X, 1.0), 0.0);
        let s = Vec3::new(1.0, 1.0, 0.0).normalized().expect("nonzero");
        assert!((solar_incidence(Vec3::X, s, 0.5) - 0.5 / 2.0_f64.sqrt()).abs() < 1e-15);
    }

    /// 直下点が真昼（太陽が衛星の真上の向き）で、地球を向く平板（法線 = ナディア）の入射 = `S·a·F`。
    /// 高度 550 km では天体全体が面の前にあるので `F = cos 0 · sin²λ = (R/(R+h))²`
    /// （R = `R_EARTH`、R + h = R + 550 km）≈ 0.84750、`S = 1361`、`a = 0.30`（`EARTH_ALBEDO`）から `E = 1361·0.30·0.84750 = 346.03 W/m²`。
    #[test]
    fn albedo_irradiance_on_nadir_plate_at_the_subsolar_point() {
        let r = Vec3::new(R_EARTH + 550.0e3, 0.0, 0.0);
        let f_hand = (R_EARTH / (R_EARTH + 550.0e3)).powi(2);
        assert!((f_hand - 0.8475).abs() < 1e-4);
        let e = body_albedo_irradiance_w_m2(
            1.0,
            SOLAR_CONSTANT,
            crate::constants::EARTH_ALBEDO,
            -Vec3::X,
            r,
            R_EARTH,
            Vec3::X,
        );
        assert!((e - SOLAR_CONSTANT * 0.30 * f_hand).abs() < 1e-9);
        assert!((e - 346.0).abs() < 0.1);
        // 夜側（太陽が反対）は 0、係数は線形に掛かる
        let night = body_albedo_irradiance_w_m2(1.0, 1361.0, 0.3, -Vec3::X, r, R_EARTH, -Vec3::X);
        assert_eq!(night, 0.0);
        let half = body_albedo_irradiance_w_m2(0.5, 1361.0, 0.3, -Vec3::X, r, R_EARTH, Vec3::X);
        assert!((half - 0.5 * e).abs() < 1e-9);
    }

    /// 地表（r = R）の平板が見る地面の割合は (1 + cos θ)/2（θ は法線とナディアのなす角。立てた板は半分）。
    /// 地表のすぐ上（r = R(1 + 1e-9)）の値と連続する。
    #[test]
    fn view_factor_on_the_surface_is_the_half_space_limit() {
        let on = Vec3::new(R_EARTH, 0.0, 0.0);
        let above = Vec3::new(R_EARTH * (1.0 + 1e-9), 0.0, 0.0);
        for theta in [0.0_f64, 0.5, 1.0, core::f64::consts::FRAC_PI_2, 2.0, 3.0] {
            let n = Vec3::new(-theta.cos(), theta.sin(), 0.0);
            let want = 0.5 * (1.0 + theta.cos());
            let f = earth_view_factor(n, on);
            assert!((f - want).abs() < 1e-12, "θ={theta}: {f} vs {want}");
            let f_above = earth_view_factor(n, above);
            assert!(
                (f_above - want).abs() < 1e-4,
                "θ={theta}: {f_above} vs {want}"
            );
        }
    }

    #[test]
    fn flux_at_one_au_is_solar_constant() {
        assert!((solar_flux_w_m2(AU) - SOLAR_CONSTANT).abs() < 1e-9);
        assert!((solar_flux_w_m2(2.0 * AU) - SOLAR_CONSTANT / 4.0).abs() < 1e-9);
    }

    #[test]
    fn non_positive_distance_falls_back_to_one_au_value() {
        assert_eq!(solar_flux_w_m2(0.0), SOLAR_CONSTANT);
        assert_eq!(solar_flux_w_m2(-1.0), SOLAR_CONSTANT);
        // 太陽が中心天体の軌道でも距離は軌道半径で正（太陽までの距離が 0 になるサンプルは無い）
        let r = 3.0e10;
        assert!((solar_flux_w_m2(r) / SOLAR_CONSTANT - (AU / r).powi(2)).abs() < 1e-9);
    }

    #[test]
    fn nadir_facing_plate_at_550_km() {
        // ナディア向き: F = (R/r)²。550 km で ≈ 0.8526。
        let r = Vec3::new(R_EARTH + 550e3, 0.0, 0.0);
        let f = earth_view_factor(-Vec3::X, r);
        let expected = (R_EARTH / (R_EARTH + 550e3)).powi(2);
        assert!((f - expected).abs() < 1e-12, "{f}");
        assert_eq!(earth_view_factor(Vec3::X, r), 0.0);
    }

    /// 月の 100 km のナディア向き: F = (R/r)² = (1737.4/1837.4)² ≈ 0.894（半径だけが違う同じ式）。
    #[test]
    fn nadir_facing_plate_over_the_moon() {
        let r = Vec3::new(R_MOON + 100e3, 0.0, 0.0);
        let f = body_view_factor(-Vec3::X, r, R_MOON);
        assert!((f - 0.894_1).abs() < 1e-3, "{f}");
    }

    #[test]
    fn view_factor_is_continuous_across_regimes() {
        let r = Vec3::new(R_EARTH + 550e3, 0.0, 0.0);
        let mut prev = earth_view_factor(-Vec3::X, r);
        for i in 1..=1800 {
            let theta = (i as f64) * core::f64::consts::PI / 1800.0;
            let n = Vec3::new(-theta.cos(), theta.sin(), 0.0);
            let f = earth_view_factor(n, r);
            assert!((f - prev).abs() < 5e-3, "θ={theta}: {prev} → {f}");
            assert!(
                f <= prev + 1e-12,
                "not monotonically decreasing, theta={theta}"
            );
            prev = f;
        }
        // 側面（θ = 90°）の値: 550 km で ≈ 0.31（Howell の表と整合する大きさ）
        let side = earth_view_factor(Vec3::Y, r);
        assert!(side > 0.25 && side < 0.36, "{side}");
    }
}
