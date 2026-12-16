//! 複数ファイルにまたがる変更をまとめて反映する（tmp ＋ rename、失敗したら戻す）。
//!
//! 1. 準備: 書くファイルをすべて同じディレクトリの tmp（`.<名前>.tmp`）に書き出す。失敗しても正本は無傷。
//! 2. 退避: 上書き・削除するファイルを `.<名前>.bak` に複製する。
//! 3. 反映: tmp を rename で置き換え、削除対象を消す。途中で失敗したら反映済みの分を退避から戻し、
//!    新規作成した分は消してからエラーを返す。
//!
//! tmp と退避は新規作成で開く（既にあれば残骸として消してから作る。シンボリックリンクを辿って外を書き換えない）。
//! 書き込み先はプロジェクトの中だけ（絶対パス・`..` を含むパスは拒む）。
//! tmp と退避は `.` で始まるので、読み込み（[`crate::read::scan`]）には見えない。
//! 反映の最中にプロセスごと落ちた場合は退避が残るので、人が戻せる。

use super::FileChange;
use crate::error::StoreError;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}.{suffix}"))
}

fn fail(message: String) -> StoreError {
    StoreError::Commit { message }
}

/// 書き込み先がプロジェクトの中か（相対パスで、`..`・ルート・ドライブを含まない）。
fn is_inside(path: &str) -> bool {
    !path.is_empty()
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// 新規作成で書く。既にあるもの（シンボリックリンクを含む）は、辿らずに消してから作る。
fn write_fresh(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = create_fresh(path)?;
    file.write_all(contents)
}

fn create_fresh(path: &Path) -> io::Result<fs::File> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

/// `from` の複製を新規作成の `to` に作る（権限も写す）。
fn copy_fresh(from: &Path, to: &Path) -> io::Result<()> {
    let mut source = fs::File::open(from)?;
    let mut dest = create_fresh(to)?;
    io::copy(&mut source, &mut dest)?;
    dest.set_permissions(source.metadata()?.permissions())
}

/// tmp を、まだ無い `target` として置く。既にあれば（確認のあとに作られた）`AlreadyExists` で失敗する。
/// ハードリンクで作れない場所（FAT・一部のネットワークのファイルシステム）では、`rename` で置く。
fn create_new_from(
    tmp: &Path,
    target: &Path,
    rename: &impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    match fs::hard_link(tmp, target) {
        Ok(()) => {
            let _ = fs::remove_file(tmp);
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => rename(tmp, target),
    }
}

/// 変更をまとめて反映する。失敗したら変更前の状態へ戻してからエラーを返す。
pub fn commit(root: &Path, changes: &[FileChange]) -> Result<(), StoreError> {
    commit_with(root, changes, |from, to| fs::rename(from, to))
}

/// [`commit`] の本体。`rename` は tmp を正本の名前にする 1 手（試験で失敗させるために差し替えられる）。
fn commit_with(
    root: &Path,
    changes: &[FileChange],
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), StoreError> {
    if let Some(bad) = changes.iter().find(|c| !is_inside(&c.path)) {
        return Err(fail(format!(
            "`{}` is not a path inside the project",
            bad.path
        )));
    }
    let targets: Vec<PathBuf> = changes.iter().map(|c| root.join(&c.path)).collect();
    let tmps = prepare(changes, &targets)?;
    let backups = match back_up(&targets) {
        Ok(b) => b,
        Err(e) => {
            cleanup(&tmps);
            return Err(e);
        }
    };
    for (applied, (change, target)) in changes.iter().zip(&targets).enumerate() {
        let result = match &change.after {
            // 新規作成（`before` が無い）は、確認のあとに別のプロセスが作ったファイルを置き換えない
            Some(_) if change.before.is_none() => {
                create_new_from(&sibling(target, "tmp"), target, &rename)
            }
            Some(_) => rename(&sibling(target, "tmp"), target),
            None if target.exists() => fs::remove_file(target),
            None => Ok(()),
        };
        if let Err(error) = result {
            let restored = roll_back(&targets[..applied], &backups);
            cleanup(&tmps);
            if restored {
                cleanup(&backups);
            }
            return Err(fail(format!(
                "Could not apply {}: {error} ({})",
                target.display(),
                if restored {
                    "rolled back to the previous state"
                } else {
                    "could not roll back; restore from the .*.bak files"
                }
            )));
        }
    }
    cleanup(&backups);
    remove_empty_dirs(root, changes);
    Ok(())
}

/// 書くファイルを tmp に書き出す。
fn prepare(changes: &[FileChange], targets: &[PathBuf]) -> Result<Vec<PathBuf>, StoreError> {
    let mut tmps = Vec::new();
    for (change, target) in changes.iter().zip(targets) {
        let Some(contents) = &change.after else {
            continue;
        };
        let tmp = sibling(target, "tmp");
        let written = target
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| write_fresh(&tmp, contents.as_bytes()));
        if let Err(error) = written {
            cleanup(&tmps);
            let _ = fs::remove_file(&tmp);
            return Err(fail(format!("Cannot write {}: {error}", tmp.display())));
        }
        tmps.push(tmp);
    }
    Ok(tmps)
}

/// 既存のファイルを退避する。退避したファイルの (元, 退避先)。
fn back_up(targets: &[PathBuf]) -> Result<Vec<PathBuf>, StoreError> {
    let mut backups = Vec::new();
    for target in targets {
        if !target.exists() {
            continue;
        }
        let backup = sibling(target, "bak");
        if let Err(error) = copy_fresh(target, &backup) {
            cleanup(&backups);
            return Err(fail(format!(
                "Cannot back up {}: {error}",
                target.display()
            )));
        }
        backups.push(backup);
    }
    Ok(backups)
}

/// 反映済みの分を戻す。退避があれば戻し、無ければ（新規作成なら）消す。
fn roll_back(applied: &[PathBuf], backups: &[PathBuf]) -> bool {
    let mut ok = true;
    for target in applied {
        let backup = sibling(target, "bak");
        let result = if backups.contains(&backup) {
            fs::copy(&backup, target).map(|_| ())
        } else if target.exists() {
            fs::remove_file(target)
        } else {
            Ok(())
        };
        ok &= result.is_ok();
    }
    ok
}

fn cleanup(paths: &[PathBuf]) {
    for path in paths {
        // 掃除の失敗は致命ではない（`.` 始まりなので読み込みには見えない）。
        let _ = fs::remove_file(path);
    }
}

/// 削除・移動で空になったディレクトリ（`parts/`・`catalog/` の下など）を消す（git は空のディレクトリを持たないため）。
fn remove_empty_dirs(root: &Path, changes: &[FileChange]) {
    for change in changes.iter().filter(|c| c.after.is_none()) {
        let mut dir = root.join(&change.path);
        while let Some(parent) = dir.parent().map(Path::to_path_buf) {
            if parent == root || fs::remove_dir(&parent).is_err() {
                break;
            }
            dir = parent;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(path: &str, before: Option<&str>, after: Option<&str>) -> FileChange {
        FileChange {
            path: path.into(),
            before: before.map(Into::into),
            after: after.map(Into::into),
        }
    }

    #[test]
    fn writes_and_removes_files_atomically() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("parts/A")).unwrap();
        fs::write(dir.path().join("parts/A/X.toml"), "old").unwrap();
        let changes = vec![
            change("parts/A/X.toml", Some("old"), None),
            change("parts/B/X.toml", None, Some("new")),
        ];
        commit(dir.path(), &changes).unwrap();
        assert!(!dir.path().join("parts/A").exists());
        assert_eq!(
            fs::read_to_string(dir.path().join("parts/B/X.toml")).unwrap(),
            "new"
        );
        let leftovers: Vec<_> = fs::read_dir(dir.path().join("parts/B"))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with('.'))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn rolls_back_when_a_step_fails() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.toml"), "a0").unwrap();
        // ディレクトリを置いておくと、そこへの rename は失敗する。
        fs::create_dir_all(dir.path().join("b.toml/inner")).unwrap();
        let changes = vec![
            change("a.toml", Some("a0"), Some("a1")),
            change("b.toml", None, Some("b1")),
        ];
        assert!(commit(dir.path(), &changes).is_err());
        assert_eq!(fs::read_to_string(dir.path().join("a.toml")).unwrap(), "a0");
    }

    /// 反映の途中（1 つ目は反映済み、2 つ目で失敗）でも、1 つ目が元に戻り、新規のファイルが残らない。
    #[test]
    fn rolls_back_applied_files_when_a_later_rename_fails() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.toml"), "a0").unwrap();
        fs::write(dir.path().join("b.toml"), "b0").unwrap();
        let changes = vec![
            change("a.toml", Some("a0"), Some("a1")),
            change("c.toml", None, Some("c1")),
            change("b.toml", Some("b0"), Some("b1")),
        ];
        let calls = std::cell::Cell::new(0);
        let result = commit_with(dir.path(), &changes, |from, to| {
            calls.set(calls.get() + 1);
            if calls.get() == 2 {
                Err(io::Error::other("injected"))
            } else {
                fs::rename(from, to)
            }
        });
        assert!(matches!(result, Err(StoreError::Commit { .. })));
        assert_eq!(fs::read_to_string(dir.path().join("a.toml")).unwrap(), "a0");
        assert!(!dir.path().join("c.toml").exists());
        assert_eq!(fs::read_to_string(dir.path().join("b.toml")).unwrap(), "b0");
        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with('.'))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    /// 既存の `.tmp`・`.bak` がシンボリックリンクでも、リンク先を書き換えない（#696）。
    #[cfg(unix)]
    #[test]
    fn does_not_write_through_symlinked_tmp_or_backup() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let precious = outside.path().join("precious");
        fs::write(&precious, "PRECIOUS").unwrap();
        fs::write(dir.path().join("fune.toml"), "old").unwrap();
        symlink(&precious, dir.path().join(".fune.toml.tmp")).unwrap();
        symlink(&precious, dir.path().join(".fune.toml.bak")).unwrap();
        commit(dir.path(), &[change("fune.toml", Some("old"), Some("new"))]).unwrap();
        assert_eq!(fs::read_to_string(&precious).unwrap(), "PRECIOUS");
        let target = dir.path().join("fune.toml");
        assert!(!fs::symlink_metadata(&target).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "new");
    }

    /// プロジェクトの外を指すパスには書かない（#696）。
    #[test]
    fn refuses_paths_outside_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let abs = outside.path().join("x.toml").display().to_string();
        for path in ["../outside.toml", "a/../../outside.toml", abs.as_str()] {
            let result = commit(dir.path(), &[change(path, None, Some("x"))]);
            assert!(matches!(result, Err(StoreError::Commit { .. })), "{path}");
        }
        assert!(!outside.path().join("x.toml").exists());
        assert!(!dir.path().join("../outside.toml").exists());
    }

    /// 新規作成のファイルが、確認のあとに別の書き手に作られていたら、上書きせず失敗して元に戻す（#696）。
    #[test]
    fn a_new_file_does_not_replace_one_created_meanwhile() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.toml"), "a0").unwrap();
        fs::write(dir.path().join("b.toml"), "theirs").unwrap();
        let changes = vec![
            change("a.toml", Some("a0"), Some("a1")),
            // 読んだときには無かった（before が無い）が、今はある
            change("b.toml", None, Some("mine")),
        ];
        // 退避は既存のファイルを退避してしまうので、反映の手だけを確かめる
        let result = commit(dir.path(), &changes);
        assert!(matches!(result, Err(StoreError::Commit { .. })));
        assert_eq!(fs::read_to_string(dir.path().join("a.toml")).unwrap(), "a0");
        assert_eq!(
            fs::read_to_string(dir.path().join("b.toml")).unwrap(),
            "theirs"
        );
    }
}
