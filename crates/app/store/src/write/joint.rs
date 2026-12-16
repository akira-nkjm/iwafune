//! 部品の関節 `[joint]` の表（`axis`・`law`・`track`・`angle`・`range` の順）。ファイルへの書き込み（`set_joint`）と新しい部品ファイルは `part`。

use crate::codec::{encode_quantity, encode_range, encode_vector};
use fune_model::design::Joint;
use toml_edit::{Item, Table};

/// `[joint]` の表。
pub(super) fn joint_table(j: &Joint) -> Table {
    let mut t = Table::new();
    t.insert("axis", Item::Value(encode_vector(&j.axis, None)));
    t.insert("law", Item::Value(j.law.as_str().into()));
    if let Some(track) = &j.track {
        t.insert("track", Item::Value(encode_vector(track, None)));
    }
    if let Some(angle) = &j.angle {
        t.insert("angle", Item::Value(encode_quantity(angle)));
    }
    if let Some(r) = &j.range {
        t.insert("range", Item::Value(encode_range(r, None)));
    }
    t
}
