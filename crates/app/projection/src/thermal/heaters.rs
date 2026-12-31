//! サーモスタット付きのヒータの射影: `setpoint`（`{ min, max }` の範囲）を持つ部品は、平均電力の発熱（`loads`）ではなく
//! `ThermalHeater` として解析に渡す（二重に数えない）。オンの電力は `power` の `on` の状態の値、熱を入れる節点は発熱と同じ規則
//! （`[heat_node]` に書いた節点、無ければ部品の属する節点）。制御則・モードでの有効/無効・判定は sat-analysis が行う（既定値も解析）。

use super::thermal_nodes;
use crate::context::Context;
use crate::missing::MissingInputs;
use crate::parts::state_values_written;
use fune_model::Target;
use fune_model::design::ThermalSettings;
use fune_model::resolve::{ResolvedPart, SiValue};
use fune_model::role::STATE_MAIN;
use sat_analysis::thermal::ThermalHeater;
use sat_units::typed::{Power, Qty, Temperature};

/// 部品がサーモスタット付きのヒータか（`setpoint` が範囲で書かれている）。
pub(super) fn is_thermostat(ctx: &Context<'_>, p: &ResolvedPart) -> bool {
    matches!(ctx.attr(p, "setpoint"), Some(SiValue::Range { .. }))
}

/// 熱を入れる節点の対応（部品 → 節点。`[heat_node]` が節点への所属より優先）。
pub(super) fn heat_nodes<'a>(
    ctx: &'a Context<'_>,
    s: &'a ThermalSettings,
) -> std::collections::BTreeMap<&'a str, String> {
    let nodes = thermal_nodes(ctx, s);
    let mut out: std::collections::BTreeMap<&str, String> = ctx
        .parts()
        .map(|p| p.id.as_str())
        .filter_map(|p| Some((p, nodes.node_of(p)?.to_owned())))
        .collect();
    for (pid, node) in &s.heat_node {
        // 熱容量の無い部品の節点（部品と同じ名前）を指していれば、その部品をまとめた先の節点へ読み替える
        out.insert(pid.as_str(), nodes.resolve(node).to_owned());
    }
    out
}

/// サーモスタットがオンのあいだの 1 台あたりの発熱（`power` の `on` の状態の値。熱になる割合と RF 出力は掛けない）。無い・読めなければ不足入力。
/// 使わない状態だけが読めないときも不足入力にする（同じ理由にして、オンの電力も無いときに 2 件にしない）。
pub(crate) fn on_power(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    m: &mut MissingInputs,
) -> Option<Qty<Power>> {
    let why = "Power of the heater (the thermostat heat is the value of the on state)";
    let power =
        state_values_written::<Power>(ctx, p, "power", why, m).and_then(|v| v.get(STATE_MAIN));
    m.need(power, Target::attr(&p.id, "power"), why)
}

/// サーモスタット付きのヒータ（節点が決まる部品だけ）。オンの電力が無い・設定温度が読めなければ不足入力。
pub fn heaters(
    ctx: &Context<'_>,
    s: &ThermalSettings,
    m: &mut MissingInputs,
) -> Vec<ThermalHeater> {
    let nodes = heat_nodes(ctx, s);
    let mut out = Vec::new();
    for (pid, node) in nodes {
        let Some(p) = ctx.part(pid) else {
            continue;
        };
        // 書かれているのに読めない設定温度は、サーモスタットの無いヒータにせず不足入力にする
        let why = "Heater set point (a range of temperatures)";
        let Some((on_below, off_above)) = ctx.range_written::<Temperature>(p, "setpoint", why, m)
        else {
            continue;
        };
        let Some(power) = on_power(ctx, p, m) else {
            continue;
        };
        out.push(ThermalHeater {
            id: p.id.clone(),
            node,
            on_below,
            off_above,
            power,
            count: p.count_or_one(),
            redundancy: crate::parts::redundancy(p),
            states: p.states.clone(),
        });
    }
    out
}
