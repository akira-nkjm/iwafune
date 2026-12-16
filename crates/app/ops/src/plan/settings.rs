//! 設定の書き込み（`SetSetting`: `conditions/`・`analysis/`・`budget/` の値）の解釈。パスの読み方は `fune_model::path`、
//! 書く場所は `fune_store::layout::setting_location`。書く前に、移した設定・局の実在・要求の判定のキーが名指す熱の節点の削除を確かめる。

use super::removal::{Removal, refuse};
use crate::error::OpError;
use fune_model::Design;
use fune_model::path::{self, ParamPath, SettingPath, SettingScope};
use fune_model::value::SettingValue;
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::entities;

pub(super) fn set_setting(
    edits: &mut Edits,
    design: &Design,
    text: &str,
    value: Option<&SettingValue>,
) -> Result<(), OpError> {
    let ParamPath::Setting(setting) =
        path::parse(text).map_err(|e| OpError::invalid(e.to_string()))?
    else {
        return Err(OpError::invalid(format!(
            "`{text}` is not a setting path (it must start with conditions. / analysis. / budget.)"
        )));
    };
    if value.is_some()
        && let Some(moved) = fune_model::design::MovedSetting::of(&setting)
    {
        return Err(OpError::invalid(moved.refusal(&setting)));
    }
    require_station_for_setting(design, &setting)?;
    refuse_removing_checked_thermal_node(design, &setting, value)?;
    refuse_removing_checked_link(design, &setting, value)?;
    let (file, keys) = layout::setting_location(&setting)?;
    Ok(entities::set_setting(edits, &file, &keys, value)?)
}

/// `conditions.ground.<局>.…` の書き込みは、局が既にあるときだけ（局は `CreateGroundStation` だけが作る。ID の検査を通らない
/// ファイルができるのを防ぐ）。
fn require_station_for_setting(design: &Design, setting: &SettingPath) -> Result<(), OpError> {
    let s = &setting.segments;
    if setting.scope != SettingScope::Conditions || s.first().map(String::as_str) != Some("ground")
    {
        return Ok(());
    }
    match s.get(1) {
        Some(id) if !design.conditions.ground.contains_key(id) => Err(OpError::invalid(format!(
            "Ground station `{id}` does not exist. Create it first with `fune ground add {id}`"
        ))),
        _ => Ok(()),
    }
}

/// `analysis.thermal.nodes` の書き込みが、節点を消すことになるなら、その節点を温度範囲の判定のキーで名指している
/// 要求がないか見る（節点は設定のキーで、名前を変える Op は無い。消すとキーの指す先が無くなり、要求の限度が温度の
/// 解析に届かなくなる。拒否の文は削除の方針の表 `removal`）。消すことになるのは次の 2 つ。
/// - 値が無い書き込み（節点の指定が無い（`nodes` ごと消す）ときはすべての節点）。
/// - 部品を並べて節点をまとめる書き込み（それまで部品ごとの暗黙の節点だった部品が、まとめた節点に入って節点でなくなる）。
fn refuse_removing_checked_thermal_node(
    design: &Design,
    setting: &SettingPath,
    value: Option<&SettingValue>,
) -> Result<(), OpError> {
    let s = &setting.segments;
    let names_nodes = setting.scope == SettingScope::Analysis
        && s.first().map(String::as_str) == Some("thermal")
        && s.get(1).map(String::as_str) == Some("nodes");
    if !names_nodes {
        return Ok(());
    }
    let nodes: Vec<String> = match (value, s.get(2)) {
        (None, Some(name)) => vec![name.clone()],
        (None, None) => design
            .analysis
            .thermal
            .iter()
            .flat_map(|t| t.nodes.keys().cloned())
            .collect(),
        (Some(SettingValue::List(members)), Some(name)) if s.len() == 3 => {
            nodes_lost_by_writing(design, name, members)
        }
        _ => Vec::new(),
    };
    for node in nodes {
        refuse(design, Removal::ThermalNode, &node)?;
    }
    Ok(())
}

/// 節点 `name` を `members` の部品でまとめて書いたとき、実効の節点の集合から無くなる節点（部品ごとの暗黙の節点が
/// まとめた節点に吸われる。対応の決め方は `ThermalSettings::node_map` だけ）。
fn nodes_lost_by_writing(design: &Design, name: &str, members: &[String]) -> Vec<String> {
    let parts = || design.parts.keys().map(|k| k.as_str());
    let before = design.analysis.thermal.clone().unwrap_or_default();
    let mut after = before.clone();
    after.nodes.insert(name.to_owned(), members.to_vec());
    let kept = after.node_map(parts());
    before
        .node_map(parts())
        .iter()
        .map(|(node, _)| node)
        .filter(|node| !kept.contains(node))
        .map(str::to_owned)
        .collect()
}

/// `analysis.comm.link.<回線>`（`link` ごとなら全部）を消す設定の書き込みなら、その回線を判定のキーで名指している
/// 要求がないか見る（`link rm` と同じ拒否。回線の中の 1 つのキーを消すのは回線を消さないので見ない）。
fn refuse_removing_checked_link(
    design: &Design,
    setting: &SettingPath,
    value: Option<&SettingValue>,
) -> Result<(), OpError> {
    let s = &setting.segments;
    let names_links = setting.scope == SettingScope::Analysis
        && s.first().map(String::as_str) == Some("comm")
        && s.get(1).map(String::as_str) == Some("link");
    if value.is_some() || !names_links || s.len() > 3 {
        return Ok(());
    }
    let links: Vec<String> = match s.get(2) {
        Some(id) => vec![id.clone()],
        None => design
            .analysis
            .comm
            .iter()
            .flat_map(|c| c.links.keys().cloned())
            .collect(),
    };
    for link in links {
        refuse(design, Removal::Link, &link)?;
    }
    Ok(())
}
