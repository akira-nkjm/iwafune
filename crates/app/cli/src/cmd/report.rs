//! `fune report export`: サービスが返したファイルの内容を `--out` に書く（書き出しは派生のファイルで、設計ファイルは変えない）。

use crate::args::{ReportCmd, ReportExportArgs};
use crate::output::{C, Out};
use anyhow::Context;
use fune_service::dto::{ReportExport, ReportRequest};
use fune_service::{Workspace, report};
use std::path::{Path, PathBuf};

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

/// 前回の書き出しで書いた図の一覧を置くファイル名（出力先の直下。消してよい図の目印）。
const MANIFEST: &str = ".fune-report-figures";

/// 記録を置き換えるときに先に書く一時ファイル（書き終えてから `MANIFEST` へ名前を変える）。
const MANIFEST_TMP: &str = ".fune-report-figures.tmp";

/// 同じ出力先への書き出しを 1 つずつにするロックのファイル（出力先の直下。消さない）。
const LOCK: &str = ".fune-report-lock";

/// ファイルを書く。前回の書き出しが記録した図のうち、今回の出力に無いものだけを消す（利用者の置いた図は消さない）。
///
/// 途中で止まっても（プロセスの中断）書いた図を回収できるよう、書く前に「前回の記録 ∪ まだ無い今回の図（予約）」を記録しておき、
/// 既にあるファイル（利用者の図かもしれない）は書き終えてから記録する。書き込みが失敗したときは、書き始めた図だけを残して
/// 記録を書き直す（書かなかった図の予約は外し、後から利用者が置いた同名の図を消さない）。消せなかった図は最後の記録にも残す
/// （次回の書き出しで回収できる）。記録は一時ファイルから名前を変えて置き換え、書き出しの間は出力先のロックを持つ。
fn write_files(dir: &Path, result: &ReportExport) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("Cannot create {}", dir.display()))?;
    let _lock = lock_out_dir(dir)?;
    let previous = read_manifest(dir)?;
    let current = written_figures(result);
    let reserved: Vec<&str> = current
        .iter()
        .copied()
        .filter(|f| !previous.iter().any(|o| o == f) && is_absent(&dir.join(f)))
        .collect();
    let mut planned = previous.clone();
    planned.extend(reserved.iter().map(|f| (*f).to_owned()));
    write_manifest(dir, &planned)?;
    let mut owned = previous.clone();
    if let Err(e) = write_outputs(dir, result, &current, &reserved, &mut owned) {
        // 失敗の前に書き始めた図だけを記録に残す（書いていない予約と既存のファイルは入れない）。記録も書けなければ両方を伝える。
        return Err(match write_manifest(dir, &owned) {
            Ok(()) => e,
            Err(w) => e.context(format!("{w:#}")),
        });
    }
    let (survivors, failure) = remove_stale_figures(dir, &previous, &current);
    let mut kept: Vec<String> = current.iter().map(|f| (*f).to_owned()).collect();
    kept.extend(survivors);
    write_manifest(dir, &kept)?;
    failure.map_or(Ok(()), Err)
}

/// 出力のファイルを順に書き、書いた図（`figures` のもの）を `owned` に足す。
/// 予約した図（`reserved`。書く前に無かったもの）は書き始める前に足す（書き込みが途中で失敗しても、作ったファイルは自分のもの）。
fn write_outputs(
    dir: &Path,
    result: &ReportExport,
    figures: &[&str],
    reserved: &[&str],
    owned: &mut Vec<String>,
) -> anyhow::Result<()> {
    let own = |rel: &str, owned: &mut Vec<String>| {
        if !owned.iter().any(|o| o == rel) {
            owned.push(rel.to_owned());
        }
    };
    for f in &result.files {
        let path = dir.join(&f.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Cannot create {}", parent.display()))?;
        }
        if reserved.contains(&f.path.as_str()) {
            own(&f.path, owned);
        }
        std::fs::write(&path, &f.content)
            .with_context(|| format!("Cannot write {}", path.display()))?;
        if figures.contains(&f.path.as_str()) {
            own(&f.path, owned);
        }
    }
    Ok(())
}

