//! カタログ品の Op の解釈。書き換えられるのはこのプロジェクトの `catalog/`（`[[catalog]] path = …`）だけで、
//! 共有カタログ（`git = …`）の品は読み取り専用（部品での上書きか、共有カタログへの PR を案内する）。

use super::attr::{AttrTarget, unset_attr, write_attr};
use super::ids::{Record, found, new_among, require};
use super::subdir::{move_file, parse_dir};
use crate::error::OpError;
use fune_model::design::{CatalogField, CatalogItem, CatalogRef, Maturity};
use fune_model::id::Id;
use fune_model::resolve::Origin;
use fune_model::value::{Authored, Provenance, Value};
use fune_model::{Design, resolve};
use fune_store::Edits;
use fune_store::layout::{CatalogLocation, catalog_item_dir, catalog_location, file_in_dir};
use fune_store::write::{catalog as wcatalog, refs};
use std::collections::BTreeMap;

/// カタログ品を足す Op（`CreateCatalogItem`）の欄。
pub(super) struct NewItem<'a> {
    pub id: &'a str,
    pub kind: &'a str,
    pub label: &'a Option<String>,
    pub label_en: &'a Option<String>,
    pub maturity: &'a Option<Maturity>,
    pub copy_from_part: &'a Option<String>,
    pub dir: Option<&'a str>,
}

/// 属性の値を書く（`state` があれば状態ごとの値の 1 セル）。
pub(super) fn set_value(
    edits: &mut Edits,
    design: &Design,
    item: &str,
    attr: &str,
    state: Option<&str>,
    value: &Value,
    from: Option<Provenance>,
) -> Result<(), OpError> {
    let (reference, file) = existing(design, item)?;
    let current = &design.catalog[&reference];
    let target = AttrTarget {
        file: &file,
        current: current.attr.get(attr),
        states: design.kind_states(current.kind.as_str()),
        owner: &reference,
    };
    write_attr(edits, design, target, attr, state, value, from)
}

/// 属性の値を消す。
pub(super) fn unset_value(
    edits: &mut Edits,
    design: &Design,
    item: &str,
    attr: &str,
    state: Option<&str>,
) -> Result<(), OpError> {
    let (reference, file) = existing(design, item)?;
    unset_attr(edits, &file, &reference, attr, state)
}

/// 型付きのフィールドを書く。
pub(super) fn set_field(
    edits: &mut Edits,
    design: &Design,
    item: &str,
    field: &CatalogField,
) -> Result<(), OpError> {
    let (_, file) = existing(design, item)?;
    Ok(wcatalog::set_catalog_field(edits, &file, field)?)
}

/// 古い Op でカタログ名を省いた場合の互換処理。
fn qualify(design: &Design, text: &str) -> Result<CatalogRef, OpError> {
    design.qualify_catalog_ref(text).ok_or_else(|| {
        OpError::invalid("fune.toml has no catalog for this project ([[catalog]] path = …)")
    })
}

/// 書き換えられるカタログ品の（ファイル, カタログのディレクトリ）。
fn writable(design: &Design, reference: &str) -> Result<(String, String), OpError> {
    match catalog_location(design, reference) {
        CatalogLocation::Local { file, base } => Ok((file, base)),
        CatalogLocation::Shared { source } => Err(OpError::invalid(format!(
            "`{reference}` is an item of shared catalog `{source}`, so it cannot be edited from this project. \
             Override the value on a part (fune set <part>.<attribute> …) or open a PR on the shared catalog repository"
        ))),
        CatalogLocation::Unknown => Err(OpError::invalid(format!(
            "`{reference}` must be `<catalog>/<id>`, and the catalog must be one in [[catalog]] of fune.toml"
        ))),
    }
}

/// 既にあり、書き換えられるカタログ品（参照, ファイル）。
fn existing(design: &Design, text: &str) -> Result<(CatalogRef, String), OpError> {
    let reference = qualify(design, text)?;
    // 共有カタログの品は読み込まれていなくても「読み取り専用」と答える（NotFound より先に）。
    let (file, _) = writable(design, &reference)?;
    require(design, Record::CatalogItem, &reference)?;
    Ok((reference, file))
}

/// 新しいカタログ品の（参照, ファイル）。ファイルは `dir`（カタログのディレクトリからの名前の列）の下。
/// 参照として使えるか（ID の規則と、同じカタログの中での大文字小文字を無視した一意性）を確かめる。
fn new_ref(design: &Design, text: &str, dir: &[String]) -> Result<(CatalogRef, String), OpError> {
    let reference = qualify(design, text)?;
    let (source, id) = CatalogRef::split(&reference)
        .ok_or_else(|| OpError::invalid(format!("`{reference}` must be `<catalog>/<id>`")))?;
    let same_source = design
        .catalog
        .keys()
        .filter_map(|k| CatalogRef::split(k).filter(|(s, _)| *s == source))
        .map(|(_, i)| i);
    new_among(
        same_source,
        id,
        &format!("{} `{reference}`", Record::CatalogItem.what()),
    )?;
    let (_, base) = writable(design, &reference)?;
    let file = file_in_dir(&base, dir, id);
    Ok((reference, file))
}

