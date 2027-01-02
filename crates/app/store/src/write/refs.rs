//! 名前の変更・削除に伴う参照の書き換え。**どこがその ID を参照しているかは model の索引（`Design::references`・
//! [`RefSite`]）が決め、ここは参照元のファイル（`layout`）とキーを書き換えるだけ。**

use super::Edits;
use super::acknowledged;
use super::doc::{rename_inline_key, rename_key, replace_in_array, set, string, table_opt};
use crate::error::StoreError;
use crate::layout;
use fune_model::Design;
use fune_model::design::{AnalysisSystem, RefSite, Referent};
use fune_model::path::PortRef;
use toml_edit::{Item, Value};

mod defs;
mod forget;
mod records;
mod sites;
mod thermal;
mod tools;
mod views;

pub use defs::{rename_attribute, rename_kind};
pub use forget::{forget_joint, forget_net, forget_part};
pub use records::{
    rename_case, rename_harness, rename_link, rename_maneuver, rename_net, rename_source,
};

/// 部品の名前の変更で移ったファイル（部品のファイルと、組立品のディレクトリごと移した子部品のファイル）。
struct Moved {
    file: (String, String),
    dir: (String, String),
}

impl Moved {
    /// 移る前のファイルのパス → 移った先。
    fn after(&self, file: String) -> String {
        if file == self.file.0 {
            return self.file.1.clone();
        }
        match file.strip_prefix(&self.dir.0) {
            Some(rest) => format!("{}{rest}", self.dir.1),
            None => file,
        }
    }
}

/// 部品の名前を変える（ファイルと組立品のディレクトリの移動・参照の書き換え）。
pub fn rename_part(
    edits: &mut Edits,
    design: &Design,
    from: &str,
    to: &str,
) -> Result<(), StoreError> {
    let old_file = part_file(design, from)?;
    let dir = old_file
        .trim_end_matches(&format!("{from}.toml"))
        .to_string();
    let new_file = format!("{dir}{to}.toml");
    edits.rename(&old_file, &new_file)?;
    edits.rename_dir(&format!("{dir}{from}"), &format!("{dir}{to}"))?;
    let moved = Moved {
        file: (old_file, new_file),
        dir: (format!("{dir}{from}/"), format!("{dir}{to}/")),
    };
    rename_sites(edits, design, Referent::Part(from), to, Some(&moved))
}

/// グループの名前を変える。`parts/` の下のディレクトリを移し、参照（配分のキー・
/// 図の配置のキー）を書き換える。部品はディレクトリごと移るので、中の部品の参照は変わらない。
pub fn rename_group(
    edits: &mut Edits,
    design: &Design,
    from: &str,
    to: &str,
) -> Result<(), StoreError> {
    let node = design
        .node(from)
        .ok_or_else(|| StoreError::Missing { path: from.into() })?;
    let dirs = layout::dirs_for_parent(design, Some(&node));
    let parent: String = dirs[..dirs.len().saturating_sub(1)]
        .iter()
        .map(|d| format!("{d}/"))
        .collect();
    edits.rename_dir(
        &format!("{}/{parent}{from}", layout::PARTS_DIR),
        &format!("{}/{parent}{to}", layout::PARTS_DIR),
    )?;
    rename_sites(edits, design, Referent::Group(from), to, None)
}

/// モードの名前を変える（ファイルの移動・ケースと解析の設定の参照の書き換え）。
pub fn rename_mode(
    edits: &mut Edits,
    design: &Design,
    from: &str,
    to: &str,
) -> Result<(), StoreError> {
    edits.rename(&layout::mode_file(from), &layout::mode_file(to))?;
    rename_sites(edits, design, Referent::Mode(from), to, None)
}

/// フェーズの名前を変える（ファイルの移動とケースの `phase` の書き換え）。
pub fn rename_phase(
    edits: &mut Edits,
    design: &Design,
    from: &str,
    to: &str,
) -> Result<(), StoreError> {
    edits.rename(&layout::phase_file(from), &layout::phase_file(to))?;
    rename_sites(edits, design, Referent::Phase(from), to, None)
}

