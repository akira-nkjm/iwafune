//! 参照元 1 つの書き換え（参照が書かれている場所の種類ごと）: 表のキー・ポート・取付先（`rename_key_at`）、解析の設定・ケース・
//! フェーズ（`rename_setting_at`）、部品とハーネスの値（`rename_value_at`）。どの参照元かは model の索引（`RefSite`）が決める。
//! 振り分けは親（`rename_at`）、レコードの参照（`records`）・定義（`defs`）・図（`views`）はそれぞれのモジュール。

use super::thermal;
use super::{Edits, Moved, owner, part_file, rename_in, replace_in, set_in, set_top};
use crate::error::StoreError;
use crate::layout;
use crate::write::doc::{replace_in_array, set, string, table_opt};
use crate::write::part::{rename_mount_target, set_port};
use fune_model::Design;
use fune_model::design::refs::TANK_ATTR;
use fune_model::design::{AnalysisSystem, RefSite};
use fune_model::value::Value;
use toml_edit::Item;

/// 表のキー・ポートの参照・取付先に書かれた部品とグループの ID（モード・ネット・ハーネス・部品・配分・図・fune.toml）。
pub(super) fn rename_key_at(
    edits: &mut Edits,
    design: &Design,
    site: &RefSite,
    (from, to): (&str, &str),
    moved: Option<&Moved>,
) -> Result<(), StoreError> {
    match site {
        RefSite::ModeRow { mode } => {
            rename_in(edits, &layout::mode_file(mode), &["states"], from, to)?;
            rename_in(edits, &layout::mode_file(mode), &["eclipse"], from, to)
        }
        RefSite::ConfigurationPose { configuration } => rename_in(
            edits,
            &layout::configuration_file(configuration),
            &["pose"],
            from,
            to,
        ),
        RefSite::ModeJoint { mode } => {
            rename_in(edits, &layout::mode_file(mode), &["joint"], from, to)
        }
        RefSite::ConfigurationJoint { configuration } => rename_in(
            edits,
            &layout::configuration_file(configuration),
            &["joint"],
            from,
            to,
        ),
        RefSite::NetPort { net, end, port } => set_top(
            edits,
            &layout::net_file(net),
            end.as_str(),
            &owner(port, to),
        ),
        RefSite::HarnessPort { harness, end, port } => set_top(
            edits,
            &layout::harness_file(harness),
            end.as_str(),
            &owner(port, to),
        ),
        RefSite::MountOn { part } => {
            let file = part_file(design, part)?;
            let file = moved.map_or_else(|| file.clone(), |m| m.after(file.clone()));
            rename_mount_target(edits, &file, to)
        }
        RefSite::Allocation { kind } => rename_in(
            edits,
            layout::ALLOCATION_FILE,
            &[kind.as_str(), "alloc"],
            from,
            to,
        ),
        RefSite::ViewNode { view } => {
            rename_in(edits, &layout::view_file(view), &["nodes"], from, to)
        }
        _ => Ok(()),
    }
}

