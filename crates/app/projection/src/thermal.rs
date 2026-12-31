//! 熱の射影: `thermal.steady`・`thermal.transient`。節点は既定で 1 部品 1 節点で、`analysis.thermal.nodes`（節点 → 部品）は
//! まとめたい部品だけを書く上書き。部品 → 節点の対応を決めるのは fune-model の `ThermalSettings::node_map` だけ（[`thermal_nodes`] が呼ぶ）。
//! 熱の計算（入熱・放射・解法・電力 → 発熱の変換・表面材の混ぜ方・温度範囲の判定）は sat-analysis が行う。
//! ここは部品と設定の値を集めるだけ（ネットワークは [`network`]）。既定値（プリセットの環境・解析マージン）も解析が持つ。

mod capacity;
mod heaters;
mod joints;
mod network;
mod plates;

use crate::context::{Context, mode_def};
use crate::missing::MissingInputs;
use crate::parts::{POWER_REASON, has_value, state_values_written};
use crate::pose;
use crate::quantity::setting_opt;
use crate::timeline;
pub use capacity::check;
use fune_model::Target;
use fune_model::design::setting_dims as dims;
use fune_model::design::{
    AnalysisSystem, ThermalCaseSettings, ThermalNodes, ThermalPresetKind, ThermalSettings,
};
use fune_model::path::SettingPath;
use fune_model::resolve::ResolvedPart;
pub(crate) use heaters::on_power;
use heaters::{heaters, is_thermostat};
pub(crate) use network::coatings;
use network::network;
use sat_analysis::spec::{Analysis, SamplingSpan, requested_step_s};
use sat_analysis::thermal::network::{ThermalModeLoads, ThermalModePart};
use sat_analysis::thermal::planet::planet_environment;
use sat_analysis::thermal::steady::ThermalSteadyCase;
use sat_analysis::thermal::transient::{ThermalHeatPhase, ThermalInitial};
use sat_analysis::thermal::{
    ThermalEnvironment, ThermalExposure, ThermalMarginPolicy, ThermalPreset, ThermalSteadyInput,
    ThermalTransientInput,
};
use sat_analysis::thermal::{ThermalSteady, ThermalTransient};
use sat_astro::ephem::CentralBody;
use sat_units::typed::{Dimensionless, Fraction, Power, Qty};

fn settings<'a>(ctx: &'a Context<'_>, m: &mut MissingInputs) -> Option<&'a ThermalSettings> {
    let s = ctx.thermal_settings();
    m.need(
        s,
        thermal(&[]),
        "Thermal analysis settings (analysis/thermal.toml)",
    )
}

/// `analysis.thermal.<…>`（`analysis/thermal.toml` のキー）。
pub(crate) fn thermal(keys: &[&str]) -> SettingPath {
    AnalysisSystem::Thermal.setting_path().child(keys)
}

/// 熱の節点と部品 → 節点の対応（解決後の設計の部品すべてに対して。決め方は `ThermalSettings::node_map`）。
/// 熱容量が 0 の部品（質量 0）が自分の節点になるときは、取付先の熱容量のある節点にまとめる（[`capacity::lump_massless`]）。
pub(crate) fn thermal_nodes(ctx: &Context<'_>, s: &ThermalSettings) -> ThermalNodes {
    let map = s.node_map(ctx.parts().map(|p| p.id.as_str()));
    capacity::lump_massless(ctx, s, map)
}

/// 内部発熱の源のすべて（部品の状態ごとの電力・RF 出力・heat_fraction。発熱への変換は解析の中。モード表示が使う）。モードによらない。
/// 熱を出す節点は `[heat_node]` に書いた節点、無ければ部品の属する節点（既定は部品自身の節点）。
/// 書かれているのに読めない値は、部品を外さずに、対象を名指しして不足入力に記録する。
pub fn heat_sources(
    ctx: &Context<'_>,
    s: &ThermalSettings,
    m: &mut MissingInputs,
) -> Vec<ThermalModePart> {
    sources(ctx, s, true, m)
}

