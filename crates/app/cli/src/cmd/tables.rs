//! `fune table …` → Op（ファイルを開くだけ。中身の読み方は service）。

use crate::args::{EditOpts, TableCmd};
use anyhow::Context;
use fune_service::dto::{Op, TableImportText};
use fune_service::edit;

/// `fune table import` → `ImportTable`。
pub fn table(c: &TableCmd) -> anyhow::Result<(Op, &EditOpts)> {
    let TableCmd::Import(a) = c;
    let text = std::fs::read_to_string(&a.file)
        .with_context(|| format!("Cannot read {}", a.file.display()))?;
    let op = edit::table_import_op(&TableImportText {
        id: a.id.clone(),
        file: a.file.to_string_lossy().into_owned(),
        text,
        label: a.label.clone(),
        segment: a.segment,
        replace: a.replace,
    })?;
    Ok((op, &a.edit))
}
