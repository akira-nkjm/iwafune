//! 熱の節点の名前を書いた設定の書き換え。既定の 1 部品 1 節点では部品の ID が節点の名前なので、部品の名前の変更が
//! 明示の結合（`[conductive.<節点>]`・`[radiative.<節点>]` のキーと値の表のキー）と発熱の場所（`[heat_node]` の値）の節点の名前に及ぶ。

use super::super::Edits;
use super::super::doc::{rename_inline_key, rename_key, table_opt};
use crate::error::StoreError;
use crate::layout;
use fune_model::design::AnalysisSystem;
use toml_edit::{Item, Value};

/// 節点の名前 `from` を `to` に書き換える（結合の表の両端と `[heat_node]` の値）。
pub(super) fn rename_node_name(edits: &mut Edits, from: &str, to: &str) -> Result<(), StoreError> {
    let file = layout::analysis_file(AnalysisSystem::Thermal);
    edits.edit(&file, |doc| {
        let conflict = |m: String| StoreError::edit(&file, m);
        for kind in ["conductive", "radiative"] {
            let Some(table) = table_opt(doc, &[kind]) else {
                continue;
            };
            rename_key(table, from, to).map_err(conflict)?;
            for (_, row) in table.iter_mut() {
                // 行は見出しの表（`[conductive.A]`）か、手書きのインライン表（`A = { B = … }`）
                if let Some(row) = row.as_table_mut() {
                    rename_key(row, from, to).map_err(conflict)?;
                } else if let Some(row) = row.as_value_mut().and_then(Value::as_inline_table_mut) {
                    rename_inline_key(row, from, to).map_err(conflict)?;
                }
            }
        }
        if let Some(table) = table_opt(doc, &["heat_node"]) {
            for (_, item) in table.iter_mut() {
                if let Item::Value(v) = item
                    && v.as_str() == Some(from)
                {
                    let decor = v.decor().clone();
                    *v = Value::from(to);
                    *v.decor_mut() = decor;
                }
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fileset::FileSet;

    fn rename(text: &str, from: &str, to: &str) -> Result<String, StoreError> {
        let file = layout::analysis_file(AnalysisSystem::Thermal);
        let mut set = FileSet::new();
        set.insert(file.clone(), text);
        let mut edits = Edits::new(&set);
        rename_node_name(&mut edits, from, to)?;
        Ok(edits.files().get(&file).unwrap().to_string())
    }

    /// インライン表で書かれた結合の行も、列のキーが名前変更に付いてくる（#696）。
    #[test]
    fn inline_table_rows_follow_a_rename() {
        let text = "[conductive]
A = { B = { value = 1.0, unit = \"W/K\" } }
";
        let out = rename(text, "B", "C").unwrap();
        assert!(out.contains("C = {") && !out.contains("B = {"), "{out}");
        // 見出しの表の行は今までどおり
        let text = "[conductive.A]\nB = { value = 1.0, unit = \"W/K\" }\n";
        let out = rename(text, "B", "C").unwrap();
        assert!(out.contains("C ") && !out.contains("B "), "{out}");
    }

    /// 変更先の列が既にあれば、上書きせず誤りにする（#696）。
    #[test]
    fn a_rename_onto_an_existing_key_is_refused() {
        let text = "[conductive.A]\nB = { value = 1.0, unit = \"W/K\" }\nC = { value = 2.0, unit = \"W/K\" }\n";
        assert!(matches!(
            rename(text, "B", "C"),
            Err(StoreError::Edit { .. })
        ));
        let inline = "[conductive]\nA = { B = 1.0, C = 2.0 }\n";
        assert!(matches!(
            rename(inline, "B", "C"),
            Err(StoreError::Edit { .. })
        ));
    }
}