/// 解析に渡すモードの発熱の源: [`heat_sources`] からサーモスタット付きのヒータを除いたもの（ヒータは [`heaters`] で別に渡す。二重に数えない）。
fn analysis_loads(
    ctx: &Context<'_>,
    s: &ThermalSettings,
    mode: Option<&str>,
    m: &mut MissingInputs,
) -> Option<ThermalModeLoads> {
    let mode = mode.and_then(|id| ctx.mode(id))?;
    Some(ThermalModeLoads {
        mode: mode_def(mode),
        parts: sources(ctx, s, false, m),
    })
}

/// 内部発熱の源。`with_thermostats` が偽ならサーモスタット付きのヒータを除く。
fn sources(
    ctx: &Context<'_>,
    s: &ThermalSettings,
    with_thermostats: bool,
    m: &mut MissingInputs,
) -> Vec<ThermalModePart> {
    heaters::heat_nodes(ctx, s)
        .iter()
        .filter_map(|(pid, node)| {
            let p = ctx.part(pid)?;
            if !with_thermostats && is_thermostat(ctx, p) {
                return None;
            }
            source_of(ctx, p, node, m)
        })
        .collect()
}

/// 部品 1 つの内部発熱の源（消費電力を持つ部品だけ。`node` は熱を出す節点）。形状データの書き出し（`geometry`）も使う。
pub(crate) fn source_of(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    node: &str,
    m: &mut MissingInputs,
) -> Option<ThermalModePart> {
    // 消費電力を持つ部品だけが発熱の源（構体やパネルは渡さない。電源の mode_load と同じ選び方）
    if !has_value(p, "power") {
        return None;
    }
    let power = state_values_written::<Power>(ctx, p, "power", POWER_REASON, m);
    let why = "Fraction of the power that becomes heat";
    let heat_fraction = ctx.scalar_written::<Dimensionless>(p, "heat_fraction", why, m);
    // 熱になる割合が書かれていれば RF 出力は使わない（`ThermalLoad::dissipation`）ので読まない
    // （割合のほうが読めないときも、不足は割合だけ）
    let rf_output = if has_value(p, "heat_fraction") {
        None
    } else {
        let why = "RF output (a value, or a value per state)";
        state_values_written(ctx, p, "rf_output", why, m)
    };
    Some(ThermalModePart {
        id: p.id.clone(),
        node: node.to_string(),
        count: p.count_or_one(),
        redundancy: crate::parts::redundancy(p),
        states: p.states.clone(),
        power: power.unwrap_or_default(),
        rf_output: rf_output.unwrap_or_default(),
        heat_fraction: heat_fraction.map(Fraction::new),
    })
}

/// プリセットの対応（値は解析の `thermal::preset` が持つ）。
fn preset(p: ThermalPresetKind) -> ThermalPreset {
    match p {
        ThermalPresetKind::Hot => ThermalPreset::Hot,
        ThermalPresetKind::Cold => ThermalPreset::Cold,
        ThermalPresetKind::SafeMode => ThermalPreset::SafeMode,
    }
}

/// 解析マージンの方針（`[margin]`。書かれていない値は解析の既定値）。
fn margin(s: &ThermalSettings, m: &mut MissingInputs) -> ThermalMarginPolicy {
    let Some(policy) = &s.margin else {
        return ThermalMarginPolicy::default();
    };
    ThermalMarginPolicy {
        uncertainty: setting_opt(
            &dims::THERMAL_MARGIN_UNCERTAINTY,
            &[],
            policy.uncertainty.as_ref(),
            m,
        ),
        warning_band: setting_opt(
            &dims::THERMAL_MARGIN_WARNING_BAND,
            &[],
            policy.warning_band.as_ref(),
            m,
        ),
        heater_duty_warning: None,
    }
}

