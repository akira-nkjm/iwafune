//! 履歴ファイルの 1 行（レコード）の形。`type` で種類を名乗る。

use super::Entry;
use crate::error::StoreError;
use serde::{Deserialize, Serialize};

/// 読むときのレコード。
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Record {
    /// 最初の行。形の版
    Header { version: u32 },
    /// 適用した編集 1 回分
    Entry(Entry),
    /// 取り消し・やり直しのあとの位置（適用済みの数）
    Head { head: usize },
}

/// 書くときのレコード（[`Record`] と同じ形）。
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum RecordRef<'a> {
    Header { version: u32 },
    Entry(&'a Entry),
    Head { head: usize },
}

/// 1 行（末尾の改行つき）にする。
pub(super) fn encode(record: &RecordRef<'_>) -> Result<String, StoreError> {
    let mut line = serde_json::to_string(record).map_err(|e| StoreError::Commit {
        message: format!("Cannot serialize the edit history: {e}"),
    })?;
    line.push('\n');
    Ok(line)
}
