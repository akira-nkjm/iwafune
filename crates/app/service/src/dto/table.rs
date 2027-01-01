//! `fune table import` に打った引数（`CommandText::TableImport`。読み方は `edit::table`）。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `fune table import <ID> <ファイル> --label … --segment 2 --replace` の引数。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(optional_fields = nullable)]
pub struct TableImportText {
    pub id: String,
    /// 読んだファイルのパス（コマンドと CSV の先頭の行の表示用。サーバーはこのファイルを開かない）
    pub file: String,
    /// CCSDS OEM（KVN）の本文
    pub text: String,
    /// 表示名（書かなければ OEM の `OBJECT_NAME`）
    pub label: Option<String>,
    /// 読む区間（1 から。区間が 2 つ以上あるファイルでは要る）
    pub segment: Option<u32>,
    /// 同じ ID の表を置き換える
    pub replace: bool,
}
