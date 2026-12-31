//! 外部入熱（節点ごと）の、時系列の周回平均と定常解析の固定の向き。影を数えたときの面の日照割合の報告もここで組む。
//! 1 点の入熱の計算は親の `absorbed`。

use super::{
    Blockers, Geometry, ThermalEnvironment, ThermalExposure, absorbed_posed, absorbed_with,
    timeline_geometry,
};
use crate::spec::{
    AnalysisError, Check, SUNLIT_THRESHOLD, Verdict, orbit_mean, orbit_ranges, quantity_text,
};
use crate::structure::external_geometry::{LitSurfaces, ShadowLoss, ShadowingReport};
use crate::thermal::environment::ResolvedEnvironment;
use crate::thermal::joints::JointPose;
use crate::thermal::network::{Compiled, RadiativeLinks};
use sat_astro::math::Vec3;
use sat_astro::orbit::semi_major_axis_from_altitude;
use sat_astro::timeline::{TimelineSample, TimelineSpec, time_mean};
use sat_units::typed::{Fraction, Power, Qty};
use std::borrow::Cow;
use std::rc::Rc;

impl ExternalHeat {
    /// この入熱と同じ姿勢の係数で、宇宙へと節点間で放射する網（定常解を解くのに使う。係数が書かれた姿勢のままなら元の網）。
    pub(crate) fn network<'a>(&self, net: &'a Compiled) -> Cow<'a, Compiled> {
        if self.space.is_none() && self.links.is_none() {
            return Cow::Borrowed(net);
        }
        Cow::Owned(net.with_radiation(self.space.clone(), self.links.clone()))
    }
}

/// 節点ごとの外部入熱 [W] と、影を数えたときの面の日照割合の報告。
pub(crate) struct ExternalHeat {
    pub q: Vec<f64>,
    /// 宇宙への放射の係数 [W/K⁴] の、入熱と同じサンプルでの平均（関節の姿勢で覆いが変わるとき。書かれた姿勢のままなら `None` で `Compiled::space`）
    pub space: Option<Vec<f64>>,
    /// 節点間の放射の係数の、同じサンプルでの平均（内部の部品が関節で動くとき。書かれた姿勢のままなら `None` で `Compiled::rad`）
    pub links: Option<RadiativeLinks>,
    pub shadowing: Option<ShadowingReport>,
}

/// 影を落とす・面を覆う部品が外面を持たないときの警告を出す、それらが遮った入熱の割合（影と覆いを数えた入熱の合計に対する）の下限。**この値はここだけ。**
pub const SHADOW_LOSS_WARNING_FRACTION: f64 = 0.02;

/// 出力サンプルの順に、角度が未定義のときに使う前の姿勢を更新する。
fn joint_samples<'a>(
    net: &'a Compiled,
    geo: &'a [Geometry],
) -> impl Iterator<Item = (&'a Geometry, Vec<JointPose>)> {
    geo.iter().scan(Vec::new(), |previous, g| {
        *previous = net.motion.at(g.t_s, g.targets, previous);
        Some((g, previous.clone()))
    })
}

/// 覆い・向き合う面の報告に、関節の姿勢で測った日照割合と影を落とす部品を加える（集計は書かれた姿勢と同じ `summary_at`）。
fn joint_shadow_summary(
    net: &Compiled,
    shading: &LitSurfaces,
    geo: &[Geometry],
) -> ShadowingReport {
    let posed: Vec<(Option<Rc<LitSurfaces>>, Vec3)> = joint_samples(net, geo)
        .filter(|(g, _)| g.sunlit >= SUNLIT_THRESHOLD)
        .map(|(g, poses)| (net.motion.shading(shading, &poses), g.sun_dir))
        .collect();
    shading.summary_at(
        posed
            .iter()
            .map(|(pose, sun)| (pose.as_deref().unwrap_or(shading), *sun)),
    )
}

/// 面の日照割合（影）と覆われた面積の報告: 日照中のサンプルの太陽方向について、面ごとの最小と平均、影を落とす部品、
/// 外面を持たない部品が遮って吸収されない入熱（外面を持つ部品の影と覆いだけを数えた入熱の合計 − すべての影と覆いを数えた入熱の合計。`mean` でサンプルを 1 つの値にする）。
/// 網に部品の箱が無ければ `None`。
pub(crate) fn shadowing_report(
    net: &Compiled,
    env: &ResolvedEnvironment,
    geo: &[Geometry],
    mean: &dyn Fn(&[f64]) -> f64,
) -> Option<ShadowingReport> {
    let shading = net.shading.as_ref()?;
    let mut report = if net.motion.is_empty() {
        let sunward: Vec<Vec3> = geo
            .iter()
            .filter(|g| g.sunlit >= SUNLIT_THRESHOLD)
            .map(|g| g.sun_dir)
            .collect();
        shading.summary(&sunward)
    } else {
        joint_shadow_summary(net, shading, geo)
    };
    let (with, without): (Vec<f64>, Vec<f64>) = joint_samples(net, geo)
        .map(|(g, poses)| {
            (
                absorbed_with(net, env, g, &poses, Blockers::All)
                    .iter()
                    .sum::<f64>(),
                absorbed_with(net, env, g, &poses, Blockers::SurfacedOnly)
                    .iter()
                    .sum::<f64>(),
            )
        })
        .unzip();
    // 外面を持たない部品が遮った分: 外面を持つ部品の影と覆いだけの入熱 − すべての影と覆いの入熱
    let (with, without) = (mean(&with), mean(&without));
    let parts: Vec<String> = report
        .casters
        .iter()
        .chain(report.coverers.iter().flatten())
        .filter(|id| !shading.has_surface(id))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .cloned()
        .collect();
    report.lost = Some(ShadowLoss {
        parts,
        power: Qty::from_raw(without - with),
        fraction: Fraction::new(if with > 0.0 {
            (without - with) / with
        } else {
            0.0
        }),
    });
    Some(report)
}

