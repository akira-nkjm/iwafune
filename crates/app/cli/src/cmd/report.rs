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

/// 前回の記録の 1 行（図の相対パスと、書いた内容のハッシュ。ハッシュの無い旧形式の行は `hash` が `None`）。
#[derive(Clone, Debug, PartialEq)]
struct Owned {
    rel: String,
    hash: Option<String>,
}

/// 内容のハッシュ（記録の形式。16 進の小文字 64 桁）。
fn content_hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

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
    let previous = read_manifest(dir)?;
    let current = written_figures(result);
    let mut planned: Vec<Owned> = previous
        .iter()
        .filter(|o| !current.iter().any(|(rel, _)| *rel == o.rel))
        .cloned()
        .collect();
    planned.extend(current.iter().map(|(rel, hash)| Owned {
        rel: (*rel).to_owned(),
        hash: Some(hash.clone()),
    }));
    write_manifest(dir, &planned)?;
    write_outputs(dir, result)?;
    let (survivors, failure) = remove_stale_figures(dir, &previous, &current);
    let mut kept: Vec<Owned> = current
        .iter()
        .map(|(rel, hash)| Owned {
            rel: (*rel).to_owned(),
            hash: Some(hash.clone()),
        })
        .collect();
    kept.extend(survivors);
    write_manifest(dir, &kept)?;
    failure.map_or(Ok(()), Err)
}

/// 出力のファイルを順に書く。
fn write_outputs(dir: &Path, result: &ReportExport) -> anyhow::Result<()> {
    for f in &result.files {
        let path = dir.join(&f.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Cannot create {}", parent.display()))?;
        }
        std::fs::write(&path, &f.content)
            .with_context(|| format!("Cannot write {}", path.display()))?;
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

/// 今回書く図（`figs/*.svg`）の相対パスと、書く内容のハッシュ。
fn written_figures(result: &ReportExport) -> Vec<(&str, String)> {
    result
        .files
        .iter()
        .filter(|f| f.path.starts_with("figs/") && f.path.ends_with(".svg"))
        .map(|f| (f.path.as_str(), content_hash(f.content.as_bytes())))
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

/// 記録の 1 行を読む（`<ハッシュ 64 桁> <パス>`。ハッシュの無いパスだけの行は旧形式。形の合わない行は捨てる）。
fn parse_manifest_line(line: &str) -> Option<Owned> {
    if let Some((hash, rel)) = line.split_once(' ')
        && hash.len() == 64
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && is_owned_figure(rel)
    {
        return Some(Owned {
            rel: rel.to_owned(),
            hash: Some(hash.to_ascii_lowercase()),
        });
    }
    is_owned_figure(line).then(|| Owned {
        rel: line.to_owned(),
        hash: None,
    })
}

/// 前回の記録（無ければ空）。
fn read_manifest(dir: &Path) -> anyhow::Result<Vec<Owned>> {
    let path = dir.join(MANIFEST);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(text.lines().filter_map(parse_manifest_line).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).with_context(|| format!("Cannot read {}", path.display())),
    }
}

/// 記録を置き換える（一時ファイルに書き終えてから名前を変えるので、途中で止まっても前の記録か新しい記録のどちらかが残る）。
/// 一時ファイルは、先にあったもの（シンボリックリンクを含む）を、リンク先は触らずに消してから `create_new` で作る。
/// ハッシュの無い行（旧形式）は書かない。
fn write_manifest(dir: &Path, figures: &[Owned]) -> anyhow::Result<()> {
    let mut text = String::new();
    for o in figures {
        if let Some(h) = &o.hash {
            text.push_str(&format!("{h} {}\n", o.rel));
        }
    }
    let tmp = dir.join(MANIFEST_TMP);
    let path = dir.join(MANIFEST);
    if std::fs::symlink_metadata(&tmp).is_ok() {
        std::fs::remove_file(&tmp).with_context(|| format!("Cannot remove {}", tmp.display()))?;
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .with_context(|| format!("Cannot write {}", tmp.display()))?;
    std::io::Write::write_all(&mut file, text.as_bytes())
        .with_context(|| format!("Cannot write {}", tmp.display()))?;
    drop(file);
    std::fs::rename(&tmp, &path).with_context(|| format!("Cannot write {}", path.display()))
}

/// 書いたときのままの普通のファイルか（シンボリックリンク・ディレクトリ・読めない・内容が違うものは「違う」）。
fn is_unchanged(path: &Path, hash: &str) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
        && std::fs::read(path).is_ok_and(|b| content_hash(&b) == hash)
}

/// 前回の記録にあって今回の出力に無い図のうち、書いたときのままのものを消す（ほかは消さず、記録から外す）。
/// 消せなかった図（記録に残すもの）と最初の失敗を返す。
fn remove_stale_figures(
    dir: &Path,
    previous: &[Owned],
    current: &[(&str, String)],
) -> (Vec<Owned>, Option<anyhow::Error>) {
    let mut survivors = Vec::new();
    let mut failure = None;
    for o in previous {
        let Some(hash) = &o.hash else { continue };
        if current.iter().any(|(rel, _)| *rel == o.rel) || !is_unchanged(&dir.join(&o.rel), hash) {
            continue;
        }
        match std::fs::remove_file(dir.join(&o.rel)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                survivors.push(o.clone());
                failure.get_or_insert_with(|| {
                    anyhow::Error::new(e).context(format!("Cannot remove {}", o.rel))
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

    #[cfg(unix)]
    #[test]
    fn failed_removal_keeps_ownership_of_new_and_old_figures() {
        let dir = tempfile::tempdir().unwrap();
        let figs = dir.path().join("figs");
        write_files(dir.path(), &export(&["figs/a.svg", "figs/old.svg"])).unwrap();
        if readonly(&figs).is_none() {
            return;
        }
        assert!(write_files(dir.path(), &export(&["figs/a.svg"])).is_err());
        writable(&figs);
        assert!(figs.join("old.svg").exists());
        write_files(dir.path(), &export(&["figs/a.svg"])).unwrap();
        assert!(
            !figs.join("old.svg").exists(),
            "old.svg stayed recorded and is collected"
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
}
