//! 部品の関節 `[joint]` の表（`axis`・`law`・`track`・`angle`・`range`・`max_rate` の順）と、形態とモードの則の上書き `[joint.<部品>]`
//! （`law`・`track`・`angle` の順）。部品のファイルへの書き込み（`set_joint`）と新しい部品ファイルは `part`。

use super::Edits;
use super::doc::{self, table_mut, table_opt};
use super::sync::sync_table;
use crate::codec::{encode_quantity, encode_range, encode_vector};
use crate::error::StoreError;
use crate::profile as format;
use fune_model::design::{Joint, JointLaw, JointOverride};
use fune_model::value::{Quantity, Vector3};
use toml_edit::{Item, Table};

/// 形態（`[pose.*]`）とモード（`[states]`・`[eclipse]`）のファイルの、見出しの表の正規の順。
pub(super) const OVERRIDE_FILE_SECTIONS: &[&str] = &["pose", "states", "eclipse", "joint"];

/// 則（`law`・`track`・`angle`）の行。
fn insert_law(t: &mut Table, law: JointLaw, track: Option<&Vector3>, angle: Option<&Quantity>) {
    t.insert("law", Item::Value(law.as_str().into()));
    if let Some(track) = track {
        t.insert("track", Item::Value(encode_vector(track, None)));
    }
    if let Some(angle) = angle {
        t.insert("angle", Item::Value(encode_quantity(angle)));
    }
}

/// 上書き 1 つの表。
pub(super) fn override_table(o: &JointOverride) -> Table {
    let mut t = Table::new();
    insert_law(&mut t, o.law, o.track.as_ref(), o.angle.as_ref());
    t
}

/// 形態かモードのファイル `file` の、部品 `part` の則の上書きを書く（`None` なら消す。空になった `[joint]` は残さない）。
pub fn set_joint_override(
    edits: &mut Edits,
    file: &str,
    part: &str,
    over: Option<&JointOverride>,
) -> Result<(), StoreError> {
    edits.edit(file, |doc| {
        match over {
            Some(over) => {
                let fresh = table_opt(doc, &["joint", part]).is_none();
                let table = table_mut(doc, &["joint", part])?;
                sync_table(table, override_table(over));
                if fresh {
                    format::align_table(table);
                }
            }
            None => {
                // 手で書かれたインライン表（`joint = { SAP = … }`）からも消す
                let emptied = doc
                    .get_mut("joint")
                    .and_then(Item::as_table_like_mut)
                    .is_some_and(|t| t.remove(part).is_some() && t.is_empty());
                if emptied {
                    doc.remove("joint");
                }
            }
        }
        doc::order_tables(doc, OVERRIDE_FILE_SECTIONS);
        Ok(())
    })
}

/// `[joint]` の表。
pub(super) fn joint_table(j: &Joint) -> Table {
    let mut t = Table::new();
    t.insert("axis", Item::Value(encode_vector(&j.axis, None)));
    insert_law(&mut t, j.law, j.track.as_ref(), j.angle.as_ref());
    if let Some(r) = &j.range {
        t.insert("range", Item::Value(encode_range(r, None)));
    }
    if let Some(rate) = &j.max_rate {
        t.insert("max_rate", Item::Value(encode_quantity(rate)));
    }
    t
}
