//! 編集の履歴（`.fune/history.jsonl`）。取り消し・やり直しのために、編集ごとに「変えたファイルの前後の中身」を控える。
//!
//! 履歴は作業ディレクトリの下にあり（git の管理外）、CLI と GUI が同じものを使う。ここは控えの保存と、
//! 上限（[`MAX_ENTRIES`]・[`MAX_BYTES`]）・取り消しの位置（[`Journal::head`]）の管理だけを持つ。
//! 控えを書き戻す適用（revision の確認を含む）は fune-ops の `history`。
//!
//! # ファイルの形（追記専用の JSON Lines）
//!
//! 1 行が 1 つのレコードで、どの行も `type` で自分の種類を名乗る。
//!
//! - `{"type":"header","version":1}`: 最初の行（ちょうど 1 つ）。形の版。
//! - `{"type":"entry","cli":[…],"at":…,"before":"…","after":"…","changes":[…]}`: 適用した編集 1 回分（[`Entry`] の項目）。
//! - `{"type":"head","head":N}`: 取り消し・やり直しのあとの位置（適用済みの数）。
//!
//! 編集は `entry` を 1 行、取り消し・やり直しは `head` を 1 行、末尾に足すだけで、ファイル全体は書き直さない。
//! 読むときは行を順に再生して、メモリの状態（`entries` と `head`）を作る。位置が末尾より手前のときに `entry` が来たら、
//! まずやり直しの側（`entries[head..]`）を捨ててから足す。上限は足すたびに [`Journal::push`] が適用するので、
//! 読んだ状態は編集した時点のメモリの状態と同じになる。
//!
//! # 圧縮
//!
//! 再生で捨てられる行（上限で落ちた編集、捨てたやり直しの側、古い `head` の行）の合計が「生きている行」の合計
//! （header、残っている編集、末尾より手前の位置を指す最新の `head`）より大きくなったら、足した直後に
//! 一時ファイルへ書き直して rename する（[`Journal::rewrite`]）。足した後はいつも「捨てられる行 ≤ 生きている行」
//! なので、ファイルは生きている分の 2 倍と 1 行を超えて増えない（上限のもとでは有界）。編集の途中で毎回書き直すことはない。
//!
//! # 壊れ方
//!
//! - 最後の行が改行で終わっていない、または読めないのは、足している最中の中断とみなして、その行だけ無視する。
//!   次に足すときは、読めた範囲の長さまでファイルを切り詰めてから足す（壊れた行に次の行がくっつかない）。
//! - 途中の行が読めない、先頭が header でない・版が違う、位置が編集の数を超える、のときは使えない履歴として空で読む。
//!   次に書くときは、空の状態から新しいファイルに書き直す（壊れたものは残らない）。
//! - かつての `.fune/history.json` は読まない。新しいファイルを初めて書き直すときに消す。
//!
//! 読み書きはプロジェクトのロック（[`crate::lock::ProjectLock`]）を持った状態で行う。
//! 履歴は補助のデータなので、壊れていたり版が違ったりすれば空として読む（編集は止めない）。
//! 書き込みは fsync しない（これまでの tmp + rename と同じ強さ）。

mod record;

use crate::error::StoreError;
use crate::layout::{HISTORY_FILE, LEGACY_HISTORY_FILE, WORK_DIR};
use crate::write::FileChange;
use fune_model::design::Revision;
use record::{Record, RecordRef, encode};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// 控えておく編集の数の上限。超えたら古いものから捨てる。
pub const MAX_ENTRIES: usize = 100;
/// 控えの本文の合計の上限（バイト）。超えたら古いものから捨てる（最新の 1 件は残す）。
pub const MAX_BYTES: usize = 32 * 1024 * 1024;

/// ファイルの形の版。違う版のファイルは空として読む。
const FORMAT_VERSION: u32 = 1;

/// 編集 1 回分の控え。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// 同じ操作をする CLI のコマンド（表示用）
    pub cli: Vec<String>,
    /// 適用した時刻（UNIX 秒）
    pub at: u64,
    /// 適用の前の revision
    pub before: Revision,
    /// 適用の後の revision
    pub after: Revision,
    /// 変えたファイル（前後の中身つき。作った・消した・移したものも含む）
    pub changes: Vec<FileChange>,
}

