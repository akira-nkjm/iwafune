//! 自分で書いた解析（`tools/<ID>/`。docs/model.md §7.14）との受け渡し `fune-tool/1`（docs/tool-protocol.md）。
//!
//! | モジュール | 責務 |
//! |---|---|
//! | `request` | 渡す JSON の型（入力の値・ケース・単位の表） |
//! | `units` | 単位の表（sat-units から作る） |
//! | `response` | 返ってきた JSON の検査と、宣言した出力の SI への換算 |
//! | `fune_tool.py` | Python の補助ライブラリ（[`PYTHON_LIBRARY`]） |
//!
//! ここは JSON の読み書きだけを持ち、コードは起動しない（#959）。

pub mod request;
pub mod response;
mod units;

pub use units::{UnitEntry, unit_table};

/// 受け渡しの形式の名前。欄の意味を変えるときだけ番号を上げる（知らない欄は、どちらの側も無視する）。
pub const PROTOCOL: &str = "fune-tool/1";
/// 渡す JSON の場所を入れる環境変数。
pub const REQUEST_VARIABLE: &str = "FUNE_TOOL_REQUEST";
/// 結果の JSON を書く場所を入れる環境変数。
pub const RESPONSE_VARIABLE: &str = "FUNE_TOOL_RESPONSE";
/// Python の補助ライブラリのファイル名（`import fune_tool`）。
pub const PYTHON_LIBRARY_FILE: &str = "fune_tool.py";
/// Python の補助ライブラリの本文。
pub const PYTHON_LIBRARY: &str = include_str!("tool/fune_tool.py");