/// 外面を持たない部品が遮って（影を落として・面を覆って）吸収されない入熱が、入熱の合計に対して [`SHADOW_LOSS_WARNING_FRACTION`] を超えるときの警告。
pub(crate) fn shadow_loss_check(report: &ShadowingReport, key: &str) -> Option<Check> {
    let lost = report.lost.as_ref()?;
    if lost.parts.is_empty() || lost.fraction.value() <= SHADOW_LOSS_WARNING_FRACTION {
        return None;
    }
    Some(Check::new(
        key,
        "Heat intercepted by parts without an outer surface",
        Verdict::Warning,
        format!(
            "Parts without an outer surface ({}) intercept {} by shadows and covered faces ({:.1} % of the absorbed heat; warning above {:.0} %), so that heat is absorbed nowhere. Give them an outer surface (area, normal, absorptivity, emissivity) or lump them into a surface",
            lost.parts.join(", "),
            quantity_text::<Power>(lost.power.value()),
            100.0 * lost.fraction.value(),
            100.0 * SHADOW_LOSS_WARNING_FRACTION,
        ),
    ))
}

/// 時系列のサンプル（日照中のもの）の太陽方向についての、面の日照割合の報告（影の損失は時間平均）。
pub(crate) fn sample_shadowing(
    net: &Compiled,
    env: &ResolvedEnvironment,
    samples: &[TimelineSample],
) -> Option<ShadowingReport> {
    let geometry: Vec<Geometry> = samples.iter().map(Geometry::from_sample).collect();
    let times: Vec<_> = samples.iter().map(|s| s.t_s).collect();
    shadowing_report(net, env, &geometry, &|v| time_mean(&times, v))
}

/// 時系列の入熱の周回平均 [W]（`crate::spec::orbit_mean`。完全な周回が無ければ全期間の平均）と、影の報告。
pub(crate) fn mean_heat(
    net: &Compiled,
    env: &ThermalEnvironment,
    spec: &TimelineSpec,
) -> Result<ExternalHeat, AnalysisError> {
    let env = env.resolve(spec.orbit().central())?;
    let (t, geo) = timeline_geometry(spec)?;
    let ranges = orbit_ranges(&t, spec.orbit().cycle());
    let mut links = Vec::with_capacity(geo.len());
    let (per_sample, spaces): (Vec<Vec<f64>>, Vec<Option<Vec<f64>>>) = joint_samples(net, &geo)
        .map(|(g, poses)| {
            links.push(net.links_at(&poses));
            absorbed_posed(net, &env, g, &poses)
        })
        .unzip();
    let average = |at: &dyn Fn(usize, usize) -> f64| -> Vec<f64> {
        (0..net.len())
            .map(|i| {
                let v: Vec<f64> = (0..per_sample.len()).map(|k| at(k, i)).collect();
                orbit_mean(&t, &v, &ranges)
            })
            .collect()
    };
    let q = average(&|k, i| per_sample[k][i]);
    // 宇宙への放射の係数は、入熱と同じサンプルの平均（一定の節点温度なら、放射の平均は係数の平均 × T⁴）。
    // 動かした姿勢が 1 つも無ければ書かれた姿勢の係数のまま
    let space = spaces
        .iter()
        .any(Option::is_some)
        .then(|| average(&|k, i| spaces[k].as_ref().map_or(net.space[i], |v| v[i])));
    let mean = |v: &[f64]| orbit_mean(&t, v, &ranges);
    Ok(ExternalHeat {
        q,
        space,
        links: net.mean_links(&links, mean),
        shadowing: shadowing_report(net, &env, &geo, &mean),
    })
}

/// 定常解析の入熱 [W] と、影の報告。
pub(crate) fn exposure_heat(
    net: &Compiled,
    env: &ThermalEnvironment,
    exposure: &ThermalExposure,
) -> Result<ExternalHeat, AnalysisError> {
    match exposure {
        ThermalExposure::OrbitAverage { timeline } => mean_heat(net, env, timeline),
        ThermalExposure::Fixed {
            sun_dir_body,
            nadir_body,
            altitude,
            central,
        } => {
            let env = env.resolve(*central)?;
            let flux = match (env.solar_flux_w_m2, central.nominal_solar_flux_w_m2()) {
                (Some(f), _) | (None, Some(f)) => f,
                (None, None) => {
                    return Err(AnalysisError::InvalidInput(format!(
                        "No conventional Sun distance for central body {central:?}. Set solar_flux"
                    )));
                }
            };
            let r = nadir_body
                .and_then(Vec3::normalized)
                .map(|n| -n * semi_major_axis_from_altitude(*central, altitude.value()));
            let sun_dir = sun_dir_body
                .and_then(Vec3::normalized)
                .unwrap_or(Vec3::ZERO);
            let g = Geometry {
                t_s: 0.0,
                sun_dir,
                targets: sun_dir.into(),
                sunlit: if sun_dir_body.is_some() { 1.0 } else { 0.0 },
                solar_flux_w_m2: flux,
                r_m: r,
            };
            let poses = net.motion.at(g.t_s, g.targets, &[]);
            let (q, space) = absorbed_posed(net, &env, &g, &poses);
            Ok(ExternalHeat {
                q,
                space,
                links: net.links_at(&poses).map(|l| l.to_vec()),
                shadowing: shadowing_report(net, &env, &[g], &|v| {
                    v.first().copied().unwrap_or(0.0)
                }),
            })
        }
    }
}
