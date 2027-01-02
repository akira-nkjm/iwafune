//! 追加の解析（`tools/<ID>/tool.toml`）の入力のパスが名指すもの（部品・属性・地上局・回線）。パスの読み方は `ToolInput::names`。

use super::{RefSite, Referent};
use crate::design::Design;

impl Design {
    /// 追加の解析の入力のうち `to` を名指すもの。
    pub(super) fn tool_input_refs(&self, to: Referent) -> Vec<RefSite> {
        let inputs = self
            .tools
            .values()
            .flat_map(|t| t.inputs.iter().map(move |(name, input)| (t, name, input)));
        inputs
            .filter(|(_, _, input)| input.names(to))
            .map(|(tool, name, _)| RefSite::ToolInput {
                tool: tool.id.to_string(),
                input: name.clone(),
            })
            .collect()
    }
}
