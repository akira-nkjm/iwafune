//! # fune-store — 設計データのディレクトリ ⇄ Design（ファイル I/O はここだけ）
//!
//! | モジュール | 責務 |
//! |---|---|
//! | `layout` | ディレクトリの規約（どの種類のエンティティがどこに置かれるか。設定のパス → ファイルの唯一の対応。ファイル → 読み込みの診断の対象） |
//! | `design_path` | 書き出し先のパスが設計のファイル・その置き場所・リンク先に当たるかの判定（リンクと `..` をたどる） |
//! | `project` | プロジェクトのルート（fune.toml）の探索と初期化、git のブランチ名 |
//! | `demo` | バイナリに同梱したデモのプロジェクト（`fixtures/demo-6u`。`build.rs` が列挙する）と、それを書き出す `fune init --demo` |
//! | `read` | ファイル群を読んで Design を作る（位置情報付き。共有カタログは `catalog.lock` の commit のキャッシュを読み取り専用で読む） |
//! | `codec` | 属性の値のファイル上の形 ⇄ `Value`（読みと書きの両方が使う） |
//! | `write` | 変更をファイルに反映する（toml_edit で最小差分）。一時ファイル → rename で原子的に |
//! | `fileset` / `profile` | 読み書きが共有するファイル集合・TOML の解析と整形部品（`=` の揃え、出典の付いた値の 1 行 1 要素の形、名前の変わったキーの書き換え） |
//! | `format` | 正規形の整形（TOML 1.0 の範囲・キーの順序） |
//! | `revision` | 追跡ファイルのハッシュ（楽観ロック用） |
//! | `tool_folder` | 追加の解析のフォルダ（`tools/<ID>/`）を新しく作る |
//! | `lock` | プロセス間の書き込みロック |
//! | `shapes` | 部品の形状ファイル（`shapes/`。バイナリ）の読み込み。リンクをたどらず、上限を超えて読まない |
//! | `journal` | 編集の履歴（`.fune/history.jsonl`。追記専用の JSON Lines で、変えたファイルの前後の中身と、取り消しの位置。保存・圧縮・上限だけで、適用は fune-ops） |
//!
//! 検証はしない（`fune_model::check`）。読み込みで見つかった構文・形の誤りは `Design::load_diagnostics` に残す。

pub mod codec;
pub mod demo;
pub mod design_path;
pub mod error;
pub mod format;
pub mod journal;
pub mod layout;
pub mod lock;
pub mod project;
pub mod read;
pub mod revision;
pub mod shapes;
pub mod tool_folder;
pub mod write;

pub use error::StoreError;
pub use read::{FileSet, Snapshot, load, load_lenient};
pub use write::{Edits, FileChange, apply_changes, commit};

pub mod fileset;
pub mod profile;
