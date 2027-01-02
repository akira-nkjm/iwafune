//! 名詞のコマンドの引数 → Op（`fune part add` → `CreatePart` など）。綴りは `fune_ops::to_cli` と対になる。
//! 値の文字列の解釈が要るもの（配置・モードの時間割合・X,Y・設定の値）は `fune_service::edit` の関数を使う
//! （`fune part place`・`fune mode set|unset` は GUI と同じ打った引数の型にして渡す）。

use super::common::Built;
use crate::args::{AcknowledgedCmd, EditOpts, ModeCmd, PartCmd, SequenceCmd, SettingCmd, ViewCmd};
use fune_service::Workspace;
use fune_service::dto::{
    JointText, ModeCellText, ModeSetText, MountLoadText, Op, PlaceText, ViewNodePos,
};
use fune_service::edit::{self, SetText, UnsetText};
use std::collections::BTreeMap;

/// `fune part add|rm|mv|rename|rename-group|place`
pub fn part(c: &PartCmd) -> Built<'_> {
    let (op, e): (Op, &EditOpts) = match c {
        PartCmd::Add {
            id,
            catalog,
            kind,
            group,
            count,
            label,
            mode_state,
            edit,
        } => {
            let (group, group_under) = group_text(group.as_deref())?;
            (
                Op::CreatePart {
                    id: id.clone(),
                    group,
                    group_under,
                    catalog: catalog.clone(),
                    kind: kind.clone(),
                    count: *count,
                    label: label.clone(),
                    mode_state: mode_state.clone(),
                },
                edit,
            )
        }
        PartCmd::Rm { id, edit } => (Op::RemovePart { id: id.clone() }, edit),
        PartCmd::Mv {
            id, group, edit, ..
        } => {
            let (to, under) = group_text(group.as_deref())?;
            (
                Op::MovePart {
                    id: id.clone(),
                    to,
                    under,
                },
                edit,
            )
        }
        PartCmd::Rename { id, to, edit } => (
            Op::RenamePart {
                id: id.clone(),
                to: to.clone(),
            },
            edit,
        ),
        PartCmd::RenameGroup { id, to, edit } => (
            Op::RenameGroup {
                id: id.clone(),
                to: to.clone(),
            },
            edit,
        ),
        PartCmd::Place(p) => (place_op(p)?, &p.edit),
        PartCmd::Point(p) => (super::common::point_op(p)?, &p.edit),
        PartCmd::MountLoad(m) => (
            edit::mount_load_op(&MountLoadText {
                part: m.id.clone(),
                rm: m.rm,
                fastener_count: m.fastener_count.clone(),
                allowable_shear: m.allowable_shear.clone(),
                allowable_tension: m.allowable_tension.clone(),
                allowable_moment: m.allowable_moment.clone(),
                ultimate_shear: m.ultimate_shear.clone(),
                ultimate_tension: m.ultimate_tension.clone(),
                ultimate_moment: m.ultimate_moment.clone(),
            })?,
            &m.edit,
        ),
        PartCmd::Joint(j) => (joint_op(j)?, &j.edit),
        PartCmd::Ls { .. } | PartCmd::Show { .. } => return Ok(None),
    };
    Ok(Some((op, e)))
}

/// 置き先の文字列（`aocs/RW`）→ (`to`、親の連鎖)。読み方は GUI と同じ `edit::group_target`。
fn group_text(text: Option<&str>) -> anyhow::Result<(Option<String>, Vec<String>)> {
    match text {
        Some(t) => {
            let (to, under) = edit::group_target(t)?;
            Ok((Some(to), under))
        }
        None => Ok((None, Vec::new())),
    }
}

/// `fune part place` → `Place`（位置と姿勢の文字列は GUI の配置の欄と同じ `edit::place_op` が読む）。
fn place_op(p: &crate::args::PlaceArgs) -> anyhow::Result<Op> {
    Ok(edit::place_op(&PlaceText {
        part: p.id.clone(),
        on: p.on.clone(),
        point: p.point.clone(),
        position: p.position.clone(),
        orientation: p.orientation.clone(),
        rotation: p.rotation.clone(),
        configuration: p.configuration.clone(),
    })?)
}

