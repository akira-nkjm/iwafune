//! 追加の解析のフォルダ（`tools/<ID>/`）: 設計データとして読むのは設定ファイル `tool.toml` だけ。

use super::TOOLS_DIR;

/// 追加の解析の設定ファイルの名前（`tools/<ID>/` の中で設計データとして読む唯一のファイル）。
const TOOL_FILE: &str = "tool.toml";

/// 追加の解析の設定ファイルの相対パス（`tools/<ID>/tool.toml`）。
pub fn tool_file(id: &str) -> String {
    format!("{TOOLS_DIR}/{id}/{TOOL_FILE}")
}

/// `tools/<ID>/tool.toml` なら ID。
pub(super) fn tool_id(rel: &str) -> Option<&str> {
    let id = rel
        .strip_prefix(TOOLS_DIR)?
        .strip_prefix('/')?
        .strip_suffix(TOOL_FILE)?
        .strip_suffix('/')?;
    (!id.is_empty() && !id.contains('/')).then_some(id)
}

/// 追加の解析のフォルダ（`tools/<ID>/`）の中の、設定ファイル以外のものか。コードと一緒に置く設定や表であって設計データではないので、
/// 走査が読まない（下のディレクトリにも入らない）。
pub fn is_tool_content(rel: &str) -> bool {
    let inside = rel
        .strip_prefix(TOOLS_DIR)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(|rest| rest.contains('/'));
    inside && tool_id(rel).is_none()
}
