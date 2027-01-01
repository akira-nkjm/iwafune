//! 電源サイジングへの写し替え。最長蝕の計算は解析に渡す。SAP と姿勢則は電力収支と同じものを渡す。
use super::sequence;
use super::{
    attitude_mode, base_mode, batteries, eclipse_load_threshold, max_duration, mode_joint_laws,
    mode_law_map, mode_load_input, power_key, power_orbits, solar_array, used_modes,
};
use crate::parts::by_role;
use crate::quantity::setting_opt;
use crate::{Context, MissingInputs};
use fune_model::builtin::Role;
use fune_model::design::setting_dims as dims;
use sat_analysis::power::sizing::{Sizing, SizingCell, SizingInput, SizingOptions};
use sat_analysis::spec::Analysis;
use sat_units::typed::{ElectricCurrent, Fraction, Qty, Voltage};

/// 軌道・期間・時系列と姿勢則・モード・パネルと電池・電源設定。時系列の逆算に使う最長継続時間・
/// モードの並び・基本のモードは `power.energy_balance` と同じものを渡す。
pub fn sizing(ctx: &Context<'_>) -> Result<SizingInput, MissingInputs> {
    // 公開関数を直接呼ぶ経路でも、存在しないモードを「モード未指定」として通さない（`dispatch` の検査と同じ）
    ctx.require_case_mode()?;
    let mut m = MissingInputs::new();
    let season = match crate::orbit::eclipse_season(ctx) {
        Ok(input) => Some(input),
        Err(missing) => {
            m.extend(missing);
            None
        }
    };
    let main_mode = attitude_mode(ctx, Sizing::ID)?;
    let timeline = crate::timeline::timeline(ctx, main_mode.as_deref(), power_orbits(ctx), &mut m);
    let loads = mode_load_input(ctx, &mut m);
    let array = solar_array(&ctx.with_joint_mode(main_mode.as_deref()), &mut m);
    let batteries = batteries(ctx, &mut m);
    let options = options(ctx, &mut m);
    let cells = cells(ctx, &mut m);
    // 太陽距離は書かなければ、慣例値（地球・月は 1 AU）、それも無い中心天体は期間の最大（最悪の日）を解析が決める（不足にしない）
    let mode = crate::timeline::case_mode_id(ctx);
    let max_durations = ctx
        .ordered_modes()
        .into_iter()
        .filter(|md| mode.as_ref().is_none_or(|id| md.id.as_str() == id))
        .filter_map(|md| Some((md.id.to_string(), max_duration(md, &mut m)?)))
        .collect();
    let mode_timings = ctx
        .ordered_modes()
        .into_iter()
        .filter(|md| mode.as_ref().is_none_or(|id| md.id.as_str() == id))
        .map(|md| (md.id.to_string(), sequence::mode_timing(md, &mut m)))
        .collect();
    let (sequence, sequence_timing) = sequence::active(ctx, &mut m);
    // 設計寿命はミッション期間（`input = "mission_duration"` の要求）。季節の解析の期間も同じ要求から作るので同じ値
    let design_life = season.as_ref().map(|s| s.duration);
    let mode_laws = mode_law_map(ctx, None, &mut m);
    let base_mode = base_mode(ctx);
    let used = used_modes(mode.as_deref(), &sequence, base_mode.as_deref(), &[]);
    let mode_joint_laws = mode_joint_laws(ctx, &array, used.as_ref(), &mut m);
    m.finish(|| {
        Some(SizingInput {
            season: season?,
            design_life,
            timeline: timeline?,
            mode_laws,
            mode_joint_laws,
            loads,
            mode,
            cells,
            array,
            batteries,
            options,
            max_durations,
            mode_timings,
            sequence,
            sequence_timing,
            base_mode,
            eclipse_load_threshold: eclipse_load_threshold(ctx),
        })
    })
}

/// セルの電圧・電流を両方持つパネル（直並列数を出すときだけ使う）。書かれているのに読めない値は不足入力に記録する。
fn cells(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<SizingCell> {
    by_role(ctx, Role::SolarPanel)
        .filter_map(|p| {
            let why = "Solar cell voltage and current";
            let voltage = ctx.scalar_written::<Voltage>(p, "cell_voltage", why, m);
            let current = ctx.scalar_written::<ElectricCurrent>(p, "cell_current", why, m);
            Some(SizingCell {
                panel: p.id.clone(),
                voltage: Qty::from_raw(voltage?),
                current: Qty::from_raw(current?),
            })
        })
        .collect()
}

fn options(ctx: &Context<'_>, m: &mut MissingInputs) -> SizingOptions {
    let power = ctx.power_settings();
    let s = power.and_then(|p| p.sizing.as_ref());
    // 書かれていなければ解析の既定値を使う欄も、読んだものとして記録する
    let key = |k: &str| ctx.note(power_key(&["sizing", k]));
    for k in [
        "sunlit_efficiency",
        "eclipse_efficiency",
        "battery_efficiency",
        "annual_degradation",
        "inherent_degradation",
        "battery_strings",
        "bus_voltage",
        "sun_distance",
    ] {
        key(k);
    }
    let sunlit = s.and_then(|s| s.sunlit_efficiency);
    if sunlit.is_none() {
        ctx.note(power_key(&["conversion_efficiency"]));
    }
    SizingOptions {
        sunlit_efficiency: sunlit
            .or_else(|| power.and_then(|p| p.conversion_efficiency))
            .map(Fraction::new),
        eclipse_efficiency: s.and_then(|s| s.eclipse_efficiency).map(Fraction::new),
        battery_efficiency: s.and_then(|s| s.battery_efficiency).map(Fraction::new),
        annual_degradation: s.and_then(|s| s.annual_degradation),
        inherent_degradation: s.and_then(|s| s.inherent_degradation),
        battery_strings: s.and_then(|s| s.battery_strings),
        bus_voltage: setting_opt(
            &dims::POWER_SIZING_BUS_VOLTAGE,
            &[],
            s.and_then(|s| s.bus_voltage.as_ref()),
            m,
        ),
        sun_distance: setting_opt(
            &dims::POWER_SIZING_SUN_DISTANCE,
            &[],
            s.and_then(|s| s.sun_distance.as_ref()),
            m,
        ),
    }
}