/// `fune part joint` → `SetJoint`、`--configuration` か `--mode` があれば `SetJointOverride`（軸・則・方向・角度・範囲の文字列は GUI と同じ `edit::joint_op` が読む）。
fn joint_op(j: &crate::args::JointArgs) -> anyhow::Result<Op> {
    Ok(edit::joint_op(&JointText {
        part: j.id.clone(),
        axis: j.axis.clone(),
        law: j.law.clone(),
        track: j.track.clone(),
        angle: j.angle.clone(),
        range: j.range.clone(),
        max_rate: j.max_rate.clone(),
        configuration: j.configuration.clone(),
        mode: j.mode.clone(),
        remove: j.rm,
    })?)
}

/// `fune mode set|unset` の 1 セル → `SetModeStates`（割合の読み方は GUI のモード表と同じ `edit::mode_set_op`）。
fn mode_cell_op(cell: ModeCellText) -> anyhow::Result<Op> {
    Ok(edit::mode_set_op(&ModeSetText { cells: vec![cell] })?)
}

/// `fune mode add|rm|rename|set|unset`
pub fn mode(c: &ModeCmd) -> Built<'_> {
    let (op, e) = match c {
        ModeCmd::Add {
            id,
            label,
            description,
            from,
            fill,
            edit,
        } => (
            Op::CreateMode {
                id: id.clone(),
                label: label.clone(),
                description: description.clone(),
                copy_from: from.clone(),
                fill: fill.clone(),
            },
            edit,
        ),
        ModeCmd::Rm { id, edit } => (Op::RemoveMode { id: id.clone() }, edit),
        ModeCmd::Rename { id, to, edit } => (
            Op::RenameMode {
                id: id.clone(),
                to: to.clone(),
            },
            edit,
        ),
        ModeCmd::Move {
            id,
            before,
            after,
            first,
            last,
            edit: e,
        } => (
            edit::mode_move_op(id, before.as_deref(), after.as_deref(), *first, *last)?,
            e,
        ),
        ModeCmd::Duration {
            mode,
            max_duration,
            edit: e,
        } => (edit::mode_duration_op(mode, max_duration.as_deref())?, e),
        ModeCmd::Timing {
            mode,
            when,
            start,
            offset,
            edit: e,
        } => (
            edit::mode_timing_op(mode, when.as_deref(), start.as_deref(), offset.as_deref())?,
            e,
        ),
        ModeCmd::Set {
            mode,
            part,
            state,
            duty,
            active,
            spare_state,
            eclipse,
            edit,
        } => (
            mode_cell_op(ModeCellText {
                mode: mode.clone(),
                part: part.clone(),
                state: Some(state.clone()),
                duty: edit::duty_from_text(duty.as_deref().unwrap_or_default())?,
                active: active.clone(),
                spare_state: spare_state.clone(),
                eclipse: *eclipse,
            })?,
            edit,
        ),
        ModeCmd::Unset {
            mode,
            part,
            eclipse,
            edit,
        } => (
            mode_cell_op(ModeCellText {
                mode: mode.clone(),
                part: part.clone(),
                state: None,
                duty: BTreeMap::new(),
                active: None,
                spare_state: None,
                eclipse: *eclipse,
            })?,
            edit,
        ),
        ModeCmd::Ls | ModeCmd::Table | ModeCmd::View { .. } => return Ok(None),
    };
    Ok(Some((op, e)))
}

/// `fune sequence set|rm`
pub fn sequence(c: &SequenceCmd) -> Built<'_> {
    let (op, e) = match c {
        SequenceCmd::Set {
            name,
            segments,
            anchor,
            offset,
            edit,
        } => (
            edit::sequence_set_op(name, segments, anchor.as_deref(), offset.as_deref())?,
            edit,
        ),
        SequenceCmd::Rm { name, edit } => (Op::RemoveSequence { name: name.clone() }, edit),
        SequenceCmd::Ls => return Ok(None),
    };
    Ok(Some((op, e)))
}

