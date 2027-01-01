//! 表のデータ（`tables/<ID>.toml` と `tables/<ID>.csv`）の書き込み。見出しの列と行の上限は読み込み（`crate::read::table`）のもの。

use super::Edits;
use super::records::write_record_with_sections;
use crate::error::StoreError;
use crate::layout::table_file;
use crate::read::table::{COMPONENTS, MAX_ROWS, TIME};
use fune_model::design::DataTable;
use std::fmt::Write;

/// 表のファイルで見出しの表にする表（docs/model.md §7.13）。
const SECTIONS: &[&str] = &["units"];

/// 行の数の上限（これより多い CSV は読み込みで誤りになる）。
pub const TABLE_MAX_ROWS: usize = MAX_ROWS;

/// CSV の本文。行は `(元期からの経過, 位置 3 成分, 速度 3 成分)`、`comments` は先頭の `#` の行（改行は空白にする）。
/// 数は、読み戻すと同じ値になる最短の綴りで書く。
pub fn states_csv(comments: &[String], rows: impl IntoIterator<Item = (f64, [f64; 6])>) -> String {
    let mut out = String::new();
    for c in comments {
        // String への書き込みは失敗しない
        let _ = writeln!(
            out,
            "# {}",
            c.split_whitespace().collect::<Vec<_>>().join(" ")
        );
    }
    let _ = writeln!(out, "{TIME},{}", COMPONENTS.join(","));
    for (time, values) in rows {
        let _ = write!(out, "{time}");
        for v in values {
            // −0 は 0 と書く
            let _ = write!(out, ",{}", v + 0.0);
        }
        out.push('\n');
    }
    out
}

/// 表の 2 つのファイルを書く（無ければ作り、あれば CSV は置き換え、TOML は変わった行だけを書き換える）。
pub fn write_table(edits: &mut Edits, table: &DataTable, data: &str) -> Result<(), StoreError> {
    let id = table.id.as_str();
    write_record_with_sections(edits, &table_file(id), table, SECTIONS)?;
    let path = DataTable::data_file(id);
    if edits.exists(&path) {
        edits.remove(&path)?;
    }
    edits.create(&path, data.to_owned())
}
