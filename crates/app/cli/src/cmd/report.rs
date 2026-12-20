//! `fune report export`: サービスが返したファイルの内容を `--out` に書く（書き出しは派生のファイルで、設計ファイルは変えない）。

use crate::args::{ReportCmd, ReportExportArgs};
use crate::output::{C, Out};
use anyhow::Context;
use fune_service::dto::{ReportExport, ReportRequest};
use fune_service::{Workspace, report};
use std::path::{Path, PathBuf};

mod atomic;
mod manifest;
use atomic::{remove_leftover_temps, write_replacing};
use manifest::{
    final_manifest, planned_manifest, read_manifest, remove_stale_figures, write_manifest,
    written_figures,
};

/// `fune report …`
pub fn run(ws: &Workspace, cmd: &ReportCmd, out: &Out) -> anyhow::Result<u8> {
    match cmd {
        ReportCmd::Export(a) => export(ws, a, out),
    }
}

fn export(ws: &Workspace, a: &ReportExportArgs, out: &Out) -> anyhow::Result<u8> {
    let items = a
        .items
        .iter()
        .map(|i| report::parse_item(i))
        .collect::<Result<Vec<_>, _>>()?;
    let result = report::export(
        ws,
        &ReportRequest {
            items,
            cases: a.cases.clone(),
            lang: report::parse_lang(&a.lang)?,
        },
    )?;
    let dir = out_dir(ws, a.out.as_deref());
    write_files(&dir, &result)?;
    if out.json {
        let paths: Vec<&str> = result.files.iter().map(|f| f.path.as_str()).collect();
        out.json(&serde_json::json!({
            "out": dir,
            "revision": result.revision,
            "files": paths,
            "unavailable": result.unavailable,
        }))?;
        return Ok(0);
    }
    out.ok(format!(
        "Wrote {} files to {} (revision {})",
        result.files.len(),
        dir.display(),
        result.revision
    ));
    print_unavailable(&result, out);
    Ok(0)
}

/// 出力先（`--out` の相対パスは今いる場所から、無ければプロジェクトの根の既定の場所）。
fn out_dir(ws: &Workspace, given: Option<&Path>) -> PathBuf {
    given.map_or_else(|| ws.root().join(report::DEFAULT_DIR), Path::to_path_buf)
}

/// 同じ出力先への書き出しを 1 つずつにするロックのファイル（出力先の直下。消さない）。
const LOCK: &str = ".fune-report-lock";

/// ファイルを書く。前回の書き出しが記録した図のうち、今回の出力に無く、中身が書いたときのままのものだけを消す（利用者の置いた図は消さない）。
///
/// 記録は図ごとに「書いた内容のハッシュ」を持つ。消すのは、今のファイルの内容のハッシュが記録と一致する図だけで、
/// 内容が違う・読めない・普通のファイルでない図は消さずに記録から外す。書く前に、今回の図を（これから書く内容のハッシュで）記録しておくので、
/// 途中で止まっても書いた図は次の書き出しで回収でき、書かなかった図の予約や作れなかった図は、後から利用者が同名のファイルを置いても
/// 内容が違うので消されない（失敗の後に記録を書き直す必要も無い）。ハッシュの無い旧形式の行は消さない（次の書き出しで記録から外れる）。
/// 消せなかった図は最後の記録にも残す（次回の書き出しで回収できる）。記録は一時ファイルから名前を変えて置き換え、書き出しの間は出力先のロックを持つ。
fn write_files(dir: &Path, result: &ReportExport) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("Cannot create {}", dir.display()))?;
    let _lock = lock_out_dir(dir)?;
    remove_leftovers(dir, result)?;
    let previous = read_manifest(dir)?;
    let current = written_figures(result);
    write_manifest(dir, &planned_manifest(&previous, &current))?;
    write_outputs(dir, result)?;
    let (survivors, failure) = remove_stale_figures(dir, &previous, &current);
    write_manifest(dir, &final_manifest(&current, survivors))?;
    failure.map_or(Ok(()), Err)
}

/// 前の書き出しが途中で止まって残した一時ファイルを、出力先と今回書き込む各ディレクトリから消す（ロックを持っている間なので、ほかの書き出しのものではない）。
fn remove_leftovers(dir: &Path, result: &ReportExport) -> anyhow::Result<()> {
    let mut dirs: Vec<PathBuf> = vec![dir.to_path_buf()];
    for f in &result.files {
        if let Some(parent) = dir.join(&f.path).parent()
            && !dirs.iter().any(|d| d == parent)
        {
            dirs.push(parent.to_path_buf());
        }
    }
    let refs: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
    remove_leftover_temps(&refs)
}

