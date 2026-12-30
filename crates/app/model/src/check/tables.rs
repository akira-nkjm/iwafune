//! 表のデータ（`tables/<ID>`）の ID の検査（綴りの規則と、大文字小文字を無視した一意性）。
//! 中身（時刻・単位・行）は、暦と換算を持つ射影が検査する（`fune_projection::orbit_table::check`）。

use super::Ctx;
use crate::design::EntityKey;
use crate::id::{duplicates, validate_entity_id};

pub(super) fn check_tables(ctx: &mut Ctx) {
    let ids: Vec<String> = ctx.design.tables.keys().map(ToString::to_string).collect();
    for id in &ids {
        if let Err(e) = validate_entity_id(id) {
            ctx.error(
                "id.invalid",
                &EntityKey::Table(id.clone()),
                &[],
                None,
                e.to_string(),
            );
        }
    }
    for (later, first) in duplicates(ids.iter().map(String::as_str)) {
        ctx.error(
            "id.duplicate",
            &EntityKey::Table(ids[later].clone()),
            &[],
            None,
            format!(
                "ID `{}` duplicates `{}` (compared ignoring case)",
                ids[later], ids[first]
            ),
        );
    }
}
