//! 状態の表（`tables/<ID>`）の Op の解釈（ID の検査 → store の書き込み）。本文が読めるかは適用後の `check` が見る。

use super::ids::{Record, absent, file_absent, writable_id};
use crate::error::OpError;
use fune_model::Design;
use fune_model::design::DataTable;
use fune_store::Edits;
use fune_store::layout;
use fune_store::write::table::write_table;

/// 表を書く。`replace` でなければ、同じ ID の表か、そのどちらかのファイルがあれば拒む。
pub(super) fn import(
    edits: &mut Edits,
    design: &Design,
    table: &DataTable,
    data: &str,
    replace: bool,
) -> Result<(), OpError> {
    let id = table.id.as_str();
    writable_id(design, Record::Table, id)?;
    if !replace {
        absent(design, Record::Table, id)?;
        for file in [layout::table_file(id), DataTable::data_file(id)] {
            file_absent(edits, Record::Table, id, &file)?;
        }
    }
    Ok(write_table(edits, table, data)?)
}
