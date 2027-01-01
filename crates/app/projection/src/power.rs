//! 電源の射影: `power.mode_load`・`power.solar_sunlit`・`power.orbit_generation`・`power.energy_balance`・`power.joint_drive`。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::parts::{
    self, POWER_REASON, by_role, direction_body, has_value, label, ratio, state_values_written,
};
use crate::quantity::qty_opt;
use crate::timeline;
use fune_model::Target;
use fune_model::builtin::Role;
use fune_model::design::AnalysisSystem;
use sat_analysis::power::energy_balance::{
    EnergyBalance, EnergyBalanceBattery, EnergyBalanceCase, EnergyBalanceLoad, EnergyBalanceSegment,
};
use sat_analysis::power::mode_load::ModeLoadPart;
use sat_analysis::power::solar::{JointLaws, SolarAlbedo, SolarArray, SolarPanel};
use sat_analysis::power::solar_sunlit::{SolarSunlitCase, SolarSunlitSun};
use sat_analysis::power::{
    EnergyBalanceInput, ModeLoadInput, OrbitGenerationInput, SolarSunlitInput,
};
use sat_analysis::spec::{Analysis, SamplingSpan};
use sat_units::typed::{Area, Dimensionless, Energy, Fraction, Power, Time, Voltage};
use std::collections::BTreeSet;

mod drive;
mod joints;
mod sequence;
mod sizing;
mod thrust;
pub use drive::joint_drive;
pub use sizing::sizing;
pub use thrust::thrust_balance;

/// `power.mode_load`
pub fn mode_load(ctx: &Context<'_>) -> Result<ModeLoadInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let input = mode_load_input(ctx, &mut m);
    m.finish(|| Some(input))
}

/// 部品の電力とモードから `ModeLoadInput` を作る（収支でも使う）。`power` が書かれているのに読めない部品は、外さずに
/// 読めた状態の値だけの表（無ければ空）で残し、対象を名指しして不足入力に記録する。
pub fn mode_load_input(ctx: &Context<'_>, m: &mut MissingInputs) -> ModeLoadInput {
    let parts: Vec<ModeLoadPart> = ctx
        .parts()
        .filter(|p| has_value(p, "power"))
        .map(|p| ModeLoadPart {
            id: p.id.clone(),
            label: label(p),
            group: p.system.map(|s| s.to_string()).unwrap_or_default(),
            count: p.count_or_one(),
            redundancy: crate::parts::redundancy(p),
            states: p.states.clone(),
            power: state_values_written::<Power>(ctx, p, "power", POWER_REASON, m)
                .unwrap_or_default(),
            growth_margin: parts::growth(ctx, p).map(Fraction::new),
        })
        .collect();
    if parts.is_empty() {
        m.push(
            Target::any_part("power"),
            "No part with a power consumption",
        );
    }
    if ctx.ordered_modes().is_empty() {
        m.push(Target::Modes, "Operating modes (modes/<id>.toml)");
    }
    ModeLoadInput {
        parts,
        modes: ctx.modes(),
        default_growth_margin: None,
    }
}

/// 読めない消費電力を 0 として数えた入力（[`parts::unreadable_as_zero`]。モードの合計は下限になる）。上限の違反が読めた値だけで
/// 分かるかを見るときだけに使う。読めない部品は [`mode_load_input`] と同じく `m` に記録する。
pub fn mode_load_readable(ctx: &Context<'_>, m: &mut MissingInputs) -> ModeLoadInput {
    let mut found = MissingInputs::new();
    let mut input = mode_load_input(ctx, &mut found);
    for u in found.clone().into_vec() {
        for part in input
            .parts
            .iter_mut()
            .filter(|p| u.part.as_ref() == Some(&p.id))
        {
            parts::unreadable_as_zero(&mut part.power);
        }
    }
    m.extend(found);
    input
}

