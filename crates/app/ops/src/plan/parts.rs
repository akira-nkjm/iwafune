//! 部品の Op の解釈（前提の確認 → store の編集）。

use super::attr::{AttrTarget, unset_attr, write_attr};
use super::configurations::{Placement, place_in};
use super::groups::target_dirs;
use super::ids::{Record, found, new_node_id, require};
use super::removal::{Removal, refuse};
use crate::error::OpError;
use fune_model::Design;
use fune_model::builtin::STATE_OFF;
use fune_model::design::{Joint, Mount, NodeRef, Part, PartField, Pose, StateAssign};
use fune_model::id::{Id, validate_local_name};
use fune_model::value::Value;
use fune_store::Edits;
use fune_store::layout::{self, part_path};
use fune_store::write::{entities, part as wpart, refs};

/// 部品を足す Op（`CreatePart`）の欄。
pub(super) struct NewPart<'a> {
    pub id: &'a str,
    pub group: Option<&'a str>,
    pub group_under: &'a [String],
    pub catalog: Option<&'a str>,
    pub kind: Option<&'a str>,
    pub count: Option<u32>,
    pub label: Option<&'a str>,
    pub mode_state: Option<&'a str>,
}

/// 部品を足す。
pub(super) fn create(edits: &mut Edits, design: &Design, new: NewPart) -> Result<(), OpError> {
    let mut part = Part::new(new.id);
    part.catalog = new.catalog.map(Into::into);
    part.kind = new.kind.map(Id::new);
    part.count = new.count.unwrap_or(1);
    part.label = new.label.map(str::to_owned);
    let target = (new.group, new.group_under);
    create_part(edits, design, part, target, new.mode_state)
}

/// 部品の名前を変える。
pub(super) fn rename(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    existing_file(design, id)?;
    new_node_id(design, to)?;
    Ok(refs::rename_part(edits, design, id, to)?)
}

/// グループの名前を変える。
pub(super) fn rename_group(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    require(design, Record::Group, id)?;
    new_node_id(design, to)?;
    Ok(refs::rename_group(edits, design, id, to)?)
}

/// 属性の上書きを消す（`state` があればそのセルだけ）。
pub(super) fn unset_value(
    edits: &mut Edits,
    design: &Design,
    part: &str,
    attr: &str,
    state: Option<&str>,
) -> Result<(), OpError> {
    let file = existing_file(design, part)?;
    unset_attr(edits, &file, part, attr, state)
}

/// 型付きのフィールドを書く。
pub(super) fn set_field(
    edits: &mut Edits,
    design: &Design,
    part: &str,
    field: &PartField,
) -> Result<(), OpError> {
    let file = existing_file(design, part)?;
    Ok(wpart::set_field(edits, &file, field)?)
}

/// ポートのネット所属を書く（`net` が None なら外す）。
pub(super) fn set_port(
    edits: &mut Edits,
    design: &Design,
    part: &str,
    port: &str,
    net: Option<&str>,
) -> Result<(), OpError> {
    let file = existing_file(design, part)?;
    validate_local_name(port).map_err(|e| OpError::invalid(e.to_string()))?;
    Ok(wpart::set_port(edits, &file, port, net)?)
}

/// 取付点を書く（`pose` が None なら消す）。
pub(super) fn set_mount_point(
    edits: &mut Edits,
    design: &Design,
    part: &str,
    point: &str,
    pose: Option<&Pose>,
) -> Result<(), OpError> {
    let file = existing_file(design, part)?;
    validate_local_name(point).map_err(|e| OpError::invalid(e.to_string()))?;
    Ok(wpart::set_mount_point(edits, &file, point, pose)?)
}

/// 関節 `[joint]` を書く（`joint` が None なら外す）。
pub(super) fn set_joint(
    edits: &mut Edits,
    design: &Design,
    part: &str,
    joint: Option<&Joint>,
) -> Result<(), OpError> {
    let file = existing_file(design, part)?;
    Ok(wpart::set_joint(edits, &file, joint)?)
}

/// 取付の許容荷重を書き替える。
pub(super) fn set_mount_load(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    load: Option<&fune_model::design::MountLoad>,
) -> Result<(), OpError> {
    let file = existing_file(design, id)?;
    if design
        .parts
        .get(id)
        .and_then(|p| p.mount.as_ref())
        .is_none()
    {
        return Err(OpError::invalid(format!(
            "Part `{id}` has no mount. Set launcher interface allowables on the launch catalog item"
        )));
    }
    // 空の荷重は「荷重なし」と同じ（空の `[mount.load]` を書かない）
    let load = load.filter(|l| **l != fune_model::design::MountLoad::default());
    Ok(wpart::set_mount_load(edits, &file, load)?)
}

