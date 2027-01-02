//! 部品とネットの削除に伴う書き換え。**どの参照元をどうするかは [`RefSite`] ごとに 1 か所で決める**
//! （`forget_site` の `match` は網羅で、参照元を足すと、ここで扱いを決めるまでビルドが通らない）。
//!
//! - 消す: モードの行・形態の姿勢の行・関節の則の上書き・配分・ポートの `net`・ハーネスの `nets`、そして図の配置
//!   （`[nodes]` のノードと、その部品やネットを通る `[edge]` の線。配置は導出した見た目だけなので、黙って刈り込む。
//!   削除の計画の `removed` に載るので、プレビューにも出る）。
//! - 残す: ほかの参照（ネットの端・取付・解析の設定・要求など）。参照先が無くなれば検査の誤りになり、削除の計画が拒まれる
//!   （拒む方針は fune-ops の `plan/removal.rs`）。

use super::views::{prune_edge, prune_node};
use super::{Edits, part_file};
use crate::error::StoreError;
use crate::layout;
use crate::write::doc::{drop_if_empty, table_opt};
use crate::write::entities::set_mode_row;
use crate::write::joint::set_joint_override;
use fune_model::Design;
use fune_model::design::{RefSite, Referent};
use toml_edit::Item;

/// 部品の削除に伴い、モードの行・形態の姿勢の行・関節の則の上書き・配分・図の配置（ノードと線）を消す。
pub fn forget_part(edits: &mut Edits, design: &Design, id: &str) -> Result<(), StoreError> {
    forget_sites(edits, design, Referent::Part(id), id)
}

/// ネットの削除に伴い、部品のポート・ハーネス・図の配置（ノードと線）から外す。
pub fn forget_net(edits: &mut Edits, design: &Design, net: &str) -> Result<(), StoreError> {
    forget_sites(edits, design, Referent::Net(net), net)
}

/// 部品の関節を外すのに伴い、その部品の則の上書き（形態とモードの `[joint.<部品>]`）を消す。
pub fn forget_joint(edits: &mut Edits, design: &Design, id: &str) -> Result<(), StoreError> {
    for site in design.joint_override_refs(id) {
        forget_site(edits, design, &site, id)?;
    }
    Ok(())
}

fn forget_sites(
    edits: &mut Edits,
    design: &Design,
    referent: Referent,
    id: &str,
) -> Result<(), StoreError> {
    for site in design.references(referent) {
        forget_site(edits, design, &site, id)?;
    }
    Ok(())
}

fn forget_site(
    edits: &mut Edits,
    design: &Design,
    site: &RefSite,
    id: &str,
) -> Result<(), StoreError> {
    match site {
        RefSite::ModeRow { mode } => {
            set_mode_row(edits, &layout::mode_file(mode), id, false, None)?;
            set_mode_row(edits, &layout::mode_file(mode), id, true, None)
        }
        RefSite::ConfigurationPose { configuration } => {
            edits.edit(&layout::configuration_file(configuration), |doc| {
                if let Some(t) = table_opt(doc, &["pose"]) {
                    t.remove(id);
                }
                drop_if_empty(doc, &["pose"]);
                Ok(())
            })
        }
        RefSite::ModeJoint { mode } => {
            set_joint_override(edits, &layout::mode_file(mode), id, None)
        }
        RefSite::ConfigurationJoint { configuration } => {
            set_joint_override(edits, &layout::configuration_file(configuration), id, None)
        }
        RefSite::Allocation { kind } => edits.edit(layout::ALLOCATION_FILE, |doc| {
            if let Some(t) = table_opt(doc, &[kind.as_str(), "alloc"]) {
                t.remove(id);
            }
            Ok(())
        }),
        RefSite::PortNet { part, port } => {
            crate::write::part::set_port(edits, &part_file(design, part)?, port, None)
        }
        RefSite::HarnessNet { harness } => edits.edit(&layout::harness_file(harness), |doc| {
            if let Some(array) = doc.get_mut("nets").and_then(Item::as_array_mut) {
                array.retain(|v| v.as_str() != Some(id));
            }
            Ok(())
        }),
        RefSite::ViewNode { view } => prune_node(edits, view, id),
        RefSite::ViewEdge { view, key } => prune_edge(edits, view, key),
        // 残す参照元（上の方針）。参照元を足したら、ここに加えるか上で消し方を書く
        RefSite::NetPort { .. }
        | RefSite::HarnessPort { .. }
        | RefSite::MountOn { .. }
        | RefSite::CommLink { .. }
        | RefSite::CommLinkAntenna { .. }
        | RefSite::ThermalNode { .. }
        | RefSite::ThermalSurface
        | RefSite::ThermalHeatNode
        | RefSite::ThermalSubdivide
        | RefSite::ThermalNodeName
        | RefSite::CaseMode { .. }
        | RefSite::PowerModeShare
        | RefSite::PowerSequence { .. }
        | RefSite::PowerNamedSequence { .. }
        | RefSite::PowerBaseMode
        | RefSite::AttitudeLaw
        | RefSite::ThermalCaseMode { .. }
        | RefSite::PartCatalog { .. }
        | RefSite::PartCandidate { .. }
        | RefSite::HarnessWire { .. }
        | RefSite::LaunchSelection { .. }
        | RefSite::ManeuverThruster { .. }
        | RefSite::PartTank { .. }
        | RefSite::PartAttr { .. }
        | RefSite::ManeuverMode { .. }
        | RefSite::CasePhase { .. }
        | RefSite::LaunchConfiguration
        | RefSite::PhaseConfiguration { .. }
        | RefSite::PhaseMode { .. }
        | RefSite::PhaseLaw { .. }
        | RefSite::CommStation
        | RefSite::RequirementCheck { .. }
        | RefSite::PartKind { .. }
        | RefSite::CatalogKind { .. }
        | RefSite::KindExtends { .. }
        | RefSite::KindAttribute { .. }
        | RefSite::PartAttribute { .. }
        | RefSite::CatalogAttribute { .. }
        | RefSite::AttributeFovAxis { .. }
        | RefSite::CommonDefaultCase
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
        | RefSite::ToolInput { .. }
        | RefSite::AcknowledgedPart { .. }
        | RefSite::AcknowledgedConfiguration { .. } => Ok(()),
    }
}
