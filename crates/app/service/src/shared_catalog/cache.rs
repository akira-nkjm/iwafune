//! commit の中身をキャッシュ（`.fune/catalogs/<名前>/<commit>/`）に置く。読む側（fune-store）は、このディレクトリが
//! あれば中身が揃っているとみなすので、一時ディレクトリに書いてから名前を変える。

use super::git::{Mirror, io_error};
use crate::error::{Result, ServiceError};
use fune_store::layout::{SHARED_CATALOG_DIRS, is_cache_key, is_cacheable, shared_catalog_dir};
use std::path::{Path, PathBuf};

/// commit の中身がキャッシュにあり、読めるか（読めないディレクトリは「ある」とみなさない。作り直す）。
pub(super) fn exists(root: &Path, name: &str, commit: &str) -> bool {
    if !is_cache_key(name, commit) {
        return false;
    }
    let dir = root.join(shared_catalog_dir(name, commit));
    dir.is_dir() && fune_store::read::read_cache(&dir).is_ok()
}

/// `root` の下の `rel` までの途中（と `rel` 自身）に、シンボリックリンクが無いことを確かめる。あれば誤りにする。
/// キャッシュの修復は権限を変えて消すので、`.fune/catalogs/<名前>` などがプロジェクトの外を指すリンクだと、外を壊してしまう。
/// まだ無いところから先は見ない。確認と操作の間にリンクを差し替える競合までは防がない。
pub(super) fn ensure_not_linked(root: &Path, rel: impl AsRef<Path>) -> Result<()> {
    let mut path = root.to_path_buf();
    for part in rel.as_ref().components() {
        path.push(part);
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(ServiceError::Data(format!(
                    "{} is a symbolic link; the shared catalog cache is not touched through links",
                    path.display()
                )));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io_error(&path, &e)),
        }
    }
    Ok(())
}

/// 読めないキャッシュのディレクトリを消す（権限が外れた中のディレクトリも、開けるようにしてから消す）。
fn discard(dir: &Path) -> Result<()> {
    make_traversable(dir);
    std::fs::remove_dir_all(dir).map_err(|e| io_error(dir, &e))
}

#[cfg(unix)]
fn make_traversable(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            make_traversable(&entry.path());
        }
    }
}

#[cfg(not(unix))]
fn make_traversable(_dir: &Path) {}

/// commit の `catalog/`・`sources/`（どちらもディレクトリの下も）の `.toml` をキャッシュに置く（既にあれば何もしない）。
pub(super) fn extract(root: &Path, name: &str, mirror: &Mirror, commit: &str) -> Result<()> {
    if !is_cache_key(name, commit) {
        return Err(ServiceError::Data(format!(
            "Cannot use commit `{commit}` as a cache name"
        )));
    }
    if exists(root, name, commit) {
        return Ok(());
    }
    let rel = shared_catalog_dir(name, commit);
    ensure_not_linked(root, &rel)?;
    let dir = root.join(rel);
    if dir.exists() {
        // あるのに読めないキャッシュ（`exists` が偽）。名前を変えて置けないので、先に消す
        discard(&dir)?;
    }
    let tmp = PathBuf::from(format!("{}.tmp-{}", dir.display(), std::process::id()));
    fresh_dir(&tmp)?;
    // 置く前に、読む側（store）と同じ読み方で読めるか確かめる（読めないものを置いて lock を書かない）
    let result = write_all(&tmp, mirror, commit)
        .and_then(|()| check_readable(&tmp))
        .and_then(|()| std::fs::rename(&tmp, &dir).map_err(|e| io_error(&dir, &e)));
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    result
}

/// 書いたキャッシュを、読む側と同じ関数（`read_cache`）で読めるか確かめる。
fn check_readable(dir: &Path) -> Result<()> {
    fune_store::read::read_cache(dir)
        .map(drop)
        .map_err(|e| ServiceError::Data(format!("The fetched catalog cannot be read: {e}")))
}

/// 展開先の一時ディレクトリを、空の作りたてにする。前の実行の残りが消せなければ（権限・リンクなど）、その中へは展開せず誤りにする。
/// 消せないディレクトリへ展開すると、その中のリンクをたどってキャッシュの外のファイルを上書きしかねない。
fn fresh_dir(tmp: &Path) -> Result<()> {
    match std::fs::remove_dir_all(tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(io_error(tmp, &e)),
    }
    if let Some(parent) = tmp.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_error(parent, &e))?;
    }
    // 既にあれば失敗する（今回作った空のディレクトリにだけ展開する）
    std::fs::create_dir(tmp).map_err(|e| io_error(tmp, &e))
}

fn write_all(tmp: &Path, mirror: &Mirror, commit: &str) -> Result<()> {
    for sub in SHARED_CATALOG_DIRS {
        for (path, bytes) in mirror.files_in(commit, sub)? {
            let Some(file) = path.strip_prefix(&format!("{sub}/")) else {
                continue;
            };
            // 品も出典もディレクトリの下まで置く（条件は `layout::is_cacheable`）
            if !is_cacheable(file) {
                continue;
            }
            let target = tmp.join(sub).join(file);
            let dir = target.parent().unwrap_or(tmp);
            std::fs::create_dir_all(dir).map_err(|e| io_error(dir, &e))?;
            std::fs::write(&target, bytes).map_err(|e| io_error(&target, &e))?;
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    /// 読めないキャッシュは「ある」とみなさず、消してから作り直せる（#727）。
    #[test]
    fn an_unreadable_cache_is_not_complete_and_is_discarded() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join(shared_catalog_dir("lab", COMMIT));
        std::fs::create_dir_all(cache.join("catalog")).unwrap();
        std::fs::write(cache.join("catalog/rw.toml"), "kind = \"x\"\n").unwrap();
        assert!(exists(dir.path(), "lab", COMMIT));
        let broken = cache.join("catalog");
        std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&broken).is_ok() {
            // root では読めてしまう
            std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }
        assert!(!exists(dir.path(), "lab", COMMIT));
        discard(&cache).unwrap();
        assert!(!cache.exists());
    }

    /// 前の実行が残した一時ディレクトリが消せないとき（読み取り専用で、中に外を指すリンクがある）は、その中へ展開せず、
    /// リンク先の外のファイルを書き換えない（PR #748）。
    #[test]
    fn a_temporary_directory_that_cannot_be_removed_is_not_extracted_into() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("rw.toml"), "kept").unwrap();
        let tmp = dir.path().join("lab-0123.tmp-1");
        std::fs::create_dir_all(&tmp).unwrap();
        std::os::unix::fs::symlink(outside.path(), tmp.join("catalog")).unwrap();
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o500)).unwrap();
        let result = fresh_dir(&tmp);
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o700)).unwrap();
        if result.is_ok() {
            // root では消せてしまう
            return;
        }
        assert!(tmp.join("catalog").is_symlink());
        assert_eq!(
            std::fs::read_to_string(outside.path().join("rw.toml")).unwrap(),
            "kept"
        );
    }
}