/// 環境条件 `id`（`[case.<id>]`）の入熱の環境。中心天体の環境の既定値を解析が持たなければ
/// （`sat_analysis::thermal::planet`）、アルベドと赤外放射を不足入力にする。太陽距離の慣例値の無い天体では、
/// プリセットの 1 AU の太陽光を使えないので太陽光の強さも求める。
fn environment(
    id: &str,
    c: &ThermalCaseSettings,
    central: Option<CentralBody>,
    m: &mut MissingInputs,
) -> ThermalEnvironment {
    if let Some(body) = central {
        let at = |key: &str| thermal(&["case", id, key]);
        if planet_environment(body).is_none() {
            if c.albedo.is_none() {
                m.push(at("albedo"), format!("Albedo of central body {body:?}"));
            }
            if c.planet_ir.is_none() {
                m.push(
                    at("planet_ir"),
                    format!("Infrared emission of central body {body:?}"),
                );
            }
        }
        // 太陽中心ではプリセットを使わず、太陽光は時刻ごとの太陽距離から決まる（`sat_analysis::thermal::environment`）
        if c.preset.is_some()
            && c.solar_flux.is_none()
            && body.nominal_sun_distance_m().is_none()
            && body != CentralBody::Sun
        {
            m.push(
                at("solar_flux"),
                "Solar flux (the preset value is for 1 AU)",
            );
        }
    }
    // 書かれていない値は None のまま渡す（既定値は解析が持つ）
    ThermalEnvironment {
        preset: c.preset.map(preset),
        solar_flux: setting_opt(
            &dims::THERMAL_CASE_SOLAR_FLUX,
            &[id],
            c.solar_flux.as_ref(),
            m,
        ),
        albedo: c.albedo.map(Fraction::new),
        planet_ir: setting_opt(
            &dims::THERMAL_CASE_PLANET_IR,
            &[id],
            c.planet_ir.as_ref(),
            m,
        ),
        space_temperature: None,
    }
}

/// `thermal.steady`: `analysis.thermal` の環境条件ごとに軌道平均の 1 ケース。
pub fn steady(ctx: &Context<'_>) -> Result<ThermalSteadyInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let Some(s) = settings(ctx, &mut m) else {
        return Err(m);
    };
    // 網の則はモードの無いときのもの。条件のモードで違う則は条件ごとに渡す（`joint_laws`）
    let net = network(&ctx.with_joint_mode(None), s, ThermalSteady::ID, &mut m);
    let thermostats = heaters(ctx, s, &mut m);
    let mut cases = Vec::new();
    for (id, c) in &s.cases {
        let mode = c.mode.as_deref();
        let Some(mut t) = timeline::timeline_over(ctx, mode, SamplingSpan::OrbitAverage, &mut m)
        else {
            continue;
        };
        if c.beta.is_some() && ctx.beta_applies(dims::THERMAL_CASE_BETA.at(&[id]), &mut m) {
            t.sampling.beta = setting_opt(&dims::THERMAL_CASE_BETA, &[id], c.beta.as_ref(), &mut m);
        }
        cases.push(ThermalSteadyCase {
            id: id.clone(),
            label: fune_model::display_name::name_or_id(c.label.as_deref(), id),
            environment: environment(id, c, Some(t.orbit().central()), &mut m),
            exposure: ThermalExposure::OrbitAverage { timeline: t },
            loads: Vec::new(),
            mode_loads: analysis_loads(ctx, s, mode, &mut m),
            heaters: thermostats.clone(),
            joint_laws: pose::joint_laws_in(
                ctx,
                mode,
                net.joints.iter().map(|j| (&j.id, &j.law)),
                &mut m,
            ),
        });
    }
    if s.cases.is_empty() {
        m.push(
            thermal(&["case"]),
            "Thermal environment conditions ([case.<name>])",
        );
    }
    let margin = margin(s, &mut m);
    m.finish(|| {
        Some(ThermalSteadyInput {
            network: net,
            cases,
            margin,
        })
    })
}

