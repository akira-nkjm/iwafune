//! カタログ品の編集の文字列 → Op（`fune catalog set local/rw_10mNms mass "620 g"` → `SetCatalogValue` など）。
//! 入口は `edit::{set_op, unset_op}`（`SetText.item`・`UnsetText.item` があるときここに振り分ける）。
//! 属性の値の読み方は部品と同じ（`text::attr_value`）。フィールド名（`fune_model::design::CatalogFieldName`）は `SetCatalogField` にする。
//! 共有カタログの出所を足す引数（`fune catalog source add`）→ `CreateCatalogSource`、ローカルのカタログ（`add-local`）→ `CreateLocalCatalog` も持つ（[`catalog_source_add_op`]・[`catalog_local_add_op`]）。

use super::text::{AttrSlot, SetText, attr_value, given, invalid, list_from_text, maturity};
use crate::dto::{CatalogLocalAddText, CatalogSourceAddText};
use crate::error::Result;
use crate::preview::snapshot_with;
use crate::workspace::Workspace;
use fune_model::design::{CatalogField, CatalogFieldName, CatalogRef};
use fune_model::path::{AttrPath, parse_catalog_attr};
use fune_ops::Op;

/// カタログ品の入力に省略されたカタログ名を補う。
/// ローカルカタログが無い場合は元の値を保ち、計画時の診断とその順番を保つ。
pub fn catalog_item_ref(ws: &Workspace, text: &str, ops: &[Op]) -> Result<CatalogRef> {
    if !CatalogRef::is_unqualified(text) {
        return Ok(text.into());
    }
    let snapshot = snapshot_with(ws, ops)?;
    Ok(snapshot
        .design
        .qualify_catalog_ref(text)
        .unwrap_or_else(|| text.into()))
}

/// 品の中のパス（`mass`・`power.on`・`label`）→ 属性と状態。品のパラメーターパス（`local/rw_10mNms.power.on`。
/// `CatalogItemView.paths` の値で、GUI はこれを送る）も受け、品が `item` と違えば拒む。読み方は `fune_model::path`。
/// 品の比べ方はカタログ名を補った形で行う（片方だけ名前が付いていても同じ品。補い方は [`catalog_item_ref`]）。
fn item_path(ws: &Workspace, item: &str, path: &str, ops: &[Op]) -> Result<AttrPath> {
    match parse_catalog_attr(path) {
        Ok((owner, p)) => {
            if owner == item || *catalog_item_ref(ws, item, ops)? == *owner {
                Ok(p)
            } else {
                Err(invalid(format!(
                    "`{path}` is a path of catalog item `{owner}` (the item being edited is `{item}`)"
                )))
            }
        }
        Err(_) => AttrPath::parse(path).map_err(invalid),
    }
}

/// フィールド名（`CatalogFieldName`）なら、そのフィールド。状態の付いたパスはフィールドではない。
fn field_name(p: &AttrPath) -> Option<CatalogFieldName> {
    match p.state {
        Some(_) => None,
        None => p.attr.parse().ok(),
    }
}

/// `fune catalog set <品> <属性[.状態] | フィールド> <値>`。`t.path` は品の中のパス。
pub(super) fn catalog_set_op(ws: &Workspace, item: &str, t: &SetText) -> Result<Op> {
    let path = item_path(ws, item, &t.path, &t.ops)?;
    if let Some(name) = field_name(&path) {
        let field = catalog_field(name, Some(&t.value))?;
        let item = catalog_item_ref(ws, item, &t.ops)?.to_string();
        return Ok(Op::SetCatalogField { item, field });
    }
    let AttrPath { attr, state } = path;
    let value = attr_value(ws, &attr, AttrSlot::of(state.as_deref()), t)?;
    let from = t.provenance();
    Ok(Op::SetCatalogValue {
        item: catalog_item_ref(ws, item, &t.ops)?.to_string(),
        attr,
        state,
        value,
        from,
    })
}

/// `fune catalog unset <品> <属性[.状態] | フィールド>`。
pub(super) fn catalog_unset_op(ws: &Workspace, item: &str, path: &str) -> Result<Op> {
    let path = item_path(ws, item, path, &[])?;
    if let Some(name) = field_name(&path) {
        let field = catalog_field(name, None)?;
        let item = catalog_item_ref(ws, item, &[])?.to_string();
        return Ok(Op::SetCatalogField { item, field });
    }
    let AttrPath { attr, state } = path;
    Ok(Op::UnsetCatalogValue {
        item: catalog_item_ref(ws, item, &[])?.to_string(),
        attr,
        state,
    })
}

/// フィールドと打った文字列 → 型付きのフィールド（`text` が None なら消す。`kind` は消せない）。
fn catalog_field(name: CatalogFieldName, text: Option<&str>) -> Result<CatalogField> {
    let owned = text.map(str::to_owned);
    Ok(match name {
        CatalogFieldName::Kind => CatalogField::Kind(
            owned.ok_or_else(|| invalid("Cannot unset the kind of a catalog item"))?,
        ),
        CatalogFieldName::Label => CatalogField::Label(owned),
        CatalogFieldName::LabelEn => CatalogField::LabelEn(owned),
        CatalogFieldName::Manufacturer => CatalogField::Manufacturer(owned),
        CatalogFieldName::PartNumber => CatalogField::PartNumber(owned),
        CatalogFieldName::Tags => CatalogField::Tags(text.map(list_from_text).unwrap_or_default()),
        CatalogFieldName::Datasheet => CatalogField::Datasheet(owned),
        CatalogFieldName::Source => CatalogField::Source(owned),
        CatalogFieldName::Maturity => CatalogField::Maturity(text.map(maturity).transpose()?),
    })
}

