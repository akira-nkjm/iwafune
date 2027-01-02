//! 部品の形状ファイル（`shapes/<名前>.glb`）の読み込みと書き込み。バイナリなので [`crate::FileSet`]・revision・編集の履歴の外にあり、
//! 設計のファイルとは別にここで扱う。名前と中身の検査は呼び出し側（`fune_service::shape_file`）がする。

use crate::error::StoreError;
use crate::layout::SHAPES_DIR;
use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;

/// 形状ファイルを読めない理由。
#[derive(Debug, thiserror::Error)]
pub enum ShapeReadError {
    #[error("not found")]
    NotFound,
    /// `shapes` がディレクトリでない（シンボリックリンクを含む）。
    #[error("{SHAPES_DIR} is not a regular directory")]
    LinkedDirectory,
    /// 通常のファイルでない（シンボリックリンクを含む）。
    #[error("not a regular file")]
    NotRegular,
    #[error("larger than the limit")]
    TooLarge,
    #[error(transparent)]
    Io(io::Error),
}

impl From<io::Error> for ShapeReadError {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            ErrorKind::NotFound => ShapeReadError::NotFound,
            _ => ShapeReadError::Io(e),
        }
    }
}

/// `shapes/<file>` を読む。`shapes` とファイルのシンボリックリンクはたどらない（設計の外を読まない）。
/// 読み始めてからファイルが伸びても、`max_bytes` を超えて読み込まない。
pub fn read(root: &Path, file: &str, max_bytes: u64) -> Result<Vec<u8>, ShapeReadError> {
    let dir = root.join(SHAPES_DIR);
    if !fs::symlink_metadata(&dir)?.is_dir() {
        return Err(ShapeReadError::LinkedDirectory);
    }
    let path = dir.join(file);
    let named = fs::symlink_metadata(&path)?;
    if !named.is_file() {
        return Err(ShapeReadError::NotRegular);
    }
    let opened = File::open(&path)?;
    // 調べてから開くまでにリンクへ差し替えられていれば、別のファイルになる
    if !same_file(&named, &opened.metadata()?) {
        return Err(ShapeReadError::NotRegular);
    }
    read_at_most(opened, max_bytes)
}

fn read_at_most(source: impl Read, max_bytes: u64) -> Result<Vec<u8>, ShapeReadError> {
    let mut bytes = Vec::new();
    source
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).map_or(true, |n| n > max_bytes) {
        return Err(ShapeReadError::TooLarge);
    }
    Ok(bytes)
}

#[cfg(unix)]
fn same_file(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

/// ファイルの番号を std で比べられない環境では、種類だけを見る。
#[cfg(not(unix))]
fn same_file(_: &Metadata, b: &Metadata) -> bool {
    b.is_file()
}

/// `shapes/<file>` に置く（あれば置き換える）。読み手が書きかけを見ないよう、同じディレクトリの tmp に書いてから名前を変える。
/// `shapes` がシンボリックリンクなら断る（設計の外に書かない）。書き込みロック（[`crate::lock::ProjectLock`]）を持って呼ぶ。
pub fn write(root: &Path, file: &str, contents: &[u8]) -> Result<(), StoreError> {
    let dir = root.join(SHAPES_DIR);
    match fs::create_dir(&dir) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(StoreError::io(&dir, e)),
        _ => {}
    }
    let is_dir = fs::symlink_metadata(&dir)
        .map_err(|e| StoreError::io(&dir, e))?
        .is_dir();
    if !is_dir {
        let e = io::Error::from(ErrorKind::NotADirectory);
        return Err(StoreError::io(&dir, e));
    }
    // 名前の長さの上限まで使う `file` も置けるよう、`file` から作らない（ロックがあるので、書き手はひとりだけ）
    let tmp = dir.join(".shape.tmp");
    let target = dir.join(file);
    let written = write_fresh(&tmp, contents).and_then(|()| fs::rename(&tmp, &target));
    written.map_err(|e| {
        // 書けなかった tmp は残さない（消せなくても、`.` で始まるので読まれない）
        let _ = fs::remove_file(&tmp);
        StoreError::io(&target, e)
    })
}

/// 前に残った tmp（シンボリックリンクを含む）は、辿らずに消してから作る。
fn write_fresh(path: &Path, contents: &[u8]) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(contents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_grows_while_it_is_read_stops_at_the_limit() {
        assert_eq!(read_at_most(&[7u8; 4][..], 4).unwrap(), [7; 4]);
        // 終わりのない入力でも止まる
        assert!(matches!(
            read_at_most(io::repeat(7), 4),
            Err(ShapeReadError::TooLarge)
        ));
    }
}
