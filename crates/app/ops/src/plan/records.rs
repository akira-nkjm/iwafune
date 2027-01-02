//! 解析ケース・出典・ハーネス・マヌーバの Op の解釈（ID の検査 → store の書き込み）。

use super::ids::{Record, absent, file_absent, found, require, writable_id};
use super::removal::{Removal, refuse};
use super::subdir::{move_file, placed_file};
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::provenance::keep_provenance;
use fune_model::design::{Case, Harness, Maneuver, Source};
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::records::{MANEUVER_SECTIONS, write_record, write_record_with_sections};

/// 解析ケースを書く（`case.id` が対象）。
pub(super) fn set_case(edits: &mut Edits, design: &Design, case: &Case) -> Result<(), OpError> {
    let id = case.id.as_str();
    writable_id(design, Record::Case, id)?;
    Ok(write_record(edits, &layout::case_file(id), case)?)
}

pub(super) fn remove_case(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    refuse(design, Removal::Case, id)?;
    remove(edits, design, Record::Case, id, &layout::case_file(id))
}

pub(super) fn remove_source(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    writable_source(design, id)?;
    refuse(design, Removal::Source, id)?;
    remove(
        edits,
        design,
        Record::Source,
        id,
        &layout::source_file(design, id),
    )
}

/// ハーネス区間を書く（`harness.id` が対象）。
pub(super) fn set_harness(
    edits: &mut Edits,
    design: &Design,
    harness: &Harness,
) -> Result<(), OpError> {
    let id = harness.id.as_str();
    writable_id(design, Record::Harness, id)?;
    Ok(write_record(edits, &layout::harness_file(id), harness)?)
}

pub(super) fn remove_harness(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    remove(
        edits,
        design,
        Record::Harness,
        id,
        &layout::harness_file(id),
    )
}

/// マヌーバを足す（同じ ID があれば拒む）。
pub(super) fn create_maneuver(
    edits: &mut Edits,
    design: &Design,
    maneuver: &Maneuver,
) -> Result<(), OpError> {
    absent(design, Record::Maneuver, maneuver.id.as_str())?;
    file_absent(
        edits,
        Record::Maneuver,
        maneuver.id.as_str(),
        &layout::maneuver_file(maneuver.id.as_str()),
    )?;
    set_maneuver(edits, design, maneuver)
}

/// 共有カタログの出典（`<カタログ名>/<ID>`）は読み取り専用（共有カタログのリポジトリで直す）。
pub(super) fn writable_source(design: &Design, id: &str) -> Result<(), OpError> {
    match design.shared_catalog_of(id) {
        Some(c) => Err(OpError::invalid(format!(
            "Source `{id}` belongs to shared catalog `{}`, so it cannot be edited from this project. Open a PR on the shared catalog repository",
            c.name
        ))),
        None => Ok(()),
    }
}

/// 出典を書く。既にあれば今のファイルに、無ければ `dir`（`sources/` からの相対。省けば直下）の下に作る。
pub(super) fn set_source(
    edits: &mut Edits,
    design: &Design,
    source: &Source,
    dir: Option<&str>,
) -> Result<(), OpError> {
    let id = source.id.as_str();
    writable_source(design, id)?;
    writable_id(design, Record::Source, id)?;
    let current = design
        .sources
        .contains_key(id)
        .then(|| layout::source_file(design, id));
    let hint = format!("fune source mv {id} <DIR>");
    let file = placed_file(
        layout::SOURCES_DIR,
        current.as_deref(),
        dir,
        id,
        (&format!("Source `{id}`"), &hint),
    )?;
    Ok(write_record(edits, &file, source)?)
}

/// 出典を別のディレクトリへ移す（ID は変わらないので、参照は書き換えない）。
pub(super) fn move_source(
    edits: &mut Edits,
    design: &Design,
    id: &str,
    dir: &str,
) -> Result<(), OpError> {
    writable_source(design, id)?;
    require(design, Record::Source, id)?;
    let file = layout::source_file(design, id);
    move_file(
        edits,
        &format!("Source `{id}`"),
        &file,
        layout::SOURCES_DIR,
        id,
        dir,
    )
}

pub(super) fn set_maneuver(
    edits: &mut Edits,
    design: &Design,
    m: &Maneuver,
) -> Result<(), OpError> {
    let id = m.id.as_str();
    writable_id(design, Record::Maneuver, id)?;
    let file = layout::maneuver_file(id);
    // 全欄を書き直す編集は量の出典（`from`）を持てないので、値を変えていない量の出典は今のマヌーバから引き継ぐ
    let kept;
    let m = match design.maneuvers.get(id) {
        Some(old) => {
            kept = keep_provenance(old, m);
            &kept
        }
        None => m,
    };
    Ok(write_record_with_sections(
        edits,
        &file,
        m,
        MANEUVER_SECTIONS,
    )?)
}

/// マヌーバを消し、それを `after` にしていたマヌーバを、消したマヌーバの `after` につなぎ直す。
pub(super) fn remove_maneuver(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    let gone = found(design.maneuvers.get(id), Record::Maneuver, id)?;
    // 前のマヌーバ（`after`）は下でつなぎ直す。つなぎ直せない参照（設計とフェーズの軌道の `maneuver`）があれば消さない
    // （表 `removal` は `after` を数えない）
    refuse(design, Removal::Maneuver, id)?;
    edits.remove(&layout::maneuver_file(id))?;
    // 消すマヌーバが自分を `after` にしている（自己参照）と、後続へ消えた ID を渡してしまうので、そのときは外す
    let inherited = gone.after.clone().filter(|a| a != id);
    for m in design
        .maneuvers
        .values()
        .filter(|m| m.after.as_deref() == Some(id) && m.id.as_str() != id)
    {
        let relinked = Maneuver {
            after: inherited.clone(),
            ..m.clone()
        };
        let file = layout::maneuver_file(m.id.as_str());
        write_record_with_sections(edits, &file, &relinked, MANEUVER_SECTIONS)?;
    }
    Ok(())
}

/// 記録のファイルを消す（無ければ拒む）。
pub(super) fn remove(
    edits: &mut Edits,
    design: &Design,
    record: Record,
    id: &str,
    file: &str,
) -> Result<(), OpError> {
    require(design, record, id)?;
    edits.remove(file)?;
    Ok(())
}
