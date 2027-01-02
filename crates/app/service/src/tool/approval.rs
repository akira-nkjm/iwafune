//! コードを動かしてよいという許可の記録。**設計の外の、利用者ごとの場所に置く**（設計に同梱された記録が効かないように）。
//! 許可は、設計の場所・解析の ID・フォルダの中身の指紋の組に付く。どれかが変われば取り直す。
//!
//! 置き場所: `$IWAFUNE_STATE_DIR`、無ければ `$XDG_STATE_HOME/iwafune`、無ければ `~/.local/state/iwafune` の `tools/`。
//! 消えてよいキャッシュ（`data`・`cache`）とは分ける。

use super::folder::{Contents, Folder, hex};
use crate::error::{Result, ServiceError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// 許可の記録 1 つ（ファイル 1 つ）。`folder` は人が読むためのもので、照合にも使う。
#[derive(Debug, Serialize, Deserialize)]
struct Record {
    folder: PathBuf,
    contents: Contents,
}

/// 許可したときの記録と比べた、いまの中身の違い。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Changes {
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
}

/// 許可の状態。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Approval {
    Approved,
    /// 許可した後に中身が変わった
    Changed(Changes),
    Never,
}

pub(super) fn state_dir() -> Result<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(dir) = var("IWAFUNE_STATE_DIR") {
        return Ok(PathBuf::from(dir));
    }
    if let Some(dir) = var("XDG_STATE_HOME") {
        return Ok(PathBuf::from(dir).join("iwafune"));
    }
    var("HOME")
        .map(|home| PathBuf::from(home).join(".local/state/iwafune"))
        .ok_or_else(|| {
            ServiceError::Internal(
                "Cannot decide where to record approvals (neither HOME nor XDG_STATE_HOME is set)"
                    .into(),
            )
        })
}

/// フォルダの場所（設計の場所と解析の ID を含む）から決まる記録のファイル。
fn record_file(state: &Path, folder: &Folder) -> PathBuf {
    let place = Sha256::digest(folder.dir.as_os_str().as_encoded_bytes());
    let name = format!("{}-{}.json", folder.tool, hex(&place[..8]));
    state.join("tools").join(name)
}

/// いまの中身が許可されているか。読めない記録は、許可が無いものとして扱う。
pub(super) fn check(state: &Path, folder: &Folder) -> Approval {
    let record = std::fs::read(record_file(state, folder))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok())
        .filter(|record| record.folder == folder.dir);
    match record {
        None => Approval::Never,
        Some(record) if record.contents == folder.contents => Approval::Approved,
        Some(record) => Approval::Changed(changes(&record.contents, &folder.contents)),
    }
}

/// いまの中身を許可したものとして記録する（同じ場所の前の許可は置き換わる）。
pub(super) fn approve(state: &Path, folder: &Folder) -> Result<()> {
    let file = record_file(state, folder);
    let record = Record {
        folder: folder.dir.clone(),
        contents: folder.contents.clone(),
    };
    let json = serde_json::to_vec_pretty(&record).map_err(io::Error::other);
    json.and_then(|json| write_whole(&file, &json))
        .map_err(|e| {
            let file = file.display();
            ServiceError::Internal(format!("Cannot record the approval in {file}: {e}"))
        })
}

/// 書きかけを読ませないように、別の名前で書いてから置き換える（ディレクトリが無ければ作る）。
pub(super) fn write_whole(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = file.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let mut partial = tempfile::NamedTempFile::new_in(dir)?;
    partial.write_all(bytes)?;
    partial.persist(file).map_err(|e| e.error)?;
    Ok(())
}

fn changes(before: &Contents, after: &Contents) -> Changes {
    let names: BTreeSet<&String> = before.0.keys().chain(after.0.keys()).collect();
    let mut out = Changes::default();
    for name in names {
        let list = match (before.0.get(name), after.0.get(name)) {
            (None, _) => &mut out.added,
            (_, None) => &mut out.removed,
            (Some(a), Some(b)) if a != b => &mut out.changed,
            _ => continue,
        };
        list.push(name.clone());
    }
    out
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.changed.is_empty() && self.removed.is_empty()
    }

    /// 1 行の説明（`changed: drag.py; added: x.csv`）。
    pub fn summary(&self) -> String {
        [
            ("changed", &self.changed),
            ("added", &self.added),
            ("removed", &self.removed),
        ]
        .iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(what, names)| format!("{what}: {}", names.join(", ")))
        .collect::<Vec<_>>()
        .join("; ")
    }
}