/// 非定常熱の条件は明示 ID、または唯一の条件から選ぶ。
fn transient_case<'a>(
    ctx: &Context<'_>,
    s: &'a ThermalSettings,
    m: &mut MissingInputs,
) -> Option<(&'a String, &'a ThermalCaseSettings)> {
    let selected = ctx.case.and_then(|c| c.thermal_case.as_deref());
    let chosen = match selected {
        Some(id) => s.cases.get_key_value(id),
        None if s.cases.len() == 1 => s.cases.iter().next(),
        None => None,
    };
    if chosen.is_none() {
        let target = ctx.case.map_or_else(
            || thermal(&["case"]).into(),
            |c| Target::case(c.id.as_str(), Some("thermal_case")),
        );
        m.push(
            target,
            "Cannot pick the thermal environment conditions uniquely. Specify an existing thermal_case",
        );
    }
    chosen
}

/// `thermal.transient`: 明示した熱条件（省略時は唯一の条件）で `orbits` 周（ケースの `orbits`、なければ `analysis.thermal.orbits`）。
pub fn transient(ctx: &Context<'_>) -> Result<ThermalTransientInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let Some(s) = settings(ctx, &mut m) else {
        return Err(m);
    };
    let chosen = transient_case(ctx, s, &mut m);
    let mode = chosen.and_then(|(_, c)| c.mode.as_deref());
    let net = network(&ctx.with_joint_mode(mode), s, ThermalTransient::ID, &mut m);
    let Some((id, c)) = chosen else {
        return Err(m);
    };
    let orbits = timeline::series_orbits(ctx, thermal(&["orbits"]), s.orbits);
    let t = timeline::timeline(ctx, mode, orbits, &mut m).map(|mut t| {
        if c.beta.is_some() && ctx.beta_applies(dims::THERMAL_CASE_BETA.at(&[id]), &mut m) {
            t.sampling.beta = setting_opt(&dims::THERMAL_CASE_BETA, &[id], c.beta.as_ref(), &mut m);
        }
        if let Some(step) = setting_opt(&dims::THERMAL_TIME_STEP, &[], s.time_step.as_ref(), &mut m)
        {
            // 1 回限りの軌道（巡航）では、周回の分解能の刻みを期間の既定より細かくしない
            t.sampling.step = Qty::from_raw(requested_step_s(t.orbit().cycle(), step.value()));
        }
        t
    });
    let initial = match setting_opt(
        &dims::THERMAL_INITIAL_TEMPERATURE,
        &[],
        s.initial_temperature.as_ref(),
        &mut m,
    ) {
        Some(temperature) => ThermalInitial::Uniform { temperature },
        None => ThermalInitial::OrbitAverageSteady,
    };
    let central = t.as_ref().map(|t| t.orbit().central());
    let environment = environment(id, c, central, &mut m);
    let margin = margin(s, &mut m);
    let phases = vec![ThermalHeatPhase {
        label: mode.unwrap_or("").to_owned(),
        duration: None,
        loads: Vec::new(),
        mode_loads: analysis_loads(ctx, s, mode, &mut m),
    }];
    let heaters = heaters(ctx, s, &mut m);
    m.finish(|| {
        Some(ThermalTransientInput {
            network: net,
            timeline: t?,
            environment,
            phases,
            heaters,
            initial,
            max_step: None,
            rel_tol: None,
            abs_tol: None,
            margin,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 設定のプリセットの綴り（fune-model）と解析のプリセット（sat-analysis）の綴りが一致する。
    #[test]
    fn preset_spellings_match_the_analysis() {
        for &kind in ThermalPresetKind::ALL {
            let model = serde_json::to_value(kind).unwrap();
            let analysis = serde_json::to_value(preset(kind)).unwrap();
            assert_eq!(model, analysis);
        }
    }
}
