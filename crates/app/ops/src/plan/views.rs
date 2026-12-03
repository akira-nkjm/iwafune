//! 図の配置（`view/<図>.toml`。見た目だけ）の Op の解釈: ノードの位置・線の経路・リセット。
//! 経路の形（直交・端子の位置）は検査（`view.route`・`view.port_offset`）が見るので、形の悪い経路は計画の最後の検査で拒まれる。

use super::ids::valid_id;
use crate::error::OpError;
use crate::op::ViewNodePos;
use fune_model::design::{ViewEdge, ViewNode};
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::entities;

/// 図のノードの位置と大きさを一括で書く（`remove` は消す）。
pub(super) fn set_layout(
    edits: &mut Edits,
    view: &str,
    nodes: &[ViewNodePos],
    remove: &[String],
) -> Result<(), OpError> {
    valid_id(view)?;
    if nodes
        .iter()
        .map(|n| n.id.as_str())
        .chain(remove.iter().map(String::as_str))
        .any(str::is_empty)
    {
        return Err(OpError::invalid("The node id is empty"));
    }
    let rows: Vec<(String, ViewNode)> = nodes
        .iter()
        .map(|n| {
            (
                n.id.clone(),
                ViewNode {
                    x: n.x,
                    y: n.y,
                    w: n.w,
                    h: n.h,
                },
            )
        })
        .collect();
    Ok(entities::set_view_nodes(
        edits,
        &layout::view_file(view),
        &rows,
        remove,
    )?)
}

/// 線の経路と表示上の端点側を書く。
pub(super) fn set_edge(
    edits: &mut Edits,
    view: &str,
    key: &str,
    edge: &ViewEdge,
) -> Result<(), OpError> {
    validate_edge_key(view, key)?;
    Ok(entities::set_view_edge(
        edits,
        &layout::view_file(view),
        key,
        Some(edge),
    )?)
}

/// 線を自動経路に戻す。
pub(super) fn unset_edge(edits: &mut Edits, view: &str, key: &str) -> Result<(), OpError> {
    validate_edge_key(view, key)?;
    Ok(entities::set_view_edge(
        edits,
        &layout::view_file(view),
        key,
        None,
    )?)
}

/// 図の全ノード位置・経路をリセットする。
pub(super) fn reset(edits: &mut Edits, view: &str) -> Result<(), OpError> {
    valid_id(view)?;
    Ok(entities::reset_view(edits, &layout::view_file(view))?)
}

/// 図のファイル名と線のキー。
fn validate_edge_key(view: &str, key: &str) -> Result<(), OpError> {
    valid_id(view)?;
    if key.is_empty() {
        return Err(OpError::invalid("The edge key is empty"));
    }
    Ok(())
}
