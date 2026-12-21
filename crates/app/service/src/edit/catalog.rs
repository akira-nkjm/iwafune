//! カタログ品の編集の文字列 → Op（`fune catalog set local/rw_10mNms mass "620 g"` → `SetCatalogValue` など）。
//! 入口は `edit::{set_op, unset_op}`（`SetText.item`・`UnsetText.item` があるときここに振り分ける）。
//! 属性の値の読み方は部品と同じ（`text::attr_value`）。フィールド名（`fune_model::design::CatalogFieldName`）は `SetCatalogField` にする。
//! 共有カタログの出所を足す引数（`fune catalog source add`）→ `CreateCatalogSource`、ローカルのカタログ（`add-local`）→ `CreateLocalCatalog` も持つ（[`catalog_source_add_op`]・[`catalog_local_add_op`]）。

use super::text::{AttrSlot, SetText, attr_value, given, invalid, list_from_text, maturity};
use crate::dto::{CatalogAddText, CatalogLocalAddText, CatalogSourceAddText};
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
/// `CatalogItemView.paths` の値で、GUI はこれを送る）も受け、品が `item`（カタログ名を補った形。補い方は [`catalog_item_ref`]）と
/// 違えば拒む。読み方は `fune_model::path`。
fn item_path(item: &CatalogRef, path: &str) -> Result<AttrPath> {
    match parse_catalog_attr(path) {
        Ok((owner, p)) if owner == item.as_str() => Ok(p),
        Ok((owner, _)) => Err(invalid(format!(
            "`{path}` is a path of catalog item `{owner}` (the item being edited is `{item}`)",
            item = item.as_str()
        ))),
        Err(_) => AttrPath::parse(path).map_err(invalid),
    }
}

/// 入力だけで決まる食い違い（品のパラメーターパスの持ち主が、編集する品と同じ品になり得ないとき）を、
/// スナップショットを読む前に拒む。省略されたカタログ名は補ってから比べる（[`item_path`]）。
fn reject_foreign_item_path(item: &str, path: &str) -> Result<()> {
    let Ok((owner, _)) = parse_catalog_attr(path) else {
        return Ok(());
    };
    let could_match = if CatalogRef::is_unqualified(item) {
        CatalogRef::split(&owner).is_some_and(|(_, id)| id == item)
    } else {
        owner == item
    };
    if could_match {
        return Ok(());
    }
    Err(invalid(format!(
        "`{path}` is a path of catalog item `{owner}` (the item being edited is `{item}`)"
    )))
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
    reject_foreign_item_path(item, &t.path)?;
    // 品の名前は 1 回だけ補い（1 つのスナップショット）、検査にも Op にも同じ値を使う
    let item = catalog_item_ref(ws, item, &t.ops)?;
    let path = item_path(&item, &t.path)?;
    if let Some(name) = field_name(&path) {
        let field = catalog_field(name, Some(&t.value))?;
        return Ok(Op::SetCatalogField {
            item: item.to_string(),
            field,
        });
    }
    let AttrPath { attr, state } = path;
    let value = attr_value(ws, &attr, AttrSlot::of(state.as_deref()), t)?;
    let from = t.provenance();
    Ok(Op::SetCatalogValue {
        item: item.to_string(),
        attr,
        state,
        value,
        from,
    })
}

/// `fune catalog unset <品> <属性[.状態] | フィールド>`。
pub(super) fn catalog_unset_op(ws: &Workspace, item: &str, path: &str) -> Result<Op> {
    reject_foreign_item_path(item, path)?;
    let item = catalog_item_ref(ws, item, &[])?;
    let path = item_path(&item, path)?;
    if let Some(name) = field_name(&path) {
        let field = catalog_field(name, None)?;
        return Ok(Op::SetCatalogField {
            item: item.to_string(),
            field,
        });
    }
    let AttrPath { attr, state } = path;
    Ok(Op::UnsetCatalogValue {
        item: item.to_string(),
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

/// `fune catalog add <品> --kind … --maturity …` → `CreateCatalogItem`（品の ID はカタログ名を補う。成熟度の綴りを読むのはここ。
/// 前後の空白を除き、空の旗は書かない）。
pub fn catalog_add_op(ws: &Workspace, t: &CatalogAddText) -> Result<Op> {
    let text = |v: &Option<String>| given(v).map(str::to_owned);
    Ok(Op::CreateCatalogItem {
        id: catalog_item_ref(ws, t.id.trim(), &[])?.to_string(),
        kind: t.kind.trim().to_owned(),
        label: text(&t.label),
        label_en: text(&t.label_en),
        maturity: given(&t.maturity).map(maturity).transpose()?,
        copy_from_part: text(&t.from_part),
        dir: text(&t.subdir),
    })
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
    fn typed_text_becomes_a_catalog_item() {
        let ws = Workspace::open(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"),
        )
        .unwrap();
        let t = CatalogAddText {
            id: " rw_new ".into(),
            kind: "reaction_wheel".into(),
            maturity: Some("modified".into()),
            label: Some(" ".into()),
            ..Default::default()
        };
        let Op::CreateCatalogItem {
            id,
            label,
            maturity,
            ..
        } = catalog_add_op(&ws, &t).unwrap()
        else {
            panic!("not CreateCatalogItem");
        };
        assert!(id.ends_with("rw_new"), "{id}");
        assert_eq!(label, None);
        assert!(maturity.is_some());
        let bad = CatalogAddText {
            maturity: Some("brand_new".into()),
            ..t
        };
        assert!(catalog_add_op(&ws, &bad).is_err());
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

    /// 入力だけで食い違いが分かるパスは、設計を読む（下書きの編集を当てる）前に拒む。
    #[test]
    fn a_foreign_item_path_is_rejected_before_any_snapshot_work() {
        let ws = Workspace::open(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"),
        )
        .unwrap();
        // 当てると失敗する下書き: 読みに行けば、この誤りが先に出る
        let ops: Vec<Op> = serde_json::from_value(serde_json::json!([
            { "op": "unset_value", "part": "NO_SUCH_PART", "attr": "mass" }
        ]))
        .unwrap();
        let text = SetText {
            path: "local/obc_m7.mass".into(),
            value: "1 kg".into(),
            ops,
            ..Default::default()
        };
        for item in ["rw_10mNms", "local/rw_10mNms"] {
            let error = catalog_set_op(&ws, item, &text).unwrap_err().to_string();
            assert!(error.contains("is a path of catalog item"), "{error}");
        }
        let error = catalog_unset_op(&ws, "rw_10mNms", "local/obc_m7.mass")
            .unwrap_err()
            .to_string();
        assert!(error.contains("is a path of catalog item"), "{error}");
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
