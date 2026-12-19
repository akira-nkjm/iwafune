//! 複数ファイルにまたがる変更をまとめて反映する（tmp ＋ rename、失敗したら戻す）。
//!
//! 1. 準備: 書くファイルをすべて同じディレクトリの tmp（`.<名前>.tmp`）に書き出す。失敗しても正本は無傷。
//! 2. 退避: 上書き・削除するファイルを `.<名前>.bak` に複製する。
//! 3. 反映: tmp を rename で置き換え、削除対象を消す。途中で失敗したら反映済みの分を退避から戻し、
//!    新規作成した分は消してからエラーを返す。
//!    中身を写す新規作成の書きかけを消せなかったときは、そのパスを誤りに書き、「前の状態へ戻した」とは報告しない（`partial`）。
//!
//! tmp と退避は新規作成で開く（既にあれば残骸として消してから作る。シンボリックリンクを辿って外を書き換えない）。
//! 書き込み先はプロジェクトの中だけ（絶対パス・`..` を含むパス、外を指すシンボリックリンクの下は拒む）。
//! 新規作成は先にあるファイルを置き換えない（ハードリンクで置き、張れない場所でも `create_new` で置く）。
//! tmp と退避は `.` で始まるので、読み込み（[`crate::read::scan`]）には見えない。
//! 反映の最中にプロセスごと落ちた場合は退避が残るので、人が戻せる。

mod noreplace;
mod partial;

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
/// ハードリンクで作れない場所（FAT・一部のネットワークのファイルシステム）では、`rename` は先にあるファイルを
/// 置き換えてしまうので使わず、まず置き換えない名前の変更（Linux の `RENAME_NOREPLACE`。[`noreplace`]）で完成した tmp を置く。
/// それも使えないときだけ、排他的な新規作成（`create_new`）で中身を写す（先にあれば `AlreadyExists`。
/// この最後の手は、写している間は読み側に書きかけが見え、写している最中に落ちると書きかけが残る）。
fn create_new_from(
    tmp: &Path,
    target: &Path,
    link: &impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    match link(tmp, target) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
        Err(_) => {
            // 完成した tmp をそのまま置ける環境ならそうする（書きかけを読み側に見せない）。使えないときだけ中身を写す
            match noreplace::rename_noreplace(tmp, target) {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::Unsupported => {}
                Err(e) => return Err(e),
            }
            let mut source = fs::File::open(tmp)?;
            let mut dest = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(target)?;
            if let Err(e) = io::copy(&mut source, &mut dest) {
                // 書きかけを残さない（自分が作ったファイルなので消してよい）。消せなければ、残ったことを誤りに書く
                drop(dest);
                return Err(partial::discard(target, e, fs::remove_file(target)));
            }
        }
    }
    let _ = fs::remove_file(tmp);
    Ok(())
}

/// 書き込み先の、実在する最も深い祖先ディレクトリが、シンボリックリンクを解いてもプロジェクトの中にあるか。
/// 字句の検査（[`is_inside`]）は `catalog/link`（外を指すリンク）の下への書き込みを止められない。
/// 検査と書き込みの間にリンクを差し替える競合までは防がない（ルートの FD を基準にした書き込みが要る）。
fn ensure_inside_root(root: &Path, changes: &[FileChange]) -> Result<(), StoreError> {
    let real_root = root
        .canonicalize()
        .map_err(|e| fail(format!("Cannot resolve {}: {e}", root.display())))?;
    for change in changes {
        let target = root.join(&change.path);
        let real = target
            .ancestors()
            .skip(1)
            .find_map(|dir| dir.canonicalize().ok())
            .unwrap_or_else(|| real_root.clone());
        if !real.starts_with(&real_root) {
            return Err(fail(format!(
                "`{}` is not a path inside the project (a directory on the way is a link to {})",
                change.path,
                real.display()
            )));
        }
    }
    Ok(())
}

/// 変更をまとめて反映する。失敗したら変更前の状態へ戻してからエラーを返す。
pub fn commit(root: &Path, changes: &[FileChange]) -> Result<(), StoreError> {
    commit_with(
        root,
        changes,
        |from, to| fs::rename(from, to),
        |from, to| fs::hard_link(from, to),
    )
}

/// [`commit`] の本体。`rename` は tmp を正本の名前にする 1 手、`link` は新規作成で tmp から正本へハードリンクを張る 1 手
/// （試験で失敗させるために差し替えられる）。
fn commit_with(
    root: &Path,
    changes: &[FileChange],
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
    link: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), StoreError> {
    if let Some(bad) = changes.iter().find(|c| !is_inside(&c.path)) {
        return Err(fail(format!(
            "`{}` is not a path inside the project",
            bad.path
        )));
    }
    if changes.iter().any(|c| c.after.is_some()) {
        // 新しいプロジェクト（`project::init`・`demo::init`）は、まだ無いルートに書く。包含検査はルートを解決するので先に作る
        fs::create_dir_all(root)
            .map_err(|e| fail(format!("Cannot create {}: {e}", root.display())))?;
    }
    ensure_inside_root(root, changes)?;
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
                create_new_from(&sibling(target, "tmp"), target, &link)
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
                rollback_note(restored, partial::is_left_behind(&error))
            )));
        }
    }
    cleanup(&backups);
    remove_empty_dirs(root, changes);
    Ok(())
}

