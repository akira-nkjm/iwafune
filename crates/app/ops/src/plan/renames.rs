//! ネット・ハーネス・解析ケース・出典・マヌーバの名前の変更の Op の解釈（前提の確認 → store の書き換え）。
//! ID の規則と大文字小文字を無視した一意性は `ids::new_id`（モード・ネットと同じ）。参照の所在は model の索引
//! （`Design::references`）で、書き換えは `fune_store::write::refs`。名前の変更で参照が残るとすれば、それは索引の漏れ
//! （`tests/rename_records.rs` が、変更後に旧い ID の参照が無いことを 5 つのエンティティで確かめる）。

use super::defs::refuse_shared_users;
use super::ids::{Record, new_id, require};
use super::records::writable_source;
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::Referent;
use fune_store::Edits;
use fune_store::write::refs;

/// ネットの名前を変える。
pub(super) fn rename_net(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    require(design, Record::Net, id)?;
    new_id(design, Record::Net, to)?;
    Ok(refs::rename_net(edits, design, id, to)?)
}

/// ハーネス区間の名前を変える。
pub(super) fn rename_harness(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    require(design, Record::Harness, id)?;
    new_id(design, Record::Harness, to)?;
    Ok(refs::rename_harness(edits, design, id, to)?)
}

/// 解析ケースの名前を変える。
pub(super) fn rename_case(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    require(design, Record::Case, id)?;
    new_id(design, Record::Case, to)?;
    Ok(refs::rename_case(edits, design, id, to)?)
}

/// マヌーバの名前を変える。
pub(super) fn rename_maneuver(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    require(design, Record::Maneuver, id)?;
    new_id(design, Record::Maneuver, to)?;
    Ok(refs::rename_maneuver(edits, design, id, to)?)
}

pub(super) fn rename_source(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    to: &str,
) -> Result<(), OpError> {
    writable_source(design, id)?;
    require(design, Record::Source, id)?;
    new_id(design, Record::Source, to)?;
    refuse_shared_users(
        "source",
        id,
        design.references(Referent::Source(id)),
        design,
    )?;
    Ok(refs::rename_source(edits, design, id, to)?)
}