/// 太陽電池パネル（role = solar_panel）の並び。
pub fn solar_array(ctx: &Context<'_>, m: &mut MissingInputs) -> SolarArray {
    let panels: Vec<SolarPanel> = by_role(ctx, Role::SolarPanel)
        .filter_map(|p| {
            let why = "Solar panel values";
            let area = parts::extensive_qty::<Area>(ctx, p, "area", why, m);
            let eff = ratio(ctx, p, "cell_efficiency", why, m);
            let normal = direction_body(
                ctx,
                p,
                "normal",
                "Generating-surface normal (part frame)",
                m,
            );
            // 任意の係数は書かれていなければ None（既定値は解析が持つ）。書かれているのに読めなければ不足入力
            let mut factor = |attr: &str| {
                ctx.scalar_written::<Dimensionless>(p, attr, why, m)
                    .map(Fraction::new)
            };
            let packing_factor = factor("packing_factor");
            let eol_factor = factor("eol_factor");
            Some(SolarPanel {
                id: p.id.clone(),
                area: area?,
                cell_efficiency: Fraction::new(eff?),
                packing_factor,
                eol_factor,
                normal: normal?,
            })
        })
        .collect();
    if panels.is_empty() {
        m.push(
            Target::any_of_roles(&[Role::SolarPanel], None),
            "No solar panel part (kind with role = solar_panel)",
        );
    }
    let shadowing = crate::structure::shadowing(
        ctx,
        AnalysisSystem::Power,
        ctx.power_settings().and_then(|p| p.shadowing),
    );
    let joints = joints::solar_joints(ctx, &panels, shadowing.as_ref(), m);
    SolarArray {
        panels,
        joints,
        albedo: albedo(ctx, m),
        solar_flux: None,
        conversion_efficiency: ctx
            .setting(
                power_key(&["conversion_efficiency"]),
                ctx.power_settings().and_then(|p| p.conversion_efficiency),
            )
            .map(Fraction::new),
        shadowing,
    }
}

/// アルベドの入射（`analysis.power.albedo.enabled = true` のときだけ。書かれていなければオフ）。値は書かれたままで、既定値は解析が持つ。
/// 中心天体が既定のアルベドを持たず値も無ければ、不足入力にする（熱のアルベドは読まない）。
fn albedo(ctx: &Context<'_>, m: &mut MissingInputs) -> Option<SolarAlbedo> {
    let settings = ctx.power_settings().and_then(|p| p.albedo.as_ref());
    ctx.note(power_key(&["albedo", "enabled"]));
    let settings = settings.filter(|a| a.enabled == Some(true))?;
    ctx.note(power_key(&["albedo", "value"]));
    ctx.note(power_key(&["albedo", "response"]));
    // 実際の中心天体は軌道の組み立てが決める（ラグランジュ点の軌道は `primary`/`secondary` から）。軌道の不足入力は
    // 時系列の射影が報告するので、ここでは捨てる。軌道が決まらなければ判断しない。
    let central = ctx
        .trajectory(&mut MissingInputs::new())
        .map(|t| t.central());
    if let Some(central) = central
        && settings.value.is_none()
        && central.default_albedo().is_none()
    {
        m.push(
            power_key(&["albedo", "value"]),
            format!("Albedo of central body {central:?}"),
        );
    }
    Some(SolarAlbedo {
        value: settings.value.map(Fraction::new),
        response: settings.response.map(Fraction::new),
    })
}

/// `analysis.power.<…>`（`analysis/power.toml` のキー）。
fn power_key(keys: &[&str]) -> fune_model::path::SettingPath {
    AnalysisSystem::Power.setting_path().child(keys)
}

/// `power.solar_sunlit`: 姿勢則を持つモードごとに 1 ケース（軌道の時系列で日照中を評価）。
pub fn solar_sunlit(ctx: &Context<'_>) -> Result<SolarSunlitInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let array = solar_array(&ctx.with_joint_mode(None), &mut m);
    let mut cases = Vec::new();
    let modes = timeline::modes_with_law(ctx);
    if modes.is_empty() {
        m.push(
            AnalysisSystem::Aocs.setting_path().child(&["law"]),
            "Attitude law (per mode)",
        );
    }
    for mode in modes {
        if let Some(t) =
            timeline::timeline_over(ctx, Some(&mode), SamplingSpan::OrbitAverage, &mut m)
        {
            cases.push(SolarSunlitCase {
                id: mode.clone(),
                label: mode.clone(),
                sun: SolarSunlitSun::Timeline {
                    timeline: Box::new(t),
                },
                joint_laws: joints::laws_in(ctx, &mode, &array, &mut m),
            });
        }
    }
    m.finish(|| Some(SolarSunlitInput { array, cases }))
}

/// `power.orbit_generation`
pub fn orbit_generation(ctx: &Context<'_>) -> Result<OrbitGenerationInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let array = solar_array(ctx, &mut m);
    let mode = timeline::case_mode_id(ctx);
    let t = timeline::timeline(ctx, mode.as_deref(), power_orbits(ctx), &mut m);
    let joint_limits = joints::limits(ctx, &array);
    m.finish(|| {
        Some(OrbitGenerationInput {
            timeline: t?,
            joint_limits,
            array,
            life: None,
        })
    })
}

