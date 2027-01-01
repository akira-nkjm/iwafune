//! 状態の表のサブコマンド（`fune table …`）。旗は `fune_ops::to_cli` が書き出すコマンドと 1 対 1。

use super::EditOpts;
use clap::{Args, Subcommand};
use std::path::PathBuf;

/// `fune table ...` (tables of states, tables/; select one with `fune set conditions.orbit.table <ID>` and `fune set conditions.orbit.source table`)
#[derive(Debug, Subcommand)]
pub enum TableCmd {
    /// Convert a CCSDS OEM file (KVN text) into tables/<ID>.toml and tables/<ID>.csv
    Import(TableImportArgs),
}

/// `fune table import`
#[derive(Debug, Args)]
pub struct TableImportArgs {
    pub id: String,
    /// CCSDS OEM file
    #[arg(allow_hyphen_values = true)]
    pub file: PathBuf,
    /// Display name (default: the OBJECT_NAME of the file)
    #[arg(long)]
    pub label: Option<String>,
    /// Segment to import, counted from 1 (needed when the file has more than one)
    #[arg(long)]
    pub segment: Option<u32>,
    /// Replace the table of the same ID
    #[arg(long)]
    pub replace: bool,
    #[command(flatten)]
    pub edit: EditOpts,
}