/// 解析の設定（`analysis/<系>.toml`）・ケース・フェーズに書かれた部品・モード・地上局・フェーズの ID。
pub(super) fn rename_setting_at(
    edits: &mut Edits,
    site: &RefSite,
    (from, to): (&str, &str),
) -> Result<(), StoreError> {
    let power = || layout::analysis_file(AnalysisSystem::Power);
    let thermal = || layout::analysis_file(AnalysisSystem::Thermal);
    match site {
        RefSite::CommLink { link } => set_in(
            edits,
            &layout::analysis_file(AnalysisSystem::Comm),
            &["link", link],
            "part",
            to,
        ),
        RefSite::CommLinkAntenna { link } => set_in(
            edits,
            &layout::analysis_file(AnalysisSystem::Comm),
            &["link", link],
            "antenna",
            to,
        ),
        RefSite::ThermalNode { node } => edits.edit(&thermal(), |doc| {
            if let Some(item) = table_opt(doc, &["nodes"]).and_then(|t| t.get_mut(node)) {
                replace_in_array(item, from, to);
            }
            Ok(())
        }),
        RefSite::ThermalSurface => rename_in(edits, &thermal(), &["surface"], from, to),
        RefSite::ThermalHeatNode => rename_in(edits, &thermal(), &["heat_node"], from, to),
        RefSite::ThermalSubdivide => rename_in(edits, &thermal(), &["subdivide"], from, to),
        RefSite::ThermalNodeName => thermal::rename_node_name(edits, from, to),
        RefSite::CaseMode { case } => set_top(edits, &layout::case_file(case), "mode", to),
        RefSite::CasePhase { case } => set_top(edits, &layout::case_file(case), "phase", to),
        RefSite::PhaseConfiguration { phase } => {
            set_top(edits, &layout::phase_file(phase), "configuration", to)
        }
        RefSite::LaunchConfiguration => set_top(edits, &layout::launch_file(), "configuration", to),
        RefSite::PhaseMode { phase } => {
            replace_in(edits, &layout::phase_file(phase), "modes", from, to)
        }
        RefSite::PhaseLaw { phase } => {
            rename_in(edits, &layout::phase_file(phase), &["law"], from, to)
        }
        RefSite::PowerModeShare => rename_in(edits, &power(), &["mode_share"], from, to),
        RefSite::PowerSequence { index } => edits.edit(&power(), |doc| {
            let segment = doc
                .get_mut("sequence")
                .and_then(Item::as_array_of_tables_mut)
                .and_then(|a| a.get_mut(*index));
            if let Some(t) = segment {
                set(t, "mode", string(to));
            }
            Ok(())
        }),
        RefSite::PowerNamedSequence { sequence, index } => edits.edit(&power(), |doc| {
            let segment = table_opt(doc, &["sequences", sequence])
                .and_then(|t| t.get_mut("segments"))
                .and_then(Item::as_array_of_tables_mut)
                .and_then(|a| a.get_mut(*index));
            if let Some(t) = segment {
                set(t, "mode", string(to));
            }
            Ok(())
        }),
        RefSite::PowerBaseMode => set_top(edits, &power(), "base_mode", to),
        RefSite::AttitudeLaw => rename_in(
            edits,
            &layout::analysis_file(AnalysisSystem::Aocs),
            &["law"],
            from,
            to,
        ),
        RefSite::ThermalCaseMode { case } => set_in(edits, &thermal(), &["case", case], "mode", to),
        RefSite::CommStation => replace_in(
            edits,
            &layout::analysis_file(AnalysisSystem::Comm),
            "stations",
            from,
            to,
        ),
        _ => Ok(()),
    }
}

/// 部品とハーネスの値に書かれたネット・カタログ品の参照（ポートの `net`・`nets`・`catalog`・`candidates`・`wire`）。
/// `moved` は部品の名前の変更で移るファイルとディレクトリ（移った後のファイルに書く）。
pub(super) fn rename_value_at(
    edits: &mut Edits,
    design: &Design,
    site: &RefSite,
    (from, to): (&str, &str),
    moved: Option<&Moved>,
) -> Result<(), StoreError> {
    match site {
        RefSite::PortNet { part, port } => {
            set_port(edits, &part_file(design, part)?, port, Some(to))
        }
        RefSite::HarnessNet { harness } => {
            replace_in(edits, &layout::harness_file(harness), "nets", from, to)
        }
        RefSite::PartCatalog { part } => set_top(edits, &part_file(design, part)?, "catalog", to),
        RefSite::PartCandidate { part } => {
            replace_in(edits, &part_file(design, part)?, "candidates", from, to)
        }
        RefSite::HarnessWire { harness } => {
            set_top(edits, &layout::harness_file(harness), "wire", to)
        }
        RefSite::LaunchSelection { which } => {
            set_top(edits, &layout::launch_file(), which.as_str(), to)
        }
        RefSite::ManeuverThruster { maneuver } => {
            set_top(edits, &layout::maneuver_file(maneuver), "thruster", to)
        }
        RefSite::PartTank { part } => rename_part_attr(edits, design, part, TANK_ATTR, to, moved),
        RefSite::PartAttr { part, attr } => rename_part_attr(edits, design, part, attr, to, moved),
        RefSite::ManeuverMode { maneuver } => set_in(
            edits,
            &layout::maneuver_file(maneuver),
            &["constraints"],
            "mode",
            to,
        ),
        _ => Ok(()),
    }
}

/// 部品の属性の値（部品の ID）を `to` に替える。値の行（`tank = "X"`）でも見出しの表（`[attr.tank]`）でも、
/// 出典を残して値だけ替える（属性の書き手に任せる）。
fn rename_part_attr(
    edits: &mut Edits,
    design: &Design,
    part: &str,
    attr: &str,
    to: &str,
    moved: Option<&Moved>,
) -> Result<(), StoreError> {
    let Some(mut authored) = design
        .parts
        .get(part)
        .and_then(|p| p.attr.get(attr))
        .cloned()
    else {
        return Ok(());
    };
    authored.value = Value::Text(to.to_owned());
    // 部品の名前の変更でファイルが移るときは、移った後のファイルに書く
    let file = part_file(design, part)?;
    let file = moved.map_or_else(|| file.clone(), |m| m.after(file.clone()));
    crate::write::part::set_attr(edits, &file, attr, &authored)
}
