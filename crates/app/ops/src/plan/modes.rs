//! モード（`modes/<ID>.toml`）と、それに結びつく電源のモードの並び（`analysis/power.toml` の `[sequences.<名前>]`）・
//! モード表のセルの Op の解釈。モードの順は `fune.toml` の `[modes] order`（あれば Op が一緒に保つ）。
//! 消すときの参照の拒否は削除の方針の表（`removal`）、名前の変更の参照の書き換えは `fune_store::write::refs::rename_mode`。

use super::ids::{Record, found, new_id, not_found, require, valid_id};
use super::removal::{Removal, refuse};
use crate::error::OpError;
use crate::op::{ModeCell, ModePosition};
use fune_model::Design;
use fune_model::design::{AnalysisSystem, Mode, ModeSegment, ModeWhen, StartRef, StateAssign};
use fune_model::id::Id;
use fune_model::value::Quantity;
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::{entities, project::set_mode_order, refs, sequences};

/// モードを足す（`copy_from` があればその表・最長継続時間・時刻の指定・関節の則の上書きを写す。`fill` があれば、語彙にその状態がある部品に
/// その状態を入れる）。どちらも無ければ表は空で、全部の部品が未指定になる（未指定は 0 W とは数えない）。
pub(super) fn create(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    (label, description): (&Option<String>, &Option<String>),
    copy_from: Option<&str>,
    fill: Option<&str>,
) -> Result<(), OpError> {
    new_id(design, Record::Mode, id)?;
    if copy_from.is_some() && fill.is_some() {
        return Err(OpError::invalid(
            "Give at most one of --from (copy a mode) and --fill (one state for every part)",
        ));
    }
    let states = match (copy_from, fill) {
        (Some(src), _) => design
            .modes
            .get(src)
            .map(|m| m.states.clone())
            .ok_or_else(|| OpError::not_found(format!("Source mode `{src}`")))?,
        (None, Some(state)) => filled_states(design, state)?,
        (None, None) => Default::default(),
    };
    let source = copy_from.and_then(|src| design.modes.get(src));
    let mode = Mode {
        id: Id::new(id),
        label: label.clone(),
        description: description.clone(),
        states,
        max_duration: source.and_then(|m| m.max_duration.clone()),
        when: source.and_then(|m| m.when),
        start: source.and_then(|m| m.start.clone()),
        eclipse: source.map(|m| m.eclipse.clone()).unwrap_or_default(),
        joint: source.map(|m| m.joint.clone()).unwrap_or_default(),
    };
    edits.create(&layout::mode_file(id), entities::new_mode_text(&mode))?;
    if let Some(modes) = &design.project.modes {
        let mut order = modes.order.clone();
        order.retain(|m| m != id);
        order.push(id.to_owned());
        set_mode_order(edits, &order)?;
    }
    Ok(())
}

/// 語彙に `state` がある部品の全部に `state`（時間割合なし）を割り当てた表。どの部品にも無い状態名は打ち間違いとして断る。
fn filled_states(
    design: &Design,
    state: &str,
) -> Result<std::collections::BTreeMap<Id<fune_model::design::Part>, StateAssign>, OpError> {
    let table: std::collections::BTreeMap<_, _> = design
        .parts
        .values()
        .filter(|p| design.part_states(p).iter().any(|s| s == state))
        .map(|p| (p.id.clone(), StateAssign::new(state)))
        .collect();
    if table.is_empty() {
        return Err(OpError::invalid(format!(
            "No part has the state `{state}` in its kind, so --fill {state} would fill nothing"
        )));
    }
    Ok(table)
}

pub(super) fn remove(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    require(design, Record::Mode, id)?;
    refuse(design, Removal::Mode, id)?;
    edits.remove(&layout::mode_file(id))?;
    if let Some(modes) = &design.project.modes {
        let order: Vec<_> = modes.order.iter().filter(|m| *m != id).cloned().collect();
        set_mode_order(edits, &order)?;
    }
    Ok(())
}

pub(super) fn rename(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    require(design, Record::Mode, id)?;
    new_id(design, Record::Mode, to)?;
    refs::rename_mode(edits, design, id, to)?;
    if let Some(modes) = &design.project.modes {
        let order: Vec<_> = modes
            .order
            .iter()
            .map(|m| if m == id { to.to_owned() } else { m.clone() })
            .collect();
        set_mode_order(edits, &order)?;
    }
    Ok(())
}