/// `power.energy_balance`: モードごとに 1 ケース（ケースを選べばそのモードだけ）と、モードの並び
/// （`analysis.power.active_sequence` の並び。[`sequence::active`]）・基本のモード（`analysis.power.base_mode`）・モードの最長継続時間。
pub fn energy_balance(ctx: &Context<'_>) -> Result<EnergyBalanceInput, MissingInputs> {
    energy_balance_with_modes(ctx, &[])
}

/// 電力収支の入力。`extra_modes` は、ケースがモードを選んで姿勢則を絞るときにも姿勢則を残すモード
/// （`power.thrust_balance` の噴射のモード。並びにも基本のモードにも無いことがある）。
pub(crate) fn energy_balance_with_modes(
    ctx: &Context<'_>,
    extra_modes: &[String],
) -> Result<EnergyBalanceInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let main_mode = attitude_mode(ctx, EnergyBalance::ID)?;
    let array = solar_array(&ctx.with_joint_mode(main_mode.as_deref()), &mut m);
    let loads = mode_load_input(ctx, &mut m);
    let mode = timeline::case_mode_id(ctx);
    let t = timeline::timeline(ctx, main_mode.as_deref(), power_orbits(ctx), &mut m);
    let batteries = batteries(ctx, &mut m);
    let cases: Vec<EnergyBalanceCase> = ctx
        .ordered_modes()
        .into_iter()
        .filter(|md| mode.as_ref().is_none_or(|id| md.id.as_str() == id))
        .map(|md| EnergyBalanceCase {
            id: md.id.to_string(),
            label: fune_model::display_name::name_or_id(md.label.as_deref(), md.id.as_str()),
            load: EnergyBalanceLoad::Mode {
                mode: md.id.to_string(),
            },
            attitude: mode_law(ctx, md.id.as_str(), &mut m),
            max_duration: max_duration(md, &mut m),
            timing: sequence::mode_timing(md, &mut m),
        })
        .collect();
    let (sequence, sequence_timing) = sequence::active(ctx, &mut m);
    let base_mode = base_mode(ctx);
    let used = used_modes(
        mode.as_deref(),
        &sequence,
        base_mode.as_deref(),
        extra_modes,
    );
    let mode_attitudes = mode_law_map(ctx, used.as_ref(), &mut m);
    let mode_joint_laws = mode_joint_laws(ctx, &array, used.as_ref(), &mut m);
    m.finish(|| {
        Some(EnergyBalanceInput {
            timeline: t?,
            array,
            life: None,
            batteries,
            loads,
            load_growth: None,
            eclipse_load_threshold: eclipse_load_threshold(ctx),
            cases,
            sequence,
            sequence_timing,
            base_mode,
            mode_attitudes,
            mode_joint_laws,
        })
    })
}

/// ケースがモード `mode` を選ぶときに則を読むモード: そのモードと、並び・基本のモード・`extra` が使うモード
/// （選んだケースと無関係なモードの不完全な則で、解析全体を失敗させない）。モードを選ばなければ `None`（全モード）。
fn used_modes(
    mode: Option<&str>,
    sequence: &[EnergyBalanceSegment],
    base_mode: Option<&str>,
    extra: &[String],
) -> Option<BTreeSet<String>> {
    mode.map(|id| {
        std::iter::once(id)
            .chain(sequence.iter().map(|s| s.mode.as_str()))
            .chain(base_mode)
            .chain(extra.iter().map(String::as_str))
            .map(str::to_owned)
            .collect()
    })
}

/// モードの最長継続時間（`max_duration`）。次元が違えば不足入力。
fn max_duration(
    md: &fune_model::design::Mode,
    m: &mut MissingInputs,
) -> Option<sat_units::typed::Qty<Time>> {
    qty_opt::<Time>(
        md.max_duration.as_ref(),
        Target::mode(md.id.as_str(), None),
        m,
    )
}

/// 蝕の負荷に切り替える日照率のしきい値（`analysis.power.eclipse_load_threshold`。省略時は解析の既定）。
fn eclipse_load_threshold(ctx: &Context<'_>) -> Option<Fraction> {
    ctx.setting(
        power_key(&["eclipse_load_threshold"]),
        ctx.power_settings().and_then(|p| p.eclipse_load_threshold),
    )
    .map(Fraction::new)
}

/// 基本のモード（`analysis.power.base_mode`）。最長継続時間の評価で下に敷き、関節の総回転数を数える。
fn base_mode(ctx: &Context<'_>) -> Option<String> {
    ctx.setting(
        power_key(&["base_mode"]),
        ctx.power_settings().and_then(|p| p.base_mode.clone()),
    )
}