/// `fune acknowledged add|rm`
pub fn acknowledged(c: &AcknowledgedCmd) -> Built<'_> {
    let finding = |text: &str| {
        text.parse::<fune_service::dto::FindingKind>()
            .map_err(anyhow::Error::from)
    };
    let (op, e) = match c {
        AcknowledgedCmd::Add {
            finding: f,
            first,
            second,
            reason,
            configuration,
            edit,
        } => (
            Op::Acknowledge {
                finding: finding(f)?,
                first: first.clone(),
                second: second.clone(),
                configuration: configuration.clone(),
                reason: reason.clone(),
            },
            edit,
        ),
        AcknowledgedCmd::Rm {
            finding: f,
            first,
            second,
            configuration,
            edit,
        } => (
            Op::Unacknowledge {
                finding: finding(f)?,
                first: first.clone(),
                second: second.clone(),
                configuration: configuration.clone(),
            },
            edit,
        ),
    };
    Ok(Some((op, e)))
}

/// `fune setting set|unset`
pub fn setting<'a>(ws: &Workspace, c: &'a SettingCmd) -> Built<'a> {
    let (op, e) = match c {
        SettingCmd::Set {
            key,
            value,
            edit: e,
        } => {
            let text = SetText {
                path: key.clone(),
                value: value.clone(),
                ..Default::default()
            };
            (edit::set_op(ws, &text)?, e)
        }
        SettingCmd::Unset { key, edit } => (
            edit::unset_op(
                ws,
                &UnsetText {
                    item: None,
                    path: key.clone(),
                },
            )?,
            edit,
        ),
        SettingCmd::Ls => return Ok(None),
    };
    Ok(Some((op, e)))
}

/// `fune view set|rm`
pub fn view(c: &ViewCmd) -> Built<'_> {
    let (op, e) = match c {
        ViewCmd::Set {
            view,
            id,
            pos,
            size,
            width,
            height,
            edit,
        } => {
            // `--pos 420,120`・`--size 200,80` の読み方は service（`edit::xy_from_text`）
            let (x, y) = edit::xy_from_text(pos)?;
            let size = size.as_deref().map(edit::xy_from_text).transpose()?;
            let node = ViewNodePos {
                id: id.clone(),
                x,
                y,
                w: size.map(|s| s.0).or(*width),
                h: size.map(|s| s.1).or(*height),
            };
            (
                Op::SetViewLayout {
                    view: view.clone(),
                    nodes: vec![node],
                    remove: Vec::new(),
                },
                edit,
            )
        }
        ViewCmd::Rm { view, id, edit } => (
            Op::SetViewLayout {
                view: view.clone(),
                nodes: Vec::new(),
                remove: vec![id.clone()],
            },
            edit,
        ),
        ViewCmd::EdgeSet {
            view,
            key,
            points,
            source_side,
            target_side,
            source_offset,
            target_offset,
            edit,
        } => {
            let points = edit::points_from_text(points)?;
            (
                Op::SetViewEdge {
                    view: view.clone(),
                    key: key.clone(),
                    edge: fune_service::dto::ViewEdge {
                        points,
                        source_side: *source_side,
                        target_side: *target_side,
                        source_offset: *source_offset,
                        target_offset: *target_offset,
                    },
                },
                edit,
            )
        }
        ViewCmd::EdgeReset { view, key, edit } => (
            Op::UnsetViewEdge {
                view: view.clone(),
                key: key.clone(),
            },
            edit,
        ),
        ViewCmd::Reset { view, edit } => (Op::ResetView { view: view.clone() }, edit),
        ViewCmd::Ls { .. } => return Ok(None),
    };
    Ok(Some((op, e)))
}
