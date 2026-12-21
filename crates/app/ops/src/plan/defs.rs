//! 定義（属性・種別）の Op の解釈。足す・置き換える・消す・名前を変える。組み込みの定義は書き換えも削除もできない。
//! 置き換えで既存の値が合わなくなる編集は、ほかの Op と同じく計画の最後の検査（新しい error）で拒まれる。

use super::ids::{Record, already_exists, not_found};
use super::removal::{Removal, refuse};
use crate::error::OpError;
use fune_model::Design;
use fune_model::builtin;
use fune_model::check::attribute_def_problems;
use fune_model::design::{AttributeDef, KindDef, RefSite, Referent};
use fune_model::id::{clash, validate_local_name};
use fune_store::Edits;
use fune_store::layout::{self, CatalogLocation, catalog_location};
use fune_store::write::{entities, refs};

fn check_attribute(def: &AttributeDef) -> Result<(), OpError> {
    let problems = attribute_def_problems(def);
    if problems.is_empty() {
        return Ok(());
    }
    let text: Vec<String> = problems.into_iter().map(|(_, m)| m).collect();
    Err(OpError::invalid(text.join(" / ")))
}

pub(super) fn create_attribute(
    edits: &mut Edits,
    design: &Design,
    def: &AttributeDef,
) -> Result<(), OpError> {
    let id = def.id.as_str();
    new_definition_id(design, Record::Attribute, id, None)?;
    check_attribute(def)?;
    let file = layout::attribute_file(id);
    Ok(edits.create(&file, entities::new_attribute_text(&file, def)?)?)
}

/// 新しい定義（属性・種別）の ID として使えるか。プロジェクト独自のものと組み込みのどちらとも、大文字小文字を無視して
/// 重ならないこと（大文字小文字を区別しないファイルシステムで、既存の定義のファイルを上書きしないため）。
/// `renaming` は改名元（自分自身の綴りだけを変える改名は重ならない）。
fn new_definition_id(
    design: &Design,
    record: Record,
    id: &str,
    renaming: Option<&str>,
) -> Result<(), OpError> {
    let (own, builtin): (Vec<&str>, Vec<&str>) = match record {
        Record::Kind => (
            design.kinds.keys().map(|k| k.as_str()).collect(),
            builtin::kinds().keys().map(|k| k.as_str()).collect(),
        ),
        _ => (
            design.attributes.keys().map(|k| k.as_str()).collect(),
            builtin::attributes().keys().map(|k| k.as_str()).collect(),
        ),
    };
    let mut existing = own.into_iter().chain(builtin);
    if clash(existing.by_ref().filter(|e| Some(*e) != renaming), id).is_some() {
        return Err(already_exists(record, id));
    }
    Ok(())
}

/// プロジェクト独自の属性定義のファイル。組み込みなら書き換え・削除できない（`what` は動詞）。
fn own_attribute(design: &Design, id: &str, what: &str) -> Result<String, OpError> {
    if design.attributes.contains_key(id) {
        Ok(layout::attribute_file(id))
    } else if builtin::is_builtin_attribute(id) {
        Err(builtin_error("attribute", id, what))
    } else {
        Err(not_found(Record::Attribute, id))
    }
}

pub(super) fn update_attribute(
    edits: &mut Edits,
    design: &Design,
    def: &AttributeDef,
) -> Result<(), OpError> {
    let file = own_attribute(design, def.id.as_str(), "edit")?;
    check_attribute(def)?;
    edits.remove(&file)?;
    Ok(edits.create(&file, entities::new_attribute_text(&file, def)?)?)
}

pub(super) fn delete_attribute(
    edits: &mut Edits,
    design: &Design,
    id: &str,
) -> Result<(), OpError> {
    let file = own_attribute(design, id, "delete")?;
    refuse(design, Removal::Attribute, id)?;
    edits.remove(&file)?;
    Ok(())
}

pub(super) fn create_kind(
    edits: &mut Edits,
    design: &Design,
    def: &KindDef,
) -> Result<(), OpError> {
    let id = def.id.as_str();
    validate_local_name(id).map_err(|e| OpError::invalid(e.to_string()))?;
    new_definition_id(design, Record::Kind, id, None)?;
    let file = layout::kind_file(id);
    Ok(edits.create(&file, entities::new_kind_text(&file, def)?)?)
}

/// プロジェクト独自の種別定義のファイル（組み込みなら誤り）。
fn own_kind(design: &Design, id: &str, what: &str) -> Result<String, OpError> {
    if design.kinds.contains_key(id) {
        Ok(layout::kind_file(id))
    } else if builtin::is_builtin_kind(id) {
        Err(builtin_error("kind", id, what))
    } else {
        Err(not_found(Record::Kind, id))
    }
}

pub(super) fn update_kind(
    edits: &mut Edits,
    design: &Design,
    def: &KindDef,
) -> Result<(), OpError> {
    let file = own_kind(design, def.id.as_str(), "edit")?;
    edits.remove(&file)?;
    Ok(edits.create(&file, entities::new_kind_text(&file, def)?)?)
}

pub(super) fn delete_kind(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    let file = own_kind(design, id, "delete")?;
    refuse(design, Removal::Kind, id)?;
    edits.remove(&file)?;
    Ok(())
}

/// 属性の名前を変える。参照の書き換えは store（`refs::rename_attribute`）。
pub(super) fn rename_attribute(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    own_attribute(design, id, "rename")?;
    validate_local_name(to).map_err(|e| OpError::invalid(e.to_string()))?;
    new_definition_id(design, Record::Attribute, to, Some(id))?;
    refuse_shared_users(
        "attribute",
        id,
        design.references(Referent::Attribute(id)),
        design,
    )?;
    Ok(refs::rename_attribute(edits, design, id, to)?)
}

/// 種別の名前を変える。参照の書き換えは store（`refs::rename_kind`）。
pub(super) fn rename_kind(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    own_kind(design, id, "rename")?;
    validate_local_name(to).map_err(|e| OpError::invalid(e.to_string()))?;
    new_definition_id(design, Record::Kind, to, Some(id))?;
    refuse_shared_users("kind", id, design.references(Referent::Kind(id)), design)?;
    Ok(refs::rename_kind(edits, design, id, to)?)
}

/// 共有カタログの品（読み取り専用）が使っていれば、書き換えられないので名前の変更を拒む。
pub(super) fn refuse_shared_users(
    what: &str,
    id: &str,
    sites: Vec<RefSite>,
    design: &Design,
) -> Result<(), OpError> {
    let shared: Vec<&str> = sites
        .iter()
        .filter_map(|site| match site {
            RefSite::CatalogKind { item }
            | RefSite::CatalogAttribute { item }
            | RefSite::CatalogValueSource { item, .. }
            | RefSite::CatalogItemSource { item }
            | RefSite::CatalogItemDatasheet { item } => Some(item.as_str()),
            _ => None,
        })
        .filter(|item| {
            !matches!(
                catalog_location(design, item),
                CatalogLocation::Local { .. }
            )
        })
        .collect();
    if shared.is_empty() {
        return Ok(());
    }
    Err(OpError::invalid(format!(
        "The {what} `{id}` is used by shared catalog items ({}), which are read-only, so it cannot be renamed. \
         Change the shared catalog first",
        shared.join(", ")
    )))
}

fn builtin_error(what: &str, id: &str, verb: &str) -> OpError {
    OpError::invalid(format!(
        "Cannot {verb} built-in {what} `{id}` (only project-defined ones can be changed)"
    ))
}
