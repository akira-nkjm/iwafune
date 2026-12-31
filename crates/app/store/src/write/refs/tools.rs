//! 追加の解析（`tools/<ID>/tool.toml`）の入力のパスに書いた名前の書き換え。

use super::super::Edits;
use super::set_in;
use crate::error::StoreError;
use crate::layout;
use fune_model::Design;
use fune_model::design::{Referent, ToolInput};

/// 解析 `tool` の入力 `input` のパスのうち、`from` を名指す区切りを `to` にする。
pub(super) fn rename_input(
    edits: &mut Edits,
    design: &Design,
    (tool, input): (&str, &str),
    from: Referent,
    to: &str,
) -> Result<(), StoreError> {
    let written = design.tools.get(tool).and_then(|t| t.inputs.get(input));
    match written.and_then(|i| i.renamed(from, to)) {
        Some(ToolInput::Path(path)) => {
            set_in(edits, &layout::tool_file(tool), &["inputs"], input, &path)
        }
        _ => Ok(()),
    }
}
