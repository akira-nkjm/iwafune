//! 軌道ビューアの、区間に属するマヌーバ。フェーズとマヌーバの関係は、区間の軌道設定が名指す `orbit.maneuver`（遷移の巡航）だけ
//! （マヌーバはフェーズを読まない。`docs/model.md`）。ΔV は推進系の解析 `propulsion.maneuvers` の値で、ここで計算しない。
//! 日付の無いマヌーバは時刻が決まらず印にならないので、区間の一覧に名前と ΔV を挙げるために持つ。どの区間にも属さないものは
//! `undated` が別の一覧にする。

use super::Built;
use crate::dto::OrbitViewManeuver;
use crate::units::quantity_auto;
use fune_model::design::{Design, Maneuver};
use fune_projection::Context;
use fune_projection::malformed::checked;
use fune_projection::orbit_view::TransferMarks;
use sat_analysis::propulsion::Maneuvers;
use sat_units::typed::{NamedKind, Velocity};
use std::collections::BTreeMap;

/// マヌーバの ID → ΔV [m/s]。名前を挙げるマヌーバ（区間が名指すもの・日付の無いもの）が無ければ解析を回さない。入力が足りない・解析が通らなければ空
/// （ΔV の欄が `None` になるだけで、ビューア全体は落とさない）。
pub(super) fn delta_v_by_id(
    ctx: &Context<'_>,
    built: &[Built],
    undated: &[&Maneuver],
) -> BTreeMap<String, f64> {
    if undated.is_empty() && built.iter().all(|b| b.leg.maneuver.is_none()) {
        return BTreeMap::new();
    }
    let Ok(input) = checked(ctx, fune_projection::propulsion::sequence) else {
        return BTreeMap::new();
    };
    match sat_analysis::catalog::run_typed::<Maneuvers>(&input) {
        Ok(out) => out
            .maneuvers
            .into_iter()
            .map(|m| (m.id, m.delta_v.value()))
            .collect(),
        Err(_) => BTreeMap::new(),
    }
}

/// 区間に属するマヌーバ（区間の軌道設定が名指すもの。設計に無い ID は出さない）。
pub(super) fn of_phase(
    design: &Design,
    b: &Built,
    delta_v: &BTreeMap<String, f64>,
) -> Vec<OrbitViewManeuver> {
    let Some(id) = b.leg.maneuver.as_deref() else {
        return Vec::new();
    };
    let Some(m) = design.maneuvers.get(id) else {
        return Vec::new();
    };
    vec![view(m, id, delta_v)]
}

/// 日付が無く（または読めず）印にならないマヌーバのうち、どの区間にも挙げないもの（実行の順）。
pub(super) fn undated<'a>(
    design: &'a Design,
    built: &[Built],
    marks: &[TransferMarks],
) -> Vec<&'a Maneuver> {
    design
        .ordered_maneuvers()
        .into_iter()
        .filter(|m| marks.iter().all(|k| k.maneuver != m.id.as_str()))
        .filter(|m| {
            built
                .iter()
                .all(|b| b.leg.maneuver.as_deref() != Some(m.id.as_str()))
        })
        .collect()
}

/// マヌーバ 1 つの表示（名前と ΔV）。
pub(super) fn view(m: &Maneuver, id: &str, delta_v: &BTreeMap<String, f64>) -> OrbitViewManeuver {
    OrbitViewManeuver {
        id: id.to_owned(),
        name: fune_model::display_name::name_or_id(m.label.as_deref(), id),
        delta_v: delta_v.get(id).map(|v| quantity_auto(*v, Velocity::name())),
    }
}