/// 形態の名前を変える（ファイルの移動。形態を指す参照元は今は無いが、索引を引いて書き換える）。
pub fn rename_configuration(
    edits: &mut Edits,
    design: &Design,
    from: &str,
    to: &str,
) -> Result<(), StoreError> {
    edits.rename(
        &layout::configuration_file(from),
        &layout::configuration_file(to),
    )?;
    rename_sites(edits, design, Referent::Configuration(from), to, None)
}

/// カタログ品の名前を変える（ファイルの移動と、部品の `catalog`・`candidates`、ハーネスの `wire` の書き換え）。
pub fn rename_catalog(
    edits: &mut Edits,
    design: &Design,
    (from, from_file): (&str, &str),
    (to, to_file): (&str, &str),
) -> Result<(), StoreError> {
    edits.rename(from_file, to_file)?;
    rename_sites(edits, design, Referent::Catalog(from), to, None)
}

/// 地上局の名前を変える（ファイルの移動と、通信の解析の `stations` の書き換え）。
pub fn rename_station(
    edits: &mut Edits,
    design: &Design,
    from: &str,
    to: &str,
) -> Result<(), StoreError> {
    edits.rename(&layout::ground_file(from), &layout::ground_file(to))?;
    rename_sites(edits, design, Referent::Station(from), to, None)
}

/// `referent` の参照元をすべて `to` に書き換える。
fn rename_sites(
    edits: &mut Edits,
    design: &Design,
    referent: Referent,
    to: &str,
    moved: Option<&Moved>,
) -> Result<(), StoreError> {
    let from = match referent {
        Referent::Part(id)
        | Referent::Group(id)
        | Referent::Mode(id)
        | Referent::Phase(id)
        | Referent::Configuration(id)
        | Referent::Net(id)
        | Referent::Catalog(id)
        | Referent::CatalogSource(id)
        | Referent::Station(id)
        | Referent::Kind(id)
        | Referent::Attribute(id)
        | Referent::Harness(id)
        | Referent::Case(id)
        | Referent::Source(id)
        | Referent::Maneuver(id)
        | Referent::Link(id)
        | Referent::ThermalNode(id) => id,
    };
    for site in design.references(referent) {
        rename_at(edits, design, referent, &site, (from, to), moved)?;
    }
    Ok(())
}

/// 参照元 1 つを書き換える（参照元の置き場所で分ける。`referent` は、線のキーと追加の解析の入力のパスで、どの種類の名前を書き換えるかの区別に使う）。
fn rename_at(
    edits: &mut Edits,
    design: &Design,
    referent: Referent,
    site: &RefSite,
    names: (&str, &str),
    moved: Option<&Moved>,
) -> Result<(), StoreError> {
    match site {
        RefSite::ModeRow { .. }
        | RefSite::ConfigurationPose { .. }
        | RefSite::ModeJoint { .. }
        | RefSite::ConfigurationJoint { .. }
        | RefSite::NetPort { .. }
        | RefSite::HarnessPort { .. }
        | RefSite::MountOn { .. }
        | RefSite::Allocation { .. }
        | RefSite::ViewNode { .. } => sites::rename_key_at(edits, design, site, names, moved),
        RefSite::ViewEdge { view, key } => views::rename_edge(edits, view, key, referent, names),
        RefSite::CommLink { .. }
        | RefSite::CommLinkAntenna { .. }
        | RefSite::ThermalNode { .. }
        | RefSite::ThermalSurface
        | RefSite::ThermalHeatNode
        | RefSite::ThermalSubdivide
        | RefSite::ThermalNodeName
        | RefSite::CaseMode { .. }
        | RefSite::CasePhase { .. }
        | RefSite::PhaseConfiguration { .. }
        | RefSite::LaunchConfiguration
        | RefSite::PhaseMode { .. }
        | RefSite::PhaseLaw { .. }
        | RefSite::PowerModeShare
        | RefSite::PowerSequence { .. }
        | RefSite::PowerNamedSequence { .. }
        | RefSite::PowerBaseMode
        | RefSite::AttitudeLaw
        | RefSite::CommStation
        | RefSite::ThermalCaseMode { .. } => sites::rename_setting_at(edits, site, names),
        RefSite::PortNet { .. }
        | RefSite::HarnessNet { .. }
        | RefSite::PartCatalog { .. }
        | RefSite::PartCandidate { .. }
        | RefSite::HarnessWire { .. }
        | RefSite::LaunchSelection { .. }
        | RefSite::ManeuverThruster { .. }
        | RefSite::PartTank { .. }
        | RefSite::PartAttr { .. }
        | RefSite::ManeuverMode { .. } => sites::rename_value_at(edits, design, site, names, moved),
        RefSite::PartKind { .. }
        | RefSite::CatalogKind { .. }
        | RefSite::KindExtends { .. }
        | RefSite::KindAttribute { .. }
        | RefSite::PartAttribute { .. }
        | RefSite::CatalogAttribute { .. }
        | RefSite::AttributeFovAxis { .. } => defs::rename_def_at(edits, design, site, names),
        RefSite::CommonDefaultCase
        | RefSite::RequirementCase { .. }
        | RefSite::PartValueSource { .. }
        | RefSite::CatalogValueSource { .. }
        | RefSite::CatalogItemSource { .. }
        | RefSite::CatalogItemDatasheet { .. }
        | RefSite::RequirementSource { .. }
        | RefSite::ManeuverAfter { .. }
        | RefSite::OrbitManeuver
        | RefSite::PhaseOrbitManeuver { .. }
        | RefSite::CommDataDownlink
        | RefSite::RequirementCheck { .. } => records::rename_record_at(edits, design, site, names),
        RefSite::ToolInput { tool, input } => {
            tools::rename_input(edits, design, (tool, input), referent, names.1)
        }
        RefSite::AcknowledgedPart { index } => acknowledged::rename_part(
            edits,
            &layout::analysis_file(AnalysisSystem::Structure),
            *index,
            names,
        ),
        RefSite::AcknowledgedConfiguration { index } => acknowledged::rename_configuration(
            edits,
            &layout::analysis_file(AnalysisSystem::Structure),
            *index,
            names,
        ),
    }
}

