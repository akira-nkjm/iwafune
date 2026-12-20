//! 電源の解析（`power.mode_load`・`power.orbit_generation`・`power.energy_balance`・`power.sizing`）の KPI の値
//! （`kpi_table!` から引く）。電力のモードの選び方はバジェットと同じ `budget::budget_mode`。

use super::{Ctx, Measured, largest, one, smallest};
use sat_analysis::power;
use sat_units::typed::{Fraction, Qty};

pub(super) fn mode_load(o: &power::ModeLoadOutput, ctx: Ctx<'_>) -> Option<Measured> {
    one(crate::budget::budget_mode(o, ctx.case_mode)?.total_with_growth)
}
pub(super) fn orbit_generation(o: &power::OrbitGenerationOutput, _: Ctx<'_>) -> Option<Measured> {
    one(o.orbit_average)
}
pub(super) fn sunlit_fraction(o: &power::OrbitGenerationOutput, _: Ctx<'_>) -> Option<Measured> {
    one(o.sunlit_fraction)
}
/// 1 ケースの判定に使った運用での電力収支の結果: 最長継続時間で評価したケースはその値、ほかは連続の値。
/// 最長継続時間の窓を評価できなかったケースは None（連続の値は判定の運用ではないので、代わりに使わない）。
fn judged_case(
    c: &power::energy_balance::EnergyBalanceCaseResult,
) -> Option<(Qty<sat_units::typed::Power>, Fraction)> {
    if c.duration_unavailable.is_some() {
        return None;
    }
    Some(match &c.by_max_duration {
        Some(d) => (d.orbit_average_balance, d.max_dod_from_start),
        None => (c.orbit_average_balance, c.max_dod),
    })
}

/// 判定に使った運用での電力収支の結果（`judged_case`）。並びがあれば並びも入れる。
fn judged_balances(
    o: &power::EnergyBalanceOutput,
) -> impl Iterator<Item = (Qty<sat_units::typed::Power>, Fraction)> + '_ {
    let cases = o.cases.iter().filter_map(judged_case);
    let sequence = o
        .sequence
        .iter()
        .map(|s| (s.balance.orbit_average_balance, s.balance.max_dod));
    cases.chain(sequence)
}
pub(super) fn orbit_balance(o: &power::EnergyBalanceOutput, _: Ctx<'_>) -> Option<Measured> {
    smallest(judged_balances(o).map(|(b, _)| b))
}
pub(super) fn max_dod(o: &power::EnergyBalanceOutput, _: Ctx<'_>) -> Option<Measured> {
    largest(judged_balances(o).map(|(_, d)| d))
}
pub(super) fn sap_margin(o: &power::SizingOutput, _: Ctx<'_>) -> Option<Measured> {
    one(o.sap_margin?)
}
pub(super) fn battery_margin(o: &power::SizingOutput, _: Ctx<'_>) -> Option<Measured> {
    one(o.battery_margin?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(unavailable: bool) -> power::energy_balance::EnergyBalanceCaseResult {
        serde_json::from_value(serde_json::json!({
            "id":"burst","label":"Burst","load_sunlit":30,"load_eclipse":15,
            "orbit_average_generation":30,"sunlit_average_generation":60,
            "sunlit_average_charge":20,"sunlit_average_discharge":0,"sunlit_average_shunt":10,
            "orbit_average_load":22.5,"orbit_average_balance":7.5,
            "energy_margin_per_orbit":750,"energy_margin_over_span":null,
            "min_soc":0.8,"max_dod":0.2,"max_eclipse_dod":0.2,"final_soc":1,
            "peak_charge_power":20,"peak_discharge_power":15,"peak_discharge_current":1.5,
            "orbits":[],"series":{"t":[],"channels":[]},"checks":[],
            "duration_unavailable": if unavailable { serde_json::json!("No window fits") } else { serde_json::Value::Null },
        }))
        .unwrap()
    }

    /// 最長継続時間の窓を評価できないケースは、連続の値で KPI を代用しない。
    #[test]
    fn a_case_without_a_duration_assessment_does_not_report_continuous_figures() {
        assert!(judged_case(&case(false)).is_some());
        assert!(judged_case(&case(true)).is_none());
    }
}