impl Entry {
    /// 控えている本文の大きさ（バイト）。
    fn size(&self) -> usize {
        self.changes
            .iter()
            .map(|c| {
                c.path.len()
                    + c.before.as_deref().map_or(0, str::len)
                    + c.after.as_deref().map_or(0, str::len)
            })
            .sum()
    }
}

/// 現在の時刻（UNIX 秒）。
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// ファイルの今の様子（圧縮の判断と、壊れた末尾の処理に使う）。
#[derive(Debug, Clone, Default)]
struct Disk {
    /// 足していける状態か（header があり、再生できた）。偽なら次に書くときに新しく書き直す
    usable: bool,
    /// 読めた範囲の長さ（バイト）。壊れた末尾は含まない
    valid_len: u64,
    /// 読めた範囲の後ろに、壊れた末尾が残っているか
    torn: bool,
    /// `entries` の各行の長さ（`entries` と同じ並び）
    lines: Vec<usize>,
    /// 最新の `head` の行の長さ（無ければ 0）
    head_line: usize,
}

/// 編集の履歴。`entries[..head]` が適用済み（取り消せる）、`entries[head..]` が取り消し済み（やり直せる）。
#[derive(Debug, Clone, Default)]
pub struct Journal {
    /// 古い順
    entries: Vec<Entry>,
    /// 適用済みの数
    head: usize,
    disk: Disk,
}

impl Journal {
    /// 読む。無い・壊れている・版が違うときは空。
    pub fn load(root: &Path) -> Self {
        fs::read(root.join(HISTORY_FILE))
            .ok()
            .and_then(|bytes| Self::replay(&bytes))
            .unwrap_or_default()
    }

    /// 行を順に再生して状態を作る。使えない履歴なら None。
    fn replay(bytes: &[u8]) -> Option<Self> {
        let mut journal = Self::default();
        let mut pos = 0;
        let mut seen_header = false;
        while pos < bytes.len() {
            let Some(nl) = bytes[pos..].iter().position(|&b| b == b'\n') else {
                journal.disk.torn = true;
                break;
            };
            let end = pos + nl + 1;
            let line = &bytes[pos..pos + nl];
            let Ok(rec) = serde_json::from_slice::<Record>(line) else {
                if end == bytes.len() {
                    journal.disk.torn = true;
                    break;
                }
                return None;
            };
            match rec {
                Record::Header { version } if !seen_header && version == FORMAT_VERSION => {
                    seen_header = true;
                }
                _ if !seen_header => return None,
                Record::Header { .. } => return None,
                Record::Entry(entry) => journal.push(entry, end - pos),
                Record::Head { head } => {
                    if head > journal.entries.len() {
                        return None;
                    }
                    journal.head = head;
                    journal.disk.head_line = end - pos;
                }
            }
            pos = end;
        }
        if !seen_header {
            return None;
        }
        journal.disk.usable = true;
        journal.disk.valid_len = pos as u64;
        Some(journal)
    }

    /// 適用済みの編集の数。
    pub fn head(&self) -> usize {
        self.head
    }

    /// 控えている編集（古い順。`[..head()]` が適用済み、残りが取り消し済み）。
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// 次に取り消す編集（無ければ None）。
    pub fn undoable(&self) -> Option<&Entry> {
        self.head.checked_sub(1).and_then(|i| self.entries.get(i))
    }

    /// 次にやり直す編集（無ければ None）。
    pub fn redoable(&self) -> Option<&Entry> {
        self.entries.get(self.head)
    }

    /// メモリの状態に編集を足す。取り消し済みの分（やり直し）は捨て、上限を超えた古い分も捨てる（読むときも同じ）。
    /// `line_len` はファイルでの行の長さ。
    fn push(&mut self, entry: Entry, line_len: usize) {
        self.entries.truncate(self.head);
        self.disk.lines.truncate(self.head);
        self.entries.push(entry);
        self.disk.lines.push(line_len);
        let mut total: usize = self.entries.iter().map(Entry::size).sum();
        let mut dropped = 0;
        while self.entries.len() - dropped > 1
            && (self.entries.len() - dropped > MAX_ENTRIES || total > MAX_BYTES)
        {
            total -= self.entries[dropped].size();
            dropped += 1;
        }
        self.entries.drain(..dropped);
        self.disk.lines.drain(..dropped);
        self.head = self.entries.len();
        self.disk.head_line = 0;
    }