/// 部品のファイル（無ければ誤り）。
fn part_file(design: &Design, id: &str) -> Result<String, StoreError> {
    layout::part_file(design, id).ok_or_else(|| StoreError::Missing { path: id.into() })
}

/// 部品 `to` に替えたポートの参照の書き方（`Display`）。
fn owner(port: &PortRef, to: &str) -> String {
    PortRef::new(to, port.port.as_str()).to_string()
}

/// 見出しの文字列のキーを書く。
fn set_top(edits: &mut Edits, file: &str, key: &str, value: &str) -> Result<(), StoreError> {
    edits.edit(file, |doc| {
        set(doc.as_table_mut(), key, string(value));
        Ok(())
    })
}

/// 表 `table` の文字列のキーを書く（表が無ければ何もしない）。
fn set_in(
    edits: &mut Edits,
    file: &str,
    table: &[&str],
    key: &str,
    value: &str,
) -> Result<(), StoreError> {
    edits.edit(file, |doc| {
        if let Some(t) = table_opt(doc, table) {
            set(t, key, string(value));
        }
        Ok(())
    })
}

/// 表 `table` のキーの名前を変える（手で書かれたインライン表も、書き方を保って変える）。
fn rename_in(
    edits: &mut Edits,
    file: &str,
    table: &[&str],
    from: &str,
    to: &str,
) -> Result<(), StoreError> {
    edits.edit(file, |doc| {
        let Some((last, parents)) = table.split_last() else {
            return Ok(());
        };
        match table_opt(doc, parents).and_then(|t| t.get_mut(last)) {
            Some(Item::Table(t)) => rename_key(t, from, to),
            Some(Item::Value(Value::InlineTable(t))) => rename_inline_key(t, from, to),
            _ => return Ok(()),
        }
        .map_err(|m| StoreError::edit(file, m))?;
        Ok(())
    })
}

/// 見出しの文字列の配列 `key` の要素を置き換える。
fn replace_in(
    edits: &mut Edits,
    file: &str,
    key: &str,
    from: &str,
    to: &str,
) -> Result<(), StoreError> {
    edits.edit(file, |doc| {
        if let Some(item) = doc.get_mut(key) {
            replace_in_array(item, from, to);
        }
        Ok(())
    })
}
