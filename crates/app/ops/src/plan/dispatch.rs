//! Op 1 つを、それを解釈するモジュールの関数へ渡す。**`match` は `Op` のすべての変種を挙げる**（`_` の腕を置かない）ので、
//! 変種（や欄）を足すとここがコンパイルできなくなり、解釈の置き場所を決めるまで進めない。
//! 並べる順はモジュールごと（`plan` のモジュール表の順）。

use super::configurations::{Placement, create as create_configuration, set_heading};
use super::parts::NewPart;
use super::{
    acknowledged, catalog, catalog_source, configurations, defs, ground, joints, link, modes, nets,
    parts, phases, project, record_field, records, renames, requirements, settings, tables, views,
};
use crate::error::OpError;
use crate::op::Op;
use fune_model::Design;
use fune_store::Edits;

/// Op 1 つを編集に変える。
pub(super) fn interpret(edits: &mut Edits, design: &Design, op: &Op) -> Result<(), OpError> {
    match op {
        // ---- 部品
        Op::CreatePart {
            id,
            group,
            group_under,
            catalog,
            kind,
            count,
            label,
            mode_state,
        } => parts::create(
            edits,
            design,
            NewPart {
                id,
                group: group.as_deref(),
                group_under,
                catalog: catalog.as_deref(),
                kind: kind.as_deref(),
                count: *count,
                label: label.as_deref(),
                mode_state: mode_state.as_deref(),
            },
        ),
        Op::RemovePart { id } => parts::remove(edits, design, id),
        Op::RenamePart { id, to } => parts::rename(edits, design, id, to),
        Op::RenameGroup { id, to } => parts::rename_group(edits, design, id, to),
        Op::MovePart { id, to, under } => parts::mv(edits, design, id, to.as_deref(), under),
        Op::SetValue {
            part,
            attr,
            state,
            value,
            from,
        } => parts::set_value(
            edits,
            design,
            part,
            attr,
            state.as_deref(),
            value,
            from.clone(),
        ),
        Op::UnsetValue { part, attr, state } => {
            parts::unset_value(edits, design, part, attr, state.as_deref())
        }
        Op::SetField { part, field } => parts::set_field(edits, design, part, field),
        Op::Place {
            part,
            on,
            point,
            position,
            orientation,
            configuration,
        } => parts::place(
            edits,
            design,
            configuration.as_deref(),
            &Placement {
                part,
                on: on.as_deref(),
                point: point.as_deref(),
                position,
                orientation,
            },
        ),
        Op::SetMountLoad { part, load } => {
            parts::set_mount_load(edits, design, part, load.as_ref())
        }
        Op::SetPort { part, port, net } => {
            parts::set_port(edits, design, part, port, net.as_deref())
        }
        Op::SetMountPoint { part, point, pose } => {
            parts::set_mount_point(edits, design, part, point, pose.as_ref())
        }
        Op::SetJoint { part, joint } => joints::set(edits, design, part, joint.as_ref()),
        Op::SetJointOverride { part, site, joint } => {
            joints::set_override(edits, design, part, site, joint.as_ref())
        }
        // ---- カタログ品
        Op::CreateCatalogItem {
            id,
            kind,
            label,
            label_en,
            maturity,
            copy_from_part,
            dir,
        } => catalog::create(
            edits,
            design,
            catalog::NewItem {
                id,
                kind,
                label,
                label_en,
                maturity,
                copy_from_part,
                dir: dir.as_deref(),
            },
        ),
        Op::SetCatalogValue {
            item,
            attr,
            state,
            value,
            from,
        } => catalog::set_value(
            edits,
            design,
            item,
            attr,
            state.as_deref(),
            value,
            from.clone(),
        ),
        Op::UnsetCatalogValue { item, attr, state } => {
            catalog::unset_value(edits, design, item, attr, state.as_deref())
        }
        Op::SetCatalogField { item, field } => catalog::set_field(edits, design, item, field),
        Op::RemoveCatalogItem { id } => catalog::remove(edits, design, id),
        Op::RenameCatalogItem { from, to } => catalog::rename(edits, design, from, to),
        Op::MoveCatalogItem { item, dir } => catalog::mv(edits, design, item, dir),
        // ---- カタログの出所
        Op::CreateCatalogSource { name, git, rev } => {
            catalog_source::add(edits, design, name, git, rev.as_deref())
        }
        Op::CreateLocalCatalog { name, path } => {
            catalog_source::add_local(edits, design, name, path)
        }
        Op::RemoveCatalogSource { name } => catalog_source::remove(edits, design, name),
        // ---- 定義
        Op::CreateAttribute { def } => defs::create_attribute(edits, design, def),
        Op::CreateKind { def } => defs::create_kind(edits, design, def),
        Op::ReplaceAttribute { def } => defs::update_attribute(edits, design, def),
        Op::ReplaceKind { def } => defs::update_kind(edits, design, def),
        Op::RemoveAttribute { id } => defs::delete_attribute(edits, design, id),
        Op::RemoveKind { id } => defs::delete_kind(edits, design, id),
        Op::RenameAttribute { id, to } => defs::rename_attribute(edits, design, id, to),
        Op::RenameKind { id, to } => defs::rename_kind(edits, design, id, to),
        // ---- モード・並び・モード表
        Op::CreateMode {
            id,
            label,
            description,
            copy_from,
            fill,
        } => modes::create(
            edits,
            design,
            id,
            (label, description),
            copy_from.as_deref(),
            fill.as_deref(),
        ),
        Op::RemoveMode { id } => modes::remove(edits, design, id),
        Op::RenameMode { id, to } => modes::rename(edits, design, id, to),
        Op::MoveMode { id, position } => modes::mv(edits, design, id, position),
        Op::SetModeDuration { mode, duration } => {
            modes::set_duration(edits, design, mode, duration.as_ref())
        }
        Op::SetModeTiming { mode, when, start } => {
            modes::set_timing(edits, design, mode, *when, start.as_ref())
        }
        Op::SetSequence {
            name,
            anchor,
            segments,
        } => modes::set_sequence(edits, design, name, anchor.as_ref(), segments),
        Op::RemoveSequence { name } => modes::remove_sequence(edits, design, name),
        Op::SetModeStates { cells } => modes::set_states(edits, design, cells),
        // ---- 承知済みの組
        Op::Acknowledge {
            finding,
            first,
            second,
            configuration,
            reason,
        } => acknowledged::acknowledge(
            edits,
            design,
            *finding,
            first,
            second,
            configuration.as_deref(),
            reason,
        ),
        Op::Unacknowledge {
            finding,
            first,
            second,
            configuration,
        } => acknowledged::unacknowledge(edits, *finding, first, second, configuration.as_deref()),
        // ---- ネット
        Op::CreateNet { net } => nets::create(edits, design, net),
        Op::ReplaceNet { net } => nets::update(edits, design, net),
        Op::SetNetField { net, field } => nets::set_field(edits, design, net, field),
        Op::RemoveNet { id } => nets::remove(edits, design, id),
        // ---- 解析ケース・出典・ハーネス・マヌーバ
        Op::SetCase { case } => records::set_case(edits, design, case),
        Op::RemoveCase { id } => records::remove_case(edits, design, id),
        Op::SetSource { source, dir } => records::set_source(edits, design, source, dir.as_deref()),
        Op::RemoveSource { id } => records::remove_source(edits, design, id),
        Op::MoveSource { id, dir } => records::move_source(edits, design, id, dir),
        Op::SetHarness { harness } => records::set_harness(edits, design, harness),
        Op::RemoveHarness { id } => records::remove_harness(edits, design, id),
        Op::CreateManeuver { maneuver } => records::create_maneuver(edits, design, maneuver),
        Op::SetManeuver { maneuver } => records::set_maneuver(edits, design, maneuver),
        Op::RemoveManeuver { id } => records::remove_maneuver(edits, design, id),
        // ---- 地上局
        Op::CreateGroundStation {
            id,
            label,
            latitude,
            longitude,
            altitude,
            min_elevation,
        } => ground::create(
            edits,
            design,
            ground::NewStation {
                id,
                label,
                latitude,
                longitude,
                altitude,
                min_elevation,
            },
        ),
        Op::RemoveGroundStation { id } => ground::remove(edits, design, id),
        Op::RenameGroundStation { id, to } => ground::rename(edits, design, id, to),
        // ---- フェーズ・ケースのフェーズと時刻
        Op::CreatePhase { phase } => phases::create(edits, design, phase),
        Op::SetPhase { phase } => phases::set_phase(edits, design, phase),
        Op::RemovePhase { id } => phases::remove_phase(edits, design, id),
        Op::RenamePhase { id, to } => phases::rename(edits, design, id, to),
        Op::SetPhaseField { phase, path, value } => {
            phases::set_phase_field(edits, design, phase, path, value.as_ref())
        }
        Op::CopyPhaseOrbit { phase } => phases::copy_phase_orbit(edits, design, phase),
        Op::UnsetPhaseOrbit { phase } => phases::unset_orbit(edits, design, phase),
        Op::UnsetPhaseLaw { phase, mode } => {
            phases::unset_phase_law(edits, design, phase, mode.as_deref())
        }
        Op::SetCasePhase { case, phase } => {
            phases::set_case_phase(edits, design, case, phase.as_deref())
        }
        Op::SetCaseEpoch { case, epoch } => {
            phases::set_case_epoch(edits, design, case, epoch.as_deref())
        }
        // ---- レコードの欄 1 つ
        Op::SetRecordField {
            record,
            id,
            field,
            value,
        } => record_field::set_record_field(edits, design, *record, id, field, value.as_ref()),
        // ---- 形態
        Op::CreateConfiguration {
            id,
            label,
            label_en,
            description,
        } => create_configuration(edits, design, id, [label, label_en, description]),
        Op::SetConfiguration {
            id,
            label,
            label_en,
            description,
        } => set_heading(edits, design, id, [label, label_en, description]),
        Op::RemoveConfiguration { id } => configurations::remove_configuration(edits, design, id),
        Op::RenameConfiguration { id, to } => configurations::rename(edits, design, id, to),
        Op::UnsetConfigurationPose {
            configuration,
            part,
        } => configurations::unset_pose(edits, design, configuration, part),
        // ---- 要求
        Op::CreateRequirement { requirement } => requirements::create(edits, design, requirement),
        Op::SetRequirement { requirement } => requirements::set(edits, design, requirement),
        Op::RemoveRequirement { id } => requirements::remove_requirement(edits, design, id),
        // ---- 状態の表
        Op::ImportTable {
            table,
            data,
            replace,
            ..
        } => tables::import(edits, design, table, data, *replace),
        // ---- 名前の変更
        Op::RenameNet { id, to } => renames::rename_net(edits, design, id, to),
        Op::RenameHarness { id, to } => renames::rename_harness(edits, design, id, to),
        Op::RenameCase { id, to } => renames::rename_case(edits, design, id, to),
        Op::RenameSource { id, to } => renames::rename_source(edits, design, id, to),
        Op::RenameManeuver { id, to } => renames::rename_maneuver(edits, design, id, to),
        // ---- 通信の回線
        Op::CreateCommLink {
            id,
            direction,
            part,
            band,
            data_rate,
        } => link::create(
            edits,
            design,
            id,
            *direction,
            part,
            band,
            data_rate.as_ref(),
        ),
        Op::RemoveCommLink { id } => link::remove(edits, design, id),
        Op::RenameCommLink { id, to } => link::rename(edits, design, id, to),
        // ---- プロジェクト
        Op::SetProjectField { field } => project::set_field(edits, field),
        // ---- 図の配置
        Op::SetViewLayout {
            view,
            nodes,
            remove,
        } => views::set_layout(edits, view, nodes, remove),
        Op::SetViewEdge { view, key, edge } => views::set_edge(edits, view, key, edge),
        Op::UnsetViewEdge { view, key } => views::unset_edge(edits, view, key),
        Op::ResetView { view } => views::reset(edits, view),
        // ---- 設定
        Op::SetSetting { path, value } => {
            settings::set_setting(edits, design, path, value.as_ref())
        }
    }
}