/// パスに何も無いと確かめられたか（調べられないときは「ある」とみなし、書く前には記録しない）。
fn is_absent(path: &Path) -> bool {
    matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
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

/// 今回書いた図（`figs/*.svg`）の相対パス。
fn written_figures(result: &ReportExport) -> Vec<&str> {
    result
        .files
        .iter()
        .map(|f| f.path.as_str())
        .filter(|p| p.starts_with("figs/") && p.ends_with(".svg"))
        .collect()
}

/// 記録の 1 行が「消してよい図」の形か（`figs/` の直下の `*.svg` だけ。記録が書き換えられても、これ以外は消さない）。
fn is_owned_figure(rel: &str) -> bool {
    let Some(name) = rel.strip_prefix("figs/") else {
        return false;
    };
    name.len() > ".svg".len()
        && name.ends_with(".svg")
        && !name.contains(['/', '\\', '\0'])
        && name != ".."
}

/// 前回の記録（無ければ空。形の合わない行は捨てる）。
fn read_manifest(dir: &Path) -> anyhow::Result<Vec<String>> {
    let path = dir.join(MANIFEST);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(text
            .lines()
            .filter(|l| is_owned_figure(l))
            .map(str::to_owned)
            .collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).with_context(|| format!("Cannot read {}", path.display())),
    }
}

/// 記録を置き換える（一時ファイルに書き終えてから名前を変えるので、途中で止まっても前の記録か新しい記録のどちらかが残る）。
fn write_manifest(dir: &Path, figures: &[String]) -> anyhow::Result<()> {
    let mut text = figures.join("\n");
    text.push('\n');
    let tmp = dir.join(MANIFEST_TMP);
    let path = dir.join(MANIFEST);
    std::fs::write(&tmp, text).with_context(|| format!("Cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("Cannot write {}", path.display()))
}

/// 前回の記録にあって今回の出力に無い図を消す。消せなかった図（記録に残すもの）と最初の失敗を返す。
fn remove_stale_figures(
    dir: &Path,
    previous: &[String],
    current: &[&str],
) -> (Vec<String>, Option<anyhow::Error>) {
    let mut survivors = Vec::new();
    let mut failure = None;
    for rel in previous {
        if current.contains(&rel.as_str()) {
            continue;
        }
        match std::fs::remove_file(dir.join(rel)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                survivors.push(rel.clone());
                failure.get_or_insert_with(|| {
                    anyhow::Error::new(e).context(format!("Cannot remove {rel}"))
                });
            }
        }
    }
    (survivors, failure)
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

    #[test]
    fn failed_removal_keeps_ownership_of_new_and_old_figures() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        write_files(dir.path(), &export(&["figs/a.svg", "figs/old.svg"])).unwrap();
        std::fs::remove_file(figs.join("old.svg")).unwrap();
        std::fs::create_dir(figs.join("old.svg")).unwrap();
        assert!(write_files(dir.path(), &export(&["figs/a.svg", "figs/b.svg"])).is_err());
        std::fs::remove_dir(figs.join("old.svg")).unwrap();
        write_files(dir.path(), &export(&["figs/a.svg"])).unwrap();
        assert!(
            !figs.join("b.svg").exists(),
            "b.svg was recorded and is collected"
        );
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
        assert_eq!(text, "figs/a.svg\n");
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
            "figs/sub/x.svg\nfigs/notes.txt\nfigs/../keep.svg\nfigs/ok.svg\n",
        )
        .unwrap();
        write_files(dir.path(), &export(&[])).unwrap();
        assert!(figs.join("sub/x.svg").exists());
        assert!(figs.join("notes.txt").exists());
        assert!(dir.path().join("keep.svg").exists());
        assert!(!figs.join("ok.svg").exists());
    }
}
