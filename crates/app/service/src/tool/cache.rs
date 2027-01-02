//! 前の結果の記憶: `.fune/runs/tools.<ID>/<ケース>/<鍵>/result.json`（docs/model.md §9。git には入らず、消してよい）。
//! 鍵は、渡す JSON（入力の値・ケース・形態）とフォルダの中身（設定ファイルとコード）から作る。どれかが変われば鍵が変わり、
//! 前の結果は使われない。覚えるのは、コードが返した文字列のまま（単位の検査は読むたびにやり直す）。

use super::approval::write_whole;
use super::folder::{Folder, hex};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const RESULT_FILE: &str = "result.json";

/// 解析とケースの組ごとに残す結果の数（古いものから消す）。
const KEPT: usize = 10;

/// ケースを選ばない実行の置き場所（ケースの ID は `_` で始まらない）。
const NO_CASE: &str = "_none";

/// 解析 `tool` の結果の置き場所。
fn of_tool(root: &Path, tool: &str) -> PathBuf {
    root.join(fune_store::layout::WORK_DIR)
        .join("runs")
        .join(format!("{}{tool}", super::TOOL_PREFIX))
}

/// 解析 `tool` の結果が残っているケース（ケースを選ばない実行は None で、先頭）。
pub(super) fn cases(root: &Path, tool: &str) -> Vec<Option<String>> {
    let Ok(entries) = std::fs::read_dir(of_tool(root, tool)) else {
        return Vec::new();
    };
    let holds_a_result = |dir: &Path| {
        std::fs::read_dir(dir).is_ok_and(|mut runs| {
            runs.any(|run| run.is_ok_and(|r| r.path().join(RESULT_FILE).is_file()))
        })
    };
    let mut cases: Vec<Option<String>> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            holds_a_result(&entry.path()).then_some((name != NO_CASE).then_some(name))
        })
        .collect();
    cases.sort();
    cases
}

/// 覚えた 1 回の実行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Stored {
    /// コードが返した結果の JSON
    pub(super) response: String,
    pub(super) log: String,
}

/// 1 つの実行の置き場所。
#[derive(Debug)]
pub(super) struct Slot(PathBuf);

impl Slot {
    pub(super) fn new(root: &Path, folder: &Folder, case: Option<&str>, request: &str) -> Self {
        let mut hash = Sha256::new();
        hash.update(folder.contents.fingerprint());
        hash.update(request);
        let key = hex(&hash.finalize());
        let of_case = of_tool(root, &folder.tool).join(case.unwrap_or(NO_CASE));
        Self(of_case.join(&key[..32]))
    }

    /// 覚えた結果（無い・読めないなら None）。
    pub(super) fn load(&self) -> Option<Stored> {
        serde_json::from_slice(&std::fs::read(self.0.join(RESULT_FILE)).ok()?).ok()
    }

    pub(super) fn store(&self, stored: &Stored) -> io::Result<()> {
        write_whole(&self.0.join(RESULT_FILE), &serde_json::to_vec(stored)?)?;
        self.prune()
    }

    /// 同じ解析とケースの結果を、新しいものから [`KEPT`] 個だけ残す。
    fn prune(&self) -> io::Result<()> {
        let Some(of_case) = self.0.parent() else {
            return Ok(());
        };
        let mut found: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(of_case)?
            .filter_map(|entry| {
                let file = entry.ok()?.path().join(RESULT_FILE);
                Some((file.metadata().ok()?.modified().ok()?, file))
            })
            .collect();
        found.sort();
        let old = found.len().saturating_sub(KEPT);
        for (_, file) in &found[..old] {
            std::fs::remove_file(file)?;
            if let Some(dir) = file.parent() {
                std::fs::remove_dir(dir)?;
            }
        }
        Ok(())
    }
}