/// `fune catalog source add <名前> --git <URL> [--rev <rev>]` → `CreateCatalogSource`。**この引数の読み方はここだけ**
/// （前後の空白を除き、空の `rev` は省いたのと同じ）。名前の規則・重複・空の URL は適用のときに fune-ops が拒む。
pub fn catalog_source_add_op(t: &CatalogSourceAddText) -> Op {
    Op::CreateCatalogSource {
        name: t.name.trim().to_owned(),
        git: t.git.trim().to_owned(),
        rev: given(&t.rev).map(str::to_owned),
    }
}

/// `fune catalog source add-local <名前> --path <ディレクトリ>` → `CreateLocalCatalog`（前後の空白を除く。**この引数の読み方はここだけ**。
/// 名前の規則・重複・置き場所の規則は適用のときに fune-ops が拒む）。
pub fn catalog_local_add_op(t: &CatalogLocalAddText) -> Op {
    Op::CreateLocalCatalog {
        name: t.name.trim().to_owned(),
        path: t.path.trim().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// カタログ品のフィールドの名前（`CatalogFieldName::NAMES`）は、どれも読めて同じ名前の型付きのフィールドになる。
    #[test]
    fn every_catalog_field_name_reads_back_to_the_same_name() {
        for &name in CatalogFieldName::ALL {
            let text = if name == CatalogFieldName::Maturity {
                "modified"
            } else {
                "text"
            };
            assert_eq!(catalog_field(name, Some(text)).unwrap().key(), name);
            if name != CatalogFieldName::Kind {
                assert_eq!(catalog_field(name, None).unwrap().key(), name);
            }
        }
        assert!(catalog_field(CatalogFieldName::Kind, None).is_err());
        assert!(catalog_field(CatalogFieldName::Maturity, Some("brand_new")).is_err());
    }

    /// タグはカンマ区切り（空白を除き、空の語は捨てる）。書いた順を保ち、消すと空になる。
    #[test]
    fn tags_are_read_as_a_comma_list_in_written_order() {
        let tags = |text| catalog_field(CatalogFieldName::Tags, text).unwrap();
        assert_eq!(
            tags(Some("flight_proven, 国産 ,,b")),
            CatalogField::Tags(vec!["flight_proven".into(), "国産".into(), "b".into()])
        );
        assert_eq!(tags(None), CatalogField::Tags(vec![]));
    }

    #[test]
    fn item_paths_and_parameter_paths_give_the_same_op() {
        let ws = Workspace::open(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"),
        )
        .unwrap();
        let item = "local/rw_10mNms";
        for (short, full) in [
            ("power.peak", "local/rw_10mNms.power.peak"),
            ("hk_rate", "local/rw_10mNms.hk_rate"),
            ("label_en", "local/rw_10mNms.label_en"),
        ] {
            assert_eq!(
                catalog_unset_op(&ws, item, short).unwrap(),
                catalog_unset_op(&ws, item, full).unwrap()
            );
        }
        assert!(matches!(
            catalog_unset_op(&ws, item, "label_en").unwrap(),
            Op::SetCatalogField {
                field: CatalogField::LabelEn(None),
                ..
            }
        ));
        assert_eq!(
            catalog_unset_op(&ws, "rw_10mNms", "label_en").unwrap(),
            catalog_unset_op(&ws, item, "label_en").unwrap()
        );
        let text = SetText {
            path: "label_en".into(),
            value: "Updated label".into(),
            ..Default::default()
        };
        assert_eq!(
            catalog_set_op(&ws, "rw_10mNms", &text).unwrap(),
            catalog_set_op(&ws, item, &text).unwrap()
        );
        // 状態の付いたパスはフィールドではない（属性 `label` の状態として読む）
        assert!(matches!(
            catalog_unset_op(&ws, item, "label.on").unwrap(),
            Op::UnsetCatalogValue { .. }
        ));
        // 片方だけカタログ名がついていても同じ品（省いた側は最初のローカルカタログで補う）
        assert_eq!(
            catalog_unset_op(&ws, "rw_10mNms", "local/rw_10mNms.power.peak").unwrap(),
            catalog_unset_op(&ws, item, "power.peak").unwrap()
        );
        let text = SetText {
            path: "local/rw_10mNms.label_en".into(),
            value: "Updated label".into(),
            ..Default::default()
        };
        assert_eq!(
            catalog_set_op(&ws, "rw_10mNms", &text).unwrap(),
            catalog_set_op(&ws, item, &text).unwrap()
        );
        // 別の品のパスは拒む
        assert!(catalog_unset_op(&ws, item, "local/obc_m7.mass").is_err());
    }

    /// 共有カタログを足す引数: 前後の空白を除き、空の rev は省いたのと同じ（CLI と GUI の欄の両方がここを通る）。
    #[test]
    fn catalog_source_text_trims_and_drops_an_empty_rev() {
        let text = |rev: Option<&str>| CatalogSourceAddText {
            name: " lab ".into(),
            git: " https://example.com/catalog.git\n".into(),
            rev: rev.map(str::to_owned),
        };
        let op = |rev: Option<&str>| Op::CreateCatalogSource {
            name: "lab".into(),
            git: "https://example.com/catalog.git".into(),
            rev: rev.map(str::to_owned),
        };
        assert_eq!(
            catalog_source_add_op(&text(Some(" main "))),
            op(Some("main"))
        );
        assert_eq!(catalog_source_add_op(&text(Some("  "))), op(None));
        assert_eq!(catalog_source_add_op(&text(None)), op(None));
    }
}