    /// 新しい編集を控える（ファイルに 1 行足す。ロックを持って呼ぶ）。
    pub fn append_entry(&mut self, root: &Path, entry: Entry) -> Result<(), StoreError> {
        let line = encode(&RecordRef::Entry(&entry))?;
        if self.disk.usable {
            self.append_line(root, &line)?;
            self.push(entry, line.len());
            self.disk.valid_len += line.len() as u64;
        } else {
            self.push(entry, line.len());
            self.rewrite(root)?;
        }
        self.compact_if_needed(root)
    }

    /// 位置を動かす（取り消し・やり直し。ファイルに 1 行足す。ロックを持って呼ぶ）。
    pub fn move_head(&mut self, root: &Path, head: usize) -> Result<(), StoreError> {
        if head > self.entries.len() {
            return Err(StoreError::Commit {
                message: format!(
                    "The edit history position {head} is beyond its {} entries",
                    self.entries.len()
                ),
            });
        }
        if self.disk.usable {
            let line = encode(&RecordRef::Head { head })?;
            self.append_line(root, &line)?;
            self.head = head;
            self.disk.head_line = line.len();
            self.disk.valid_len += line.len() as u64;
        } else {
            self.head = head;
            self.rewrite(root)?;
        }
        self.compact_if_needed(root)
    }

    /// ファイルの末尾に 1 行足す。壊れた末尾が残っていれば、先に読めた範囲の長さまで切り詰める。
    fn append_line(&mut self, root: &Path, line: &str) -> Result<(), StoreError> {
        let path = root.join(HISTORY_FILE);
        let mut file = OpenOptions::new()
            .append(true)
            .open(&path)
            .map_err(|e| StoreError::io(&path, e))?;
        if self.disk.torn {
            file.set_len(self.disk.valid_len)
                .map_err(|e| StoreError::io(&path, e))?;
            self.disk.torn = false;
        }
        file.write_all(line.as_bytes())
            .map_err(|e| StoreError::io(&path, e))
    }

    /// 生きている行の合計（バイト）。
    fn live_len(&self) -> u64 {
        let header = encode(&RecordRef::Header {
            version: FORMAT_VERSION,
        })
        .map_or(0, |l| l.len());
        let head_line = if self.head < self.entries.len() {
            self.disk.head_line
        } else {
            0
        };
        (header + self.disk.lines.iter().sum::<usize>() + head_line) as u64
    }

    /// 再生で捨てられる行が、生きている行より多くなったら書き直す。
    fn compact_if_needed(&mut self, root: &Path) -> Result<(), StoreError> {
        let live = self.live_len();
        if self.disk.valid_len.saturating_sub(live) > live {
            self.rewrite(root)?;
        }
        Ok(())
    }

    /// メモリの状態からファイル全体を書き直す（tmp に書いて rename。かつての `history.json` も消す）。
    fn rewrite(&mut self, root: &Path) -> Result<(), StoreError> {
        let dir = root.join(WORK_DIR);
        fs::create_dir_all(&dir).map_err(|e| StoreError::io(&dir, e))?;
        let target = root.join(HISTORY_FILE);
        let tmp = dir.join("history.jsonl.tmp");
        let mut lines = Vec::with_capacity(self.entries.len());
        let mut head_line = 0;
        let mut total = 0;
        let mut out =
            std::io::BufWriter::new(fs::File::create(&tmp).map_err(|e| StoreError::io(&tmp, e))?);
        let mut put = |line: &str| -> Result<(), StoreError> {
            total += line.len() as u64;
            out.write_all(line.as_bytes())
                .map_err(|e| StoreError::io(&tmp, e))
        };
        put(&encode(&RecordRef::Header {
            version: FORMAT_VERSION,
        })?)?;
        for entry in &self.entries {
            let line = encode(&RecordRef::Entry(entry))?;
            lines.push(line.len());
            put(&line)?;
        }
        if self.head < self.entries.len() {
            let line = encode(&RecordRef::Head { head: self.head })?;
            head_line = line.len();
            put(&line)?;
        }
        out.flush().map_err(|e| StoreError::io(&tmp, e))?;
        drop(out);
        fs::rename(&tmp, &target).map_err(|e| StoreError::io(&target, e))?;
        let _ = fs::remove_file(root.join(LEGACY_HISTORY_FILE));
        self.disk = Disk {
            usable: true,
            valid_len: total,
            torn: false,
            lines,
            head_line,
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests;