/// いまの表示順から対象を抜き、移動先へ挿入する。
pub(super) fn mv(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    position: &ModePosition,
) -> Result<(), OpError> {
    require(design, Record::Mode, id)?;
    if let ModePosition::Before(anchor) | ModePosition::After(anchor) = position {
        require(design, Record::Mode, anchor)?;
        if anchor == id {
            return Err(OpError::invalid("The move target must be a different mode"));
        }
    }
    let mut order: Vec<String> = design
        .ordered_modes()
        .iter()
        .filter(|m| m.id.as_str() != id)
        .map(|m| m.id.to_string())
        .collect();
    let at = match position {
        ModePosition::First => 0,
        ModePosition::Last => order.len(),
        ModePosition::Before(anchor) | ModePosition::After(anchor) => {
            let index = order
                .iter()
                .position(|m| m == anchor)
                .ok_or_else(|| not_found(Record::Mode, anchor))?;
            index + usize::from(matches!(position, ModePosition::After(_)))
        }
    };
    order.insert(at, id.to_owned());
    // 手書きの欠けた参照は保存し、check の警告を維持する。
    order.extend(
        design
            .project
            .modes
            .iter()
            .flat_map(|m| &m.order)
            .filter(|m| !design.modes.contains_key(m.as_str()))
            .cloned(),
    );
    Ok(set_mode_order(edits, &order)?)
}

/// モードの最長継続時間を書く（None で削除）。
pub(super) fn set_duration(
    edits: &mut Edits,
    design: &Design,
    mode: &str,
    duration: Option<&Quantity>,
) -> Result<(), OpError> {
    require(design, Record::Mode, mode)?;
    Ok(entities::set_mode_duration(
        edits,
        &layout::mode_file(mode),
        duration,
    )?)
}

/// モードの時刻の指定（時間帯 `when` と開始の基準 `start`）を書く。
pub(super) fn set_timing(
    edits: &mut Edits,
    design: &Design,
    mode: &str,
    when: Option<ModeWhen>,
    start: Option<&StartRef>,
) -> Result<(), OpError> {
    require(design, Record::Mode, mode)?;
    Ok(sequences::set_mode_timing(
        edits,
        &layout::mode_file(mode),
        when,
        start,
    )?)
}

/// モード表のセルを一括で書く。
pub(super) fn set_states(
    edits: &mut Edits,
    design: &Design,
    cells: &[ModeCell],
) -> Result<(), OpError> {
    cells.iter().try_for_each(|c| set_cell(edits, design, c))
}

fn set_cell(edits: &mut Edits, design: &Design, cell: &ModeCell) -> Result<(), OpError> {
    require(design, Record::Mode, &cell.mode)?;
    require(design, Record::Part, cell.part.as_str())?;
    let assign = cell.state.as_ref().map(|state| StateAssign {
        state: state.clone(),
        duty: cell.duty.clone(),
        active: cell.active,
        spare_state: cell.spare_state.clone(),
    });
    Ok(entities::set_mode_row(
        edits,
        &layout::mode_file(&cell.mode),
        &cell.part,
        cell.eclipse,
        assign.as_ref(),
    )?)
}

/// 名前付きの並びを書く（名前は ID の規則。区間は 1 つ以上・モードは存在すること。長さの次元は検査が見る）。
pub(super) fn set_sequence(
    edits: &mut Edits,
    design: &Design,
    name: &str,
    anchor: Option<&StartRef>,
    segments: &[ModeSegment],
) -> Result<(), OpError> {
    valid_id(name)?;
    if segments.is_empty() {
        return Err(OpError::invalid(format!(
            "Sequence `{name}` needs at least one segment"
        )));
    }
    for s in segments {
        require(design, Record::Mode, &s.mode)?;
    }
    Ok(sequences::set_sequence(
        edits,
        &layout::analysis_file(AnalysisSystem::Power),
        name,
        anchor,
        segments,
    )?)
}

/// 名前付きの並びを消す。無ければ拒む。
pub(super) fn remove_sequence(
    edits: &mut Edits,
    design: &Design,
    name: &str,
) -> Result<(), OpError> {
    let sequence = design
        .analysis
        .power
        .as_ref()
        .and_then(|p| p.sequence(name));
    found(sequence, Record::Sequence, name)?;
    sequences::remove_sequence(edits, &layout::analysis_file(AnalysisSystem::Power), name)?;
    Ok(())
}