/// 出力のファイルを順に書く（どれも一時ファイルへ書いてから名前を変える）。
fn write_outputs(dir: &Path, result: &ReportExport) -> anyhow::Result<()> {
    for f in &result.files {
        let path = dir.join(&f.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Cannot create {}", parent.display()))?;
        }
        write_replacing(&path, f.content.as_bytes())?;
    }
    Ok(())
}

/// 出力先のロックを取る（ほかの書き出しが持っていれば終わるまで待つ）。ファイルを閉じると OS が解く。
fn lock_out_dir(dir: &Path) -> anyhow::Result<std::fs::File> {
    let path = dir.join(LOCK);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .with_context(|| format!("Cannot open {}", path.display()))?;
    file.lock()
        .with_context(|| format!("Cannot lock {}", path.display()))?;
    Ok(file)
}

fn print_unavailable(result: &ReportExport, out: &Out) {
    if result.unavailable.is_empty() {
        return;
    }
    let mut t = out.table(&["Item", "Case", "Not available because"]);
    for u in &result.unavailable {
        t.row(vec![
            C::Strong(u.item.as_str().to_owned()),
            C::Text(u.case.clone().unwrap_or_default()),
            C::Text(u.reason.clone()),
        ]);
    }
    t.print();
}

#[cfg(test)]
mod tests {
    use super::manifest::{MANIFEST, MANIFEST_TMP, Owned, content_hash};
    use super::*;

    fn export(paths: &[&str]) -> ReportExport {
        let files: Vec<_> = paths
            .iter()
            .map(|p| serde_json::json!({ "path": p, "content": "<svg/>" }))
            .collect();
        serde_json::from_value(serde_json::json!({
            "revision": "", "files": files, "unavailable": []
        }))
        .unwrap()
    }

    /// 内容を指定して作る（パスと内容の組）。
    fn export_with(files: &[(&str, &str)]) -> ReportExport {
        let files: Vec<_> = files
            .iter()
            .map(|(p, c)| serde_json::json!({ "path": p, "content": c }))
            .collect();
        serde_json::from_value(serde_json::json!({
            "revision": "", "files": files, "unavailable": []
        }))
        .unwrap()
    }

