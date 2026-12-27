//! 部品の形状ファイル（`shapes/<名前>.glb`）の書き込み。バイナリなので [`crate::FileSet`]・revision・編集の履歴の外にあり、
//! 設計のファイルとは別にここで置く。名前と中身の検査は呼び出し側（`fune_service::shape_file`）がする。

use crate::error::StoreError;
use crate::layout::SHAPES_DIR;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// `shapes/<file>` に置く（あれば置き換える）。読み手が書きかけを見ないよう、同じディレクトリの tmp に書いてから名前を変える。
/// `shapes` がシンボリックリンクなら断る（設計の外に書かない）。書き込みロック（[`crate::lock::ProjectLock`]）を持って呼ぶ。
pub fn write(root: &Path, file: &str, contents: &[u8]) -> Result<(), StoreError> {
    let dir = root.join(SHAPES_DIR);
    match fs::create_dir(&dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(StoreError::io(&dir, e)),
        _ => {}
    }
    let is_dir = fs::symlink_metadata(&dir)
        .map_err(|e| StoreError::io(&dir, e))?
        .is_dir();
    if !is_dir {
        let e = io::Error::from(io::ErrorKind::NotADirectory);
        return Err(StoreError::io(&dir, e));
    }
    let tmp = dir.join(format!(".{file}.tmp"));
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
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(contents)
}
