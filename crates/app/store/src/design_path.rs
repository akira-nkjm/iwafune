//! Op を通さずに書き出す先が、設計のファイルに当たるかの判定（リンク・`..`・まだ無いファイルを含む）。

use crate::fileset::FileSet;
use crate::layout::{MANAGED_DIRS, is_design_file};
use fune_model::Design;
use std::path::{Component, Path, PathBuf};

/// `path` が、設計のファイルの置き場所（[`is_design_file`]）か、読んだ設計のファイル `files` のどれかのリンク先か、
/// fune が管理するディレクトリ（[`MANAGED_DIRS`]）のリンク先の中か。
/// `root` はプロジェクトのルート。
pub fn is_design_path(root: &Path, design: &Design, files: &FileSet, path: &Path) -> bool {
    let home = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    // リンク先がルートかその上なら、管理するファイルとほかのファイルを分けられないので見ない
    let managed: Vec<PathBuf> = MANAGED_DIRS
        .iter()
        .filter_map(|dir| root.join(dir).canonicalize().ok())
        .filter(|dir| !home.starts_with(dir))
        .collect();
    let is_place = |full: &Path| {
        if managed.iter().any(|dir| full.starts_with(dir)) {
            return true;
        }
        let rel = full.strip_prefix(&home).ok();
        rel.is_some_and(|rel| {
            let names: Vec<_> = rel.iter().map(|n| n.to_string_lossy()).collect();
            is_design_file(design, &names.join("/"))
        })
    };
    let read_from = |full: &Path| {
        let mut files = files.paths().map(|rel| root.join(rel));
        files.any(|file| file.canonicalize().is_ok_and(|real| real == full))
    };
    // 置き先の名前そのものと、リンクや大文字小文字の違いをたどった先の両方を見る
    let real = path.canonicalize();
    is_place(&located(path)) || real.is_ok_and(|full| is_place(&full) || read_from(&full))
}

/// 絶対パス。いちばん深い既存のディレクトリまではリンクをたどり、まだ無い残りは名前のまま足す（リンクは無いので、`..` は 1 つ戻る）。
fn located(path: &Path) -> PathBuf {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let real = full.ancestors().skip(1).find_map(|dir| {
        let rest = full.strip_prefix(dir).ok()?;
        let mut real = dir.canonicalize().ok()?;
        for name in rest.components() {
            match name {
                Component::ParentDir => {
                    real.pop();
                }
                name => real.push(name),
            }
        }
        Some(real)
    });
    real.unwrap_or(full)
}
