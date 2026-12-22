//! 要求の Op の解釈（ID の検査 → store の書き込み）。参照（出典・ケース・解析）の実在は適用後の `check` が見る。

use super::ids::{Record, absent, file_absent, writable_id};
use super::records::remove;
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::Requirement;
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::records::{REQUIREMENT_SECTIONS, write_record_with_sections};

/// 要求を足す（同じ ID があれば拒む）。
pub(super) fn create(
    edits: &mut Edits,
    design: &Design,
    requirement: &Requirement,
) -> Result<(), OpError> {
    absent(design, Record::Requirement, requirement.id.as_str())?;
    file_absent(
        edits,
        Record::Requirement,
        requirement.id.as_str(),
        &layout::requirement_file(requirement.id.as_str()),
    )?;
    set(edits, design, requirement)
}

pub(super) fn remove_requirement(
    edits: &mut Edits,
    design: &Design,
    id: &str,
) -> Result<(), OpError> {
    remove(
        edits,
        design,
        Record::Requirement,
        id,
        &layout::requirement_file(id),
    )?;
    // 親として指していた子からは、その ID を外す（残すと子の `ref.requirement` で計画が拒まれ、解析のための一時的な削除もできない）
    for child in design
        .requirements
        .values()
        .filter(|c| c.id.as_str() != id && c.derives_from.iter().any(|p| p.as_str() == id))
    {
        let mut pruned = child.clone();
        pruned.derives_from.retain(|p| p.as_str() != id);
        set(edits, design, &pruned)?;
    }
    Ok(())
}

pub(super) fn set(edits: &mut Edits, design: &Design, r: &Requirement) -> Result<(), OpError> {
    let id = r.id.as_str();
    writable_id(design, Record::Requirement, id)?;
    let file = layout::requirement_file(id);
    Ok(write_record_with_sections(
        edits,
        &file,
        r,
        REQUIREMENT_SECTIONS,
    )?)
}
