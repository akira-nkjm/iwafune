//! 自分で書いた解析（`tools/<ID>/`。docs/model.md §7.14）の許可と実行、受け渡し `fune-tool/1`（docs/tool-protocol.md）。
//!
//! | モジュール | 責務 |
//! |---|---|
//! | `request` | 渡す JSON の型（入力の値・ケース・単位の表） |
//! | `units` | 単位の表（sat-units から作る） |
//! | `response` | 返ってきた JSON の検査と、宣言した出力の SI への換算 |
//! | `fune_tool.py` | Python の補助ライブラリ（[`PYTHON_LIBRARY`]） |
//! | `run` | 入口（[`run_tool`]・[`approve_tool`]）: 入力を集め、許可を確かめ、前の結果を使うか動かす |
//! | `create` | フォルダを作る（ひな形 [`new_tool`]、あるコードの取り込み [`add_tool`]） |
//! | `list` | 一覧と、許可・結果の状態（[`list_tools`]） |
//! | `verify` | 要求の適合表のための結果（頼まれなければ動かさない） |
//! | `folder` | フォルダの中身の指紋 |
//! | `approval` | 許可の記録（設計の外の、利用者ごとの場所） |
//! | `runner` | uv・実行ファイルの起動のしかたと、終わり方の読み方 |
//! | `process` | 子のプロセスの時間制限・停止・記録 |
//! | `cache` | 前の結果の記憶（`.fune/runs/`） |
//!
//! **コードが動くのは、[`run_tool`] を呼んだとき（許可があり、前の結果が使えないとき）と、`verify` が動かすよう頼まれたとき
//! （`fune requirement compliance --run-tools`）だけ**。CLI の明示したコマンドだけがこれを頼み、
//! 設計を開く・検査する・組み込みの解析を回す処理からは呼ばない。

mod approval;
mod cache;
mod create;
mod folder;
mod list;
mod process;
pub mod request;
pub mod response;
mod run;
mod runner;
mod units;
pub(crate) mod verify;

pub use fune_model::design::TOOL_PREFIX;

pub use approval::Changes;
pub use create::{CreatedTool, Language, add_tool, new_tool};
pub use list::{ApprovalState, KeptResult, ToolSummary, list_tools};
pub use run::{ApprovedTool, ToolRun, ToolRunRequest, approve_tool, run_tool};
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