pub(super) fn create(edits: &mut Edits, design: &Design, new: NewItem) -> Result<(), OpError> {
    let NewItem {
        id,
        kind,
        label,
        label_en,
        maturity,
        copy_from_part,
        dir,
    } = new;
    let dirs = parse_dir(dir)?;
    let (reference, file) = new_ref(design, id, &dirs)?;
    found(design.kind(kind), Record::Kind, kind)?;
    let mut item = CatalogItem {
        id: reference,
        kind: Id::new(kind),
        label: label.clone(),
        label_en: label_en.clone(),
        manufacturer: None,
        part_number: None,
        maturity: *maturity,
        tags: Vec::new(),
        datasheet: None,
        source: None,
        attr: BTreeMap::new(),
        ports: BTreeMap::new(),
    };
    if let Some(part) = copy_from_part {
        promote(design, part, &mut item)?;
    }
    Ok(edits.create(&file, wcatalog::new_catalog_text(&item))?)
}

/// 部品の今の値（カタログ値＋上書き。既定値で埋めたものは除く）とポートの雛形をカタログ品に写す。
fn promote(design: &Design, part_id: &str, item: &mut CatalogItem) -> Result<(), OpError> {
    let part = found(design.parts.get(part_id), Record::Part, part_id)?;
    let resolved = resolve(design);
    let rp = found(resolved.parts.get(part_id), Record::Part, part_id)?;
    // 形が誤っていて読めない値は、黙って落とした品を作らず断る
    if let Some((attr, _)) = rp.attr.iter().find(|(_, v)| v.malformed) {
        return Err(OpError::invalid(format!(
            "Attribute `{attr}` of part `{part_id}` is written but cannot be read (see `value.syntax` in `fune check`), so it cannot be copied to the catalog item. Fix the value first"
        )));
    }
    let old = part.catalog.as_ref().and_then(|c| design.catalog.get(c));
    // 出典のない上書きがあれば、品の `source`（出典の無い値すべての既定）は引き継げない（上書きの根拠が上がってしまう）。
    // そのときはカタログ由来の値へ品の出典を直接書いて、根拠を変えない。
    let default_source = old.and_then(|c| c.source.as_deref());
    let keep_default = rp.attr.values().all(|v| {
        v.origin != Origin::Override || v.from.as_ref().is_some_and(|f| f.source.is_some())
    });
    for (attr, value) in &rp.attr {
        let written = matches!(value.origin, Origin::Catalog | Origin::Override);
        if let (true, Some(v)) = (written, &value.authored) {
            let mut authored = Authored {
                value: v.clone(),
                from: value.from.clone(),
            };
            if let (false, Origin::Catalog, Some(source)) =
                (keep_default, value.origin, default_source)
            {
                fill_source(&mut authored, source);
            }
            item.attr.insert(Id::new(attr), authored);
        }
    }
    item.ports = rp
        .ports
        .iter()
        .filter_map(|(name, port)| port.kind.map(|k| (name.clone(), k)))
        .collect();
    item.source = old.and_then(|c| c.source.clone()).filter(|_| keep_default);
    item.manufacturer = old.and_then(|c| c.manufacturer.clone());
    item.part_number = old.and_then(|c| c.part_number.clone());
    item.datasheet = old.and_then(|c| c.datasheet.clone());
    item.label = item
        .label
        .clone()
        .or_else(|| part.label.clone())
        .or_else(|| old.and_then(|c| c.label.clone()));
    item.maturity = item.maturity.or(rp.maturity).or(Some(Maturity::New));
    Ok(())
}

/// 出典のない値（と状態別の各セル）に `source` を書く（出典の `at`・`note` はそのまま）。
fn fill_source(authored: &mut Authored<Value>, source: &str) {
    fn fill(from: &mut Option<Provenance>, source: &str) {
        let from = from.get_or_insert_with(Provenance::default);
        from.source.get_or_insert_with(|| source.to_string());
    }
    match &mut authored.value {
        // 状態別の値は外側の出典を書けない（各セルが持つ）
        Value::ByState(cells) => {
            for cell in cells.values_mut() {
                fill(&mut cell.from, source);
            }
        }
        _ => fill(&mut authored.from, source),
    }
}

pub(super) fn remove(edits: &mut Edits, design: &Design, id: &str) -> Result<(), OpError> {
    let (reference, file) = existing(design, id)?;
    let users = design.catalog_users(&reference);
    if !users.is_empty() {
        return Err(OpError::invalid(format!(
            "Catalog item `{reference}` is referenced by {} and cannot be deleted. Re-point the references first",
            users.join(", ")
        )));
    }
    edits.remove(&file)?;
    Ok(())
}

pub(super) fn rename(
    edits: &mut Edits,
    design: &Design,
    from: &str,
    to: &str,
) -> Result<(), OpError> {
    let (from_ref, from_file) = existing(design, from)?;
    // 同じカタログの中の名前の変更はディレクトリを変えない
    let same_dir = CatalogRef::split(&from_ref).map(|(s, _)| s)
        == CatalogRef::split(&qualify(design, to)?).map(|(s, _)| s);
    let dirs = if same_dir {
        catalog_item_dir(design, &from_ref)
    } else {
        Vec::new()
    };
    let (to_ref, to_file) = new_ref(design, to, &dirs)?;
    Ok(refs::rename_catalog(
        edits,
        design,
        (&from_ref, &from_file),
        (&to_ref, &to_file),
    )?)
}

/// カタログ品を別のディレクトリへ移す（ID は変わらないので、参照は書き換えない）。
pub(super) fn mv(edits: &mut Edits, design: &Design, item: &str, dir: &str) -> Result<(), OpError> {
    let (reference, file) = existing(design, item)?;
    let (_, base) = writable(design, &reference)?;
    let (_, id) = CatalogRef::split(&reference)
        .ok_or_else(|| OpError::invalid(format!("`{reference}` must be `<catalog>/<id>`")))?;
    move_file(edits, &format!("`{reference}`"), &file, &base, id, dir)
}
