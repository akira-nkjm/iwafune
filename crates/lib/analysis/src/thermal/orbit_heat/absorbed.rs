//! 1 時刻の外部入熱（節点ごと）。外面ごとの吸収熱は、日照割合（直達日射）と環境に開いている割合（アルベド・惑星の赤外）を、
//! 関節の姿勢へ動かした評価器から読んで求める。時系列の平均と定常の固定の向きは兄弟の `external`。

use super::Geometry;
use crate::structure::external_geometry::LitSurfaces;
use crate::thermal::environment::ResolvedEnvironment;
use crate::thermal::joints::JointPose;
use crate::thermal::network::{Compiled, Surface};
use sat_astro::illumination::{
    albedo_irradiance_w_m2, body_view_factor, solar_incidence, sub_satellite_sun_cos,
};
use sat_astro::math::Vec3;

/// 外面 1 枚の吸収熱 [W]。`lit` は面の日照割合（直達日射にだけ掛ける。ほかの部品に覆われた範囲を除いてある）、
/// `exposed` は覆われていない割合（アルベドと惑星の赤外にだけ掛ける）。
fn surface_absorbed(
    s: &Surface,
    normal: Vec3,
    lit: f64,
    exposed: f64,
    env: &ResolvedEnvironment,
    g: &Geometry,
) -> f64 {
    let flux = env.solar_flux_w_m2.unwrap_or(g.solar_flux_w_m2);
    let solar = s.alpha * flux * s.area_m2 * solar_incidence(normal, g.sun_dir, g.sunlit) * lit;
    let Some(r) = g.r_m else {
        return solar;
    };
    let f = body_view_factor(normal, r, env.body_radius_m);
    let cos_sun = sub_satellite_sun_cos(r, g.sun_dir);
    let albedo =
        albedo_irradiance_w_m2(s.alpha, flux, env.albedo, f, cos_sun) * s.area_m2 * exposed;
    let ir = s.eps * env.ir.emitted_w_m2(env.albedo, flux, cos_sun) * f * s.area_m2 * exposed;
    solar + albedo + ir
}

/// 影と覆いを、どの部品について数えるか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blockers {
    /// すべての部品（通常の入熱）
    All,
    /// 熱の外面を持つ部品だけ（外面を持たない部品は無いものとする。外面を持つ部品が遮った入熱はその部品が吸収するので失われず、
    /// 外面を持たない部品が遮って吸収されない入熱を、`All` との差で知るための比較用）
    SurfacedOnly,
}

/// 節点ごとの外部入熱 [W]。
pub(crate) fn absorbed(
    net: &Compiled,
    env: &ResolvedEnvironment,
    g: &Geometry,
    poses: &[JointPose],
) -> Vec<f64> {
    absorbed_with(net, env, g, poses, Blockers::All)
}

/// 節点ごとの外部入熱 [W] と、その姿勢での宇宙への放射の係数 [W/K⁴]（書かれた姿勢のままなら `None`。`Compiled::space` を使う）。
/// 覆い・向き合いは関節の姿勢で変わるので、アルベド・惑星の赤外の入熱と宇宙への放射は同じ姿勢の評価器から求める。
pub(crate) fn absorbed_posed(
    net: &Compiled,
    env: &ResolvedEnvironment,
    g: &Geometry,
    poses: &[JointPose],
) -> (Vec<f64>, Option<Vec<f64>>) {
    let moved = net.pose_shading(poses);
    let q = absorbed_in(net, env, g, poses, moved.as_deref(), Blockers::All);
    (q, moved.as_deref().map(|l| net.space_in(l)))
}

/// 節点ごとの外部入熱 [W]。`blockers` は影と覆いに数える部品を選ぶ。
pub(super) fn absorbed_with(
    net: &Compiled,
    env: &ResolvedEnvironment,
    g: &Geometry,
    poses: &[JointPose],
    blockers: Blockers,
) -> Vec<f64> {
    absorbed_in(
        net,
        env,
        g,
        poses,
        net.pose_shading(poses).as_deref(),
        blockers,
    )
}

/// [`absorbed_with`] の本体。`moved` は関節の姿勢へ動かした評価器（書かれた姿勢のままなら `None`）。
fn absorbed_in(
    net: &Compiled,
    env: &ResolvedEnvironment,
    g: &Geometry,
    poses: &[JointPose],
    moved: Option<&LitSurfaces>,
    blockers: Blockers,
) -> Vec<f64> {
    let shadow = moved.or(net.shading.as_ref());
    let mut q = vec![0.0; net.len()];
    for s in &net.surfaces {
        let normal = net.motion.normal(s.input, s.normal, poses);
        let lit = if g.sunlit > 0.0 && normal.dot(g.sun_dir) > 0.0 {
            shadow.map_or(1.0, |l| match (blockers, s.cell) {
                (Blockers::All, None) => l.lit(s.input, g.sun_dir),
                (Blockers::All, Some(c)) => l.lit_cell(s.input, c, g.sun_dir),
                (Blockers::SurfacedOnly, None) => l.lit_surfaced_only(s.input, g.sun_dir),
                (Blockers::SurfacedOnly, Some(c)) => {
                    l.lit_surfaced_only_cell(s.input, c, g.sun_dir)
                }
            })
        } else {
            1.0
        };
        let exposed = match (shadow, blockers) {
            (Some(l), Blockers::SurfacedOnly) => s.exposed_in(l, true),
            (Some(l), Blockers::All) if moved.is_some() => s.exposed_in(l, false),
            _ => s.exposed,
        };
        q[s.node] += surface_absorbed(s, normal, lit, exposed, env, g);
    }
    q
}