/// 電力収支と逆算の上段のモード（時系列の姿勢則と、太陽電池の組の関節の則が従う）。既定ケースから借りるのはこのモードだけで、
/// β・周回数などは元の ctx を使う。
fn attitude_mode(ctx: &Context<'_>, analysis: &str) -> Result<Option<String>, MissingInputs> {
    ctx.read_default_case(analysis);
    let (attitude_case, _) = crate::case_policy::effective_case(
        Some(ctx.design),
        analysis,
        ctx.case.map(|c| c.id.as_str()),
    );
    let attitude_ctx = ctx.for_case(analysis, attitude_case)?;
    Ok(timeline::case_mode_id(&attitude_ctx))
}

/// モードごとの、`array` の則と違う関節の則（`only` があればそのモードだけ。違わないモードは入れない）。
fn mode_joint_laws(
    ctx: &Context<'_>,
    array: &SolarArray,
    only: Option<&BTreeSet<String>>,
    m: &mut MissingInputs,
) -> std::collections::BTreeMap<String, JointLaws> {
    if array.joints.is_empty() {
        return Default::default();
    }
    ctx.design
        .modes
        .keys()
        .filter(|id| only.is_none_or(|set| set.contains(id.as_str())))
        .map(|id| (id.to_string(), joints::laws_in(ctx, id.as_str(), array, m)))
        .filter(|(_, laws)| !laws.is_empty())
        .collect()
}

/// モードごとの姿勢則（書かれているモードだけ。`only` があればそのモードだけ）。
fn mode_law_map(
    ctx: &Context<'_>,
    only: Option<&BTreeSet<String>>,
    m: &mut MissingInputs,
) -> std::collections::BTreeMap<String, sat_astro::attitude::AttitudeLaw> {
    ctx.design
        .modes
        .values()
        .filter(|md| only.is_none_or(|set| set.contains(md.id.as_str())))
        .filter_map(|md| Some((md.id.to_string(), mode_law(ctx, md.id.as_str(), m)?)))
        .collect()
}

/// 電源の解析の周回数（ケース、なければ設定。優先順位は `timeline::series_orbits`）。
fn power_orbits(ctx: &Context<'_>) -> Option<u32> {
    timeline::series_orbits(
        ctx,
        power_key(&["orbits"]),
        ctx.power_settings().and_then(|p| p.orbits),
    )
}

/// 電池を個別に渡す。容量の集約規則は解析が持つ。
fn batteries(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<EnergyBalanceBattery> {
    let cells: Vec<_> = by_role(ctx, Role::Battery).collect();
    if cells.is_empty() {
        m.push(
            Target::any_of_roles(&[Role::Battery], None),
            "No battery part (kind with role = battery)",
        );
        return Vec::new();
    }
    let why = "Battery values";
    let settings = ctx.power_settings();
    // 許容する DoD は要求が持つ（`power.energy_balance` の `dod`。`power.sizing` も同じ基準を読む）。無ければ入力不足
    let dod = m.need(
        ctx.criterion("power.energy_balance", "dod").map(|c| c.si),
        Target::criterion("power.energy_balance/dod"),
        "Allowed DoD (an at_most requirement verified by power.energy_balance / dod)",
    );
    let initial_soc = ctx.setting(
        power_key(&["initial_soc"]),
        settings.and_then(|s| s.initial_soc),
    );

    // 効率と初期 SOC は書かれていなければ None（既定値は解析が持つ）。効率が書かれているのに読めなければ不足入力。
    cells
        .into_iter()
        .filter_map(|cell| {
            let capacity = parts::extensive_qty::<Energy>(ctx, cell, "capacity", why, m);
            let voltage = parts::part_qty::<Voltage>(ctx, cell, "voltage", why, m);
            let mut efficiency = |attr: &str| {
                ctx.scalar_written::<Dimensionless>(cell, attr, why, m)
                    .map(Fraction::new)
            };
            let charge_efficiency = efficiency("charge_efficiency");
            let discharge_efficiency = efficiency("discharge_efficiency");
            Some(EnergyBalanceBattery {
                capacity: capacity?,
                voltage: voltage?,
                charge_efficiency,
                discharge_efficiency,
                initial_soc,
                dod_limit: Fraction::new(dod?),
                max_charge_power: None,
            })
        })
        .collect()
}

/// モードの姿勢則（`analysis.aocs.law.<モード>`）。書かれていなければ None（時系列の姿勢則を使う）。
/// 書かれていても向け先が足りなければ不足入力（`Context::complete_law`）。
fn mode_law(
    ctx: &Context<'_>,
    mode: &str,
    m: &mut MissingInputs,
) -> Option<sat_astro::attitude::AttitudeLaw> {
    let law = ctx.law(mode)?;
    ctx.note(ctx.law_target(mode));
    ctx.complete_law(mode, law, m)
}