    #[test]
    fn re_export_removes_only_figures_it_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        std::fs::create_dir_all(&figs).unwrap();
        std::fs::write(figs.join("mine.svg"), "<svg/>").unwrap();
        write_files(dir.path(), &export(&["figs/a.svg", "figs/b.svg"])).unwrap();
        write_files(dir.path(), &export(&["figs/a.svg"])).unwrap();
        assert!(figs.join("a.svg").exists());
        assert!(
            !figs.join("b.svg").exists(),
            "stale generated figure is removed"
        );
        assert!(figs.join("mine.svg").exists(), "a user's figure is kept");
    }

    #[test]
    fn unreadable_manifest_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(MANIFEST)).unwrap();
        assert!(write_files(dir.path(), &export(&[])).is_err());
    }

    /// 読み取り専用の `figs/`（書けない・消せない）を作る。権限を無視する環境（root）では `None`。
    #[cfg(unix)]
    fn readonly(path: &Path) -> Option<()> {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::write(path.join("probe"), "x").is_ok() {
            std::fs::remove_file(path.join("probe")).unwrap();
            writable(path);
            return None;
        }
        Some(())
    }

    #[cfg(unix)]
    fn writable(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// 図を消せずに失敗した書き出し（`figs/` には何も書かない）は、エラーを返し、消せなかった図を記録に残して、次の書き出しで回収できる。
    #[cfg(unix)]
    #[test]
    fn failed_removal_keeps_ownership_of_new_and_old_figures() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        write_files(dir.path(), &export(&["figs/a.svg", "figs/old.svg"])).unwrap();
        if readonly(&figs).is_none() {
            return;
        }
        let err = write_files(dir.path(), &export_with(&[("data.json", "{}")])).unwrap_err();
        assert!(
            format!("{err:#}").contains("Cannot remove figs/"),
            "the removal is reached and fails: {err:#}"
        );
        let text = std::fs::read_to_string(dir.path().join(MANIFEST)).unwrap();
        for rel in ["figs/a.svg", "figs/old.svg"] {
            assert!(
                text.contains(&format!("{} {rel}\n", content_hash(b"<svg/>"))),
                "{rel} stays recorded: {text}"
            );
        }
        writable(&figs);
        write_files(dir.path(), &export_with(&[("data.json", "{}")])).unwrap();
        assert!(!figs.join("a.svg").exists());
        assert!(
            !figs.join("old.svg").exists(),
            "collected by the next export"
        );
    }

    /// 書く前に記録した予約（プロセスが止まって残ったもの）の名前に、利用者が後から図を置いても消さない。
    #[test]
    fn reservation_left_by_a_crash_does_not_take_a_users_figure() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        std::fs::create_dir_all(&figs).unwrap();
        let planned = [Owned {
            rel: "figs/u.svg".to_owned(),
            hash: Some(content_hash(b"<svg/>")),
        }];
        write_manifest(dir.path(), &planned).unwrap();
        std::fs::write(figs.join("u.svg"), "user").unwrap();
        write_files(dir.path(), &export(&[])).unwrap();
        assert_eq!(std::fs::read_to_string(figs.join("u.svg")).unwrap(), "user");
    }

    /// 図を作れずに失敗した書き出しの名前に、利用者が後から図を置いても消さない。
    #[cfg(unix)]
    #[test]
    fn figure_that_could_not_be_created_does_not_take_a_users_figure() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        std::fs::create_dir_all(&figs).unwrap();
        if readonly(&figs).is_none() {
            return;
        }
        assert!(write_files(dir.path(), &export(&["figs/u.svg"])).is_err());
        writable(&figs);
        std::fs::write(figs.join("u.svg"), "user").unwrap();
        write_files(dir.path(), &export(&[])).unwrap();
        assert_eq!(std::fs::read_to_string(figs.join("u.svg")).unwrap(), "user");
    }

    /// 書いた後に利用者が書き換えた図は、記録にあっても消さない。
    #[test]
    fn figure_edited_after_export_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        write_files(dir.path(), &export(&["figs/a.svg"])).unwrap();
        std::fs::write(figs.join("a.svg"), "edited").unwrap();
        write_files(dir.path(), &export(&[])).unwrap();
        assert_eq!(
            std::fs::read_to_string(figs.join("a.svg")).unwrap(),
            "edited"
        );
    }

    /// ハッシュの無い旧形式の記録の図は消さない。
    #[test]
    fn legacy_manifest_without_hashes_deletes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        std::fs::create_dir_all(&figs).unwrap();
        std::fs::write(figs.join("a.svg"), "<svg/>").unwrap();
        std::fs::write(dir.path().join(MANIFEST), "figs/a.svg\n").unwrap();
        write_files(dir.path(), &export(&[])).unwrap();
        assert!(figs.join("a.svg").exists());
    }

    /// 記録の一時ファイルの場所にシンボリックリンクがあっても、リンク先を書き換えない。
    #[cfg(unix)]
    #[test]
    fn symlink_at_the_temporary_manifest_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("precious.txt");
        std::fs::write(&target, "precious").unwrap();
        std::os::unix::fs::symlink(&target, dir.path().join(MANIFEST_TMP)).unwrap();
        write_files(dir.path(), &export(&["figs/a.svg"])).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "precious");
        assert!(dir.path().join(MANIFEST).exists());
    }

    #[test]
    fn interrupted_write_still_records_written_figures() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        std::fs::create_dir_all(figs.join("c.svg")).unwrap();
        assert!(write_files(dir.path(), &export(&["figs/b.svg", "figs/c.svg"])).is_err());
        assert!(figs.join("b.svg").exists());
        std::fs::remove_dir(figs.join("c.svg")).unwrap();
        write_files(dir.path(), &export(&[])).unwrap();
        assert!(
            !figs.join("b.svg").exists(),
            "figure written before the failure is collected"
        );
    }

    /// 書く予定の名前の利用者の図は、書く前に失敗した書き出しの記録に入らない（次の書き出しで消されない）。
    #[test]
    fn failed_export_does_not_take_a_users_figure() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        std::fs::create_dir_all(&figs).unwrap();
        std::fs::write(figs.join("mine.svg"), "user").unwrap();
        std::fs::create_dir(dir.path().join("data.json")).unwrap();
        assert!(write_files(dir.path(), &export(&["data.json", "figs/mine.svg"])).is_err());
        assert_eq!(
            std::fs::read_to_string(figs.join("mine.svg")).unwrap(),
            "user"
        );
        std::fs::remove_dir(dir.path().join("data.json")).unwrap();
        write_files(dir.path(), &export(&["data.json"])).unwrap();
        assert!(figs.join("mine.svg").exists(), "the user's figure is kept");
    }

    /// 書く前に失敗した書き出しは、書かなかった図の予約を記録に残さない（後から利用者が置いた同名の図を、次の書き出しで消さない）。
    #[test]
    fn failed_export_drops_reservations_for_figures_it_did_not_write() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        std::fs::create_dir(dir.path().join("data.json")).unwrap();
        assert!(write_files(dir.path(), &export(&["data.json", "figs/u.svg"])).is_err());
        assert!(!figs.join("u.svg").exists());
        std::fs::create_dir_all(&figs).unwrap();
        std::fs::write(figs.join("u.svg"), "user").unwrap();
        std::fs::remove_dir(dir.path().join("data.json")).unwrap();
        write_files(dir.path(), &export(&["data.json"])).unwrap();
        assert!(figs.join("u.svg").exists(), "the user's figure is kept");
    }

    /// 記録は一時ファイルから置き換えるので、書き出しの後に一時ファイルは残らない。
    #[test]
    fn manifest_is_replaced_through_a_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        write_files(dir.path(), &export(&["figs/a.svg"])).unwrap();
        assert!(!dir.path().join(MANIFEST_TMP).exists());
        let text = std::fs::read_to_string(dir.path().join(MANIFEST)).unwrap();
        assert_eq!(text, format!("{} figs/a.svg\n", content_hash(b"<svg/>")));
    }

    /// ほかの書き出しが出力先のロックを持つ間は、記録を読まずに待つ（古い記録で上書きしない）。
    #[test]
    fn export_waits_for_another_export_of_the_same_directory() {
        let dir = tempfile::tempdir().unwrap();
        let held = lock_out_dir(dir.path()).unwrap();
        let path = dir.path().to_path_buf();
        let other = std::thread::spawn(move || write_files(&path, &export(&["figs/a.svg"])));
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(
            !dir.path().join(MANIFEST).exists(),
            "the other export waits"
        );
        drop(held);
        other.join().unwrap().unwrap();
        assert!(dir.path().join(MANIFEST).exists());
    }

    #[test]
    fn tampered_manifest_cannot_delete_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        std::fs::create_dir_all(figs.join("sub")).unwrap();
        for f in [
            "figs/sub/x.svg",
            "figs/notes.txt",
            "keep.svg",
            "figs/ok.svg",
        ] {
            std::fs::write(dir.path().join(f), "x").unwrap();
        }
        std::fs::write(
            dir.path().join(MANIFEST),
            format!(
                "figs/sub/x.svg\nfigs/notes.txt\nfigs/../keep.svg\n{} figs/ok.svg\n",
                content_hash(b"x")
            ),
        )
        .unwrap();
        write_files(dir.path(), &export(&[])).unwrap();
        assert!(figs.join("sub/x.svg").exists());
        assert!(figs.join("notes.txt").exists());
        assert!(dir.path().join("keep.svg").exists());
        assert!(!figs.join("ok.svg").exists());
    }

    /// 書き直す前に失敗した書き出しの後でも、ディスクに残る前の内容の図は、次の書き出しで回収できる。
    #[test]
    fn failure_before_rewriting_a_figure_keeps_the_old_hash_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        write_files(dir.path(), &export_with(&[("figs/x.svg", "v1")])).unwrap();
        std::fs::create_dir(dir.path().join("data.json")).unwrap();
        let second = export_with(&[("data.json", "{}"), ("figs/x.svg", "v2")]);
        assert!(write_files(dir.path(), &second).is_err());
        assert_eq!(std::fs::read_to_string(figs.join("x.svg")).unwrap(), "v1");
        std::fs::remove_dir(dir.path().join("data.json")).unwrap();
        write_files(dir.path(), &export_with(&[])).unwrap();
        assert!(!figs.join("x.svg").exists(), "the v1 figure is collected");
    }

    /// 書き直す前の内容でも、どの記録とも違う内容に編集された図は消さない。
    #[test]
    fn edited_figure_is_kept_even_with_several_recorded_hashes() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        write_files(dir.path(), &export_with(&[("figs/x.svg", "v1")])).unwrap();
        std::fs::create_dir(dir.path().join("data.json")).unwrap();
        let second = export_with(&[("data.json", "{}"), ("figs/x.svg", "v2")]);
        assert!(write_files(dir.path(), &second).is_err());
        std::fs::write(figs.join("x.svg"), "mine").unwrap();
        std::fs::remove_dir(dir.path().join("data.json")).unwrap();
        write_files(dir.path(), &export_with(&[])).unwrap();
        assert_eq!(std::fs::read_to_string(figs.join("x.svg")).unwrap(), "mine");
    }

    /// 成功した書き出しの後の記録は、今回の図の新しいハッシュだけを持つ。
    #[test]
    fn successful_export_records_only_the_new_hash() {
        let dir = tempfile::tempdir().unwrap();
        write_files(dir.path(), &export_with(&[("figs/x.svg", "v1")])).unwrap();
        write_files(dir.path(), &export_with(&[("figs/x.svg", "v2")])).unwrap();
        let text = std::fs::read_to_string(dir.path().join(MANIFEST)).unwrap();
        assert_eq!(text, format!("{} figs/x.svg\n", content_hash(b"v2")));
    }

    /// 書けなかった図の置き先には、前の内容が残る（書きかけの内容は置かれない）。
    #[cfg(unix)]
    #[test]
    fn failed_figure_write_leaves_the_previous_content() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        write_files(dir.path(), &export_with(&[("figs/x.svg", "old")])).unwrap();
        if readonly(&figs).is_none() {
            return;
        }
        assert!(write_files(dir.path(), &export_with(&[("figs/x.svg", "new")])).is_err());
        writable(&figs);
        assert_eq!(std::fs::read_to_string(figs.join("x.svg")).unwrap(), "old");
    }

    /// `dir` 直下の一時ファイル（`.fune-tmp-` で始まる名前）の一覧。
    fn temps_in(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(atomic::TMP_PREFIX))
            .collect()
    }

    /// 名前を変えられなかったときも一時ファイルは残らず、置き先の内容は変わらない。
    #[test]
    fn rename_failure_removes_the_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("data.json")).unwrap();
        assert!(write_files(dir.path(), &export_with(&[("data.json", "{}")])).is_err());
        assert!(temps_in(dir.path()).is_empty(), "no leftover");
        assert!(dir.path().join("data.json").is_dir());
    }

    /// 一時ファイルの名前は置き先の名前に依らないので、ファイル名の上限に近い長さの図も書ける。
    #[test]
    fn figure_with_a_very_long_name_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let rel = format!("figs/{}.svg", "a".repeat(246));
        write_files(dir.path(), &export_with(&[(rel.as_str(), "<svg/>")])).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(&rel)).unwrap(),
            "<svg/>"
        );
        write_files(dir.path(), &export_with(&[(rel.as_str(), "<svg>2</svg>")])).unwrap();
        assert!(temps_in(&dir.path().join("figs")).is_empty());
    }

    /// 利用者が絞った権限は、置き換えても緩まない。
    #[cfg(unix)]
    #[test]
    fn replacing_a_file_keeps_its_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        write_files(
            dir.path(),
            &export_with(&[("data.json", "{}"), ("figs/a.svg", "1")]),
        )
        .unwrap();
        for p in [dir.path().join("data.json"), figs.join("a.svg")] {
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        write_files(
            dir.path(),
            &export_with(&[("data.json", "{\"n\":1}"), ("figs/a.svg", "2")]),
        )
        .unwrap();
        for p in [dir.path().join("data.json"), figs.join("a.svg")] {
            let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{}", p.display());
        }
        assert_eq!(std::fs::read_to_string(figs.join("a.svg")).unwrap(), "2");
    }

    /// 止まった書き出しが残した一時ファイル（出力先と `figs/`、シンボリックリンクを含む）は次の書き出しで消え、利用者のファイルは残る。
    #[test]
    fn leftover_temporary_files_are_removed_by_the_next_export() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        std::fs::create_dir_all(&figs).unwrap();
        let target = dir.path().join("precious.txt");
        std::fs::write(&target, "precious").unwrap();
        std::fs::write(dir.path().join(".fune-tmp-1-0"), "partial").unwrap();
        std::fs::write(figs.join(".fune-tmp-999-7"), "partial").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, figs.join(".fune-tmp-999-8")).unwrap();
        std::fs::write(figs.join("mine.svg"), "user").unwrap();
        std::fs::write(figs.join("fune-tmp-not-hidden"), "user").unwrap();
        write_files(dir.path(), &export_with(&[("figs/a.svg", "1")])).unwrap();
        assert!(temps_in(dir.path()).is_empty());
        assert!(temps_in(&figs).is_empty());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "precious");
        assert!(figs.join("mine.svg").exists());
        assert!(figs.join("fune-tmp-not-hidden").exists());
    }
}