/// 反映に失敗したときの、戻した結果の説明。`restored` はほかの反映済みの分を戻せたか、`left_behind` は失敗した新規作成の
/// 書きかけが正本の名前に残ったか（残っていれば、ほかを戻せても前の状態ではない）。
fn rollback_note(restored: bool, left_behind: bool) -> &'static str {
    match (restored, left_behind) {
        (false, _) => "could not roll back; restore from the .*.bak files",
        (true, true) => "rolled back the other files, but the partial file is left; remove it",
        (true, false) => "rolled back to the previous state",
    }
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

    /// 失敗した新規作成の書きかけが残ったら、ほかを戻せても「前の状態へ戻した」とは言わない。
    #[test]
    fn a_partial_file_left_behind_is_not_reported_as_rolled_back() {
        assert_eq!(
            rollback_note(true, false),
            "rolled back to the previous state"
        );
        assert!(!rollback_note(true, true).contains("previous state"));
        assert!(rollback_note(true, true).contains("partial file"));
        assert!(rollback_note(false, true).contains("could not roll back"));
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
        let result = commit_with(
            dir.path(),
            &changes,
            |from, to| {
                calls.set(calls.get() + 1);
                if calls.get() == 2 {
                    Err(io::Error::other("injected"))
                } else {
                    fs::rename(from, to)
                }
            },
            |from, to| fs::hard_link(from, to),
        );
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

    /// ハードリンクを張れない場所でも、新規作成は先にあったファイルを置き換えない（#727）。
    #[test]
    fn a_new_file_does_not_replace_a_rival_without_hard_links() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("b.toml"), "theirs").unwrap();
        let unsupported = |_: &Path, _: &Path| Err(io::Error::from(io::ErrorKind::Unsupported));
        let result = commit_with(
            dir.path(),
            &[change("b.toml", None, Some("mine"))],
            |from, to| fs::rename(from, to),
            unsupported,
        );
        assert!(matches!(result, Err(StoreError::Commit { .. })));
        assert_eq!(
            fs::read_to_string(dir.path().join("b.toml")).unwrap(),
            "theirs"
        );
        // 先に無ければ、ハードリンク無しでも書ける
        let result = commit_with(
            dir.path(),
            &[change("c.toml", None, Some("mine"))],
            |from, to| fs::rename(from, to),
            unsupported,
        );
        assert!(result.is_ok());
        assert_eq!(
            fs::read_to_string(dir.path().join("c.toml")).unwrap(),
            "mine"
        );
    }

    /// 祖先がプロジェクトの外を指すシンボリックリンクなら、その下には書かない（#727）。
    #[cfg(unix)]
    #[test]
    fn refuses_to_write_below_a_symlinked_directory_that_leaves_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
        let result = commit(dir.path(), &[change("link/NEW.toml", None, Some("x"))]);
        assert!(matches!(result, Err(StoreError::Commit { .. })));
        assert!(fs::read_dir(outside.path()).unwrap().next().is_none());
        // プロジェクトの中を指すリンクと、まだ無いディレクトリへの書き込みは通る
        fs::create_dir_all(dir.path().join("real")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("real"), dir.path().join("inner")).unwrap();
        commit(dir.path(), &[change("inner/A.toml", None, Some("a"))]).unwrap();
        commit(dir.path(), &[change("new/dir/B.toml", None, Some("b"))]).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("real/A.toml")).unwrap(),
            "a"
        );
    }

    /// ハードリンクを張れない場所でも、新規作成の正本は完成した tmp として置かれる（途中までの本文を読み側に見せない。PR #748）。
    /// `RENAME_NOREPLACE` に対応する環境では、中身を写さず tmp そのもの（同じ i-node）が現れる。対応しない環境では
    /// 排他的な作成と複製に倒れるので i-node は別になるが、本文は同じ（既にあるファイルを置き換えない確認は別の試験）。
    #[cfg(target_os = "linux")]
    #[test]
    fn a_new_file_without_hard_links_appears_as_the_finished_temporary_file() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        // この環境の置き換えない名前の変更が使えるか（使えないなら、複製に倒れる経路を確かめる）
        let probe_from = dir.path().join("probe-from");
        fs::write(&probe_from, "p").unwrap();
        let supported = match noreplace::rename_noreplace(&probe_from, &dir.path().join("probe-to"))
        {
            Ok(()) => true,
            Err(e) => {
                assert_eq!(e.kind(), io::ErrorKind::Unsupported, "{e}");
                false
            }
        };
        let tmp_inode = std::cell::Cell::new(0);
        let unsupported = |from: &Path, _: &Path| {
            tmp_inode.set(fs::metadata(from).unwrap().ino());
            Err(io::Error::from(io::ErrorKind::Unsupported))
        };
        commit_with(
            dir.path(),
            &[change("c.toml", None, Some("mine"))],
            |from, to| fs::rename(from, to),
            unsupported,
        )
        .unwrap();
        let target = fs::metadata(dir.path().join("c.toml")).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("c.toml")).unwrap(),
            "mine"
        );
        if supported {
            assert_eq!(target.ino(), tmp_inode.get());
        }
    }
}