/// `Place` の Op（取付と姿勢を丸ごと置き換える。`configuration` があればその形態の姿勢だけ）。
pub(super) fn place(
    edits: &mut Edits,
    design: &Design,
    configuration: Option<&str>,
    placement: &Placement,
) -> Result<(), OpError> {
    if let Some(configuration) = configuration {
        return place_in(edits, design, configuration, placement);
    }
    let Placement {
        part,
        on,
        point,
        position,
        orientation,
    } = placement;
    let file = existing_file(design, part)?;
    let mount = on.map(|on| Mount {
        on: Id::new(on),
        point: point.map(str::to_owned),
        load: design
            .parts
            .get(*part)
            .and_then(|p| p.mount.as_ref())
            .filter(|m| m.on.as_str() == on && m.point.as_deref() == *point)
            .and_then(|m| m.load.clone()),
    });
    let pose = (position.is_some() || orientation.is_some()).then(|| Pose {
        position: (*position).clone(),
        orientation: (*orientation).clone(),
    });
    Ok(wpart::place(edits, &file, mount.as_ref(), pose.as_ref())?)
}

/// 部品のファイル（無ければ NotFound）。
pub(super) fn existing_file(design: &Design, id: &str) -> Result<String, OpError> {
    found(layout::part_file(design, id), Record::Part, id)
}

fn create_part(
    edits: &mut Edits,
    design: &Design,
    part: Part,
    (group, group_under): (Option<&str>, &[String]),
    mode_state: Option<&str>,
) -> Result<(), OpError> {
    // `catalog` も `kind` も無い部品は検査（`part.no_definition`）の誤りになり、計画の最後に拒まれる
    new_node_id(design, part.id.as_str())?;
    let (_, dirs) = target_dirs(design, group, group_under)?;
    let file = part_path(&dirs, part.id.as_str());
    edits.create(&file, wpart::new_part_text(&part))?;
    let kind = design.part_kind_id(&part).map(str::to_string);
    let states = kind
        .as_deref()
        .map(|k| design.kind_states(k))
        .unwrap_or(&[]);
    let state = match mode_state {
        Some(s) => Some(s.to_string()),
        None if states.iter().any(|s| s == STATE_OFF) => Some(STATE_OFF.to_string()),
        None => states.first().cloned(),
    };
    if let Some(state) = state {
        for mode in design.modes.keys() {
            let assign = StateAssign::new(state.as_str());
            entities::set_mode_row(
                edits,
                &layout::mode_file(mode.as_str()),
                part.id.as_str(),
                false,
                Some(&assign),
            )?;
        }
    }
    Ok(())
}

pub(super) fn remove(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    let file = existing_file(design, id)?;
    let children: Vec<&str> = design
        .parts
        .values()
        .filter(|p| matches!(&p.parent, Some(NodeRef::Part(parent)) if parent.as_str() == id))
        .map(|p| p.id.as_str())
        .collect();
    if !children.is_empty() {
        return Err(OpError::invalid(format!(
            "Part `{id}` is an assembly with child parts ({}) and cannot be deleted. Delete or move the children first",
            children.join(", ")
        )));
    }
    // 要求の判定のキー（`intrusion:<部品>`・`heater:<部品>` など）が名指す部品は消さない（キーは書き換えられない）
    refuse(design, Removal::Part, id)?;
    edits.remove(&file)?;
    Ok(refs::forget_part(edits, design, id)?)
}

pub(super) fn mv(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: Option<&str>,
    under: &[String],
) -> Result<(), OpError> {
    let old_file = existing_file(design, id)?;
    let (chain, dirs) = target_dirs(design, to, under)?;
    let node = NodeRef::Part(Id::new(id));
    let into_self = to == Some(id)
        || chain
            .iter()
            .any(|t| *t == node || design.ancestors(t).contains(&node));
    if into_self {
        return Err(OpError::invalid(format!(
            "Cannot move part `{id}` under itself"
        )));
    }
    let new_file = part_path(&dirs, id);
    if new_file == old_file {
        return Ok(());
    }
    edits.rename(&old_file, &new_file)?;
    let old_dir = old_file.trim_end_matches(".toml");
    let new_dir = new_file.trim_end_matches(".toml");
    Ok(edits.rename_dir(old_dir, new_dir)?)
}

pub(super) fn set_value(
    edits: &mut Edits,
    design: &Design,
    part_id: &str,
    attr: &str,
    state: Option<&str>,
    value: &Value,
    from: Option<fune_model::value::Provenance>,
) -> Result<(), OpError> {
    let file = existing_file(design, part_id)?;
    let part = found(design.parts.get(part_id), Record::Part, part_id)?;
    let target = AttrTarget {
        file: &file,
        current: part.attr.get(attr),
        states: design.part_states(part),
        owner: part_id,
    };
    write_attr(edits, design, target, attr, state, value, from)
}
