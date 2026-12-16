//! カタログの出所の Op の解釈（fune.toml の `[[catalog]]`。docs/model.md §12）。共有カタログ（`git = …`。`CreateCatalogSource`）と
//! このプロジェクトの中のカタログ（`path = …`。`CreateLocalCatalog`）を足し、`RemoveCatalogSource` はどちらも外す
//! （ローカルのカタログは、品が 1 つも無いときだけ。ファイルを残して出所だけ外すと品が読めなくなるため）。
//! 取得と catalog.lock は `fune catalog fetch`（service の `shared_catalog`）の仕事で、ここでは触らない。

use super::ids::{Record, found};
use super::removal::{Removal, refuse};
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::CatalogRef;
use fune_model::design::CatalogSource;
use fune_model::id::{clash, validate_entity_id};
use fune_store::Edits;
use fune_store::layout::parse_local_catalog_path;
use fune_store::write::project::{add_catalog_source, remove_catalog_source};

pub(super) fn add(
    edits: &mut Edits,
    design: &Design,
    name: &str,
    git: &str,
    rev: Option<&str>,
) -> Result<(), OpError> {
    new_catalog_name(design, name)?;
    if git.trim().is_empty() {
        return Err(OpError::invalid(
            "The git URL of the shared catalog is empty",
        ));
    }
    if rev.is_some_and(|r| r.trim().is_empty()) {
        return Err(OpError::invalid(
            "rev is empty (omit rev to use the default branch)",
        ));
    }
    let source = CatalogSource {
        name: name.to_owned(),
        path: None,
        git: Some(git.to_owned()),
        rev: rev.map(str::to_owned),
    };
    Ok(add_catalog_source(edits, &source)?)
}

/// 新しいカタログの名前として使えるか（ID の規則と、既にあるカタログ（`path` のものも）との大文字小文字を無視した一意性）。
/// **カタログの名前の検査はここだけ**（共有・ローカルの追加が使う）。
fn new_catalog_name(design: &Design, name: &str) -> Result<(), OpError> {
    validate_entity_id(name).map_err(|e| OpError::invalid(format!("Invalid catalog name: {e}")))?;
    let names = design.project.catalogs.iter().map(|c| c.name.as_str());
    if let Some(existing) = clash(names, name) {
        return Err(OpError::exists(format!("Catalog `{existing}`")));
    }
    Ok(())
}

/// このプロジェクトの中のカタログを足す。置き場所の読み方（規則・予約された場所・ほかのカタログとの入れ子）は
/// `fune_store::layout::parse_local_catalog_path`。ディレクトリは作らない（品を足すとき作られる）。
pub(super) fn add_local(
    edits: &mut Edits,
    design: &Design,
    name: &str,
    path: &str,
) -> Result<(), OpError> {
    new_catalog_name(design, name)?;
    let path = parse_local_catalog_path(design, path).map_err(OpError::invalid)?;
    let source = CatalogSource {
        name: name.to_owned(),
        path: Some(path),
        git: None,
        rev: None,
    };
    Ok(add_catalog_source(edits, &source)?)
}

pub(super) fn remove(edits: &mut Edits, design: &Design, name: &str) -> Result<(), OpError> {
    let source = found(
        design.project.catalogs.iter().find(|c| c.name == name),
        Record::Catalog,
        name,
    )?;
    if let Some(dir) = source.local_dir() {
        // 読めなかった（設計に載らない）品のファイルも数える（外すと `layout.unknown_file` になるため）
        let prefix = format!("{}/", dir.trim_end_matches('/'));
        let loaded = design
            .catalog
            .keys()
            .filter(|r| CatalogRef::split(r).is_some_and(|(s, _)| s == name))
            .count();
        let files = edits
            .files()
            .paths()
            .filter(|p| p.starts_with(&prefix) && p.ends_with(".toml"))
            .count();
        let items = loaded.max(files);
        if items > 0 {
            return Err(OpError::invalid(format!(
                "Catalog `{name}` (path = \"{dir}\") still holds {items} item(s), so it cannot be removed. \
                 Remove the items first (fune catalog rm), because their files would otherwise stay unread"
            )));
        }
    }
    refuse(design, Removal::CatalogSource, name)?;
    remove_catalog_source(edits, name)?;
    Ok(())
}
