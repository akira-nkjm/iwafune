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

/// ファイルを書く。前回の書き出しが記録した図のうち、今回の出力に無いものだけを消す（利用者の置いた図は消さない）。
fn write_files(dir: &Path, result: &ReportExport) -> anyhow::Result<()> {
    for f in &result.files {
        let path = dir.join(&f.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Cannot create {}", parent.display()))?;
        }
        std::fs::write(&path, &f.content)
            .with_context(|| format!("Cannot write {}", path.display()))?;
    }
    remove_stale_figures(dir, result)?;
    write_manifest(dir, result)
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

fn write_manifest(dir: &Path, result: &ReportExport) -> anyhow::Result<()> {
    let mut text = written_figures(result).join("\n");
    text.push('\n');
    let path = dir.join(MANIFEST);
    std::fs::write(&path, text).with_context(|| format!("Cannot write {}", path.display()))
}

/// 前回の記録にあって今回の出力に無い図を消す（記録が無ければ何も消さない）。
fn remove_stale_figures(dir: &Path, result: &ReportExport) -> anyhow::Result<()> {
    let path = dir.join(MANIFEST);
    let previous = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("Cannot read {}", path.display())),
    };
    let current = written_figures(result);
    for rel in previous
        .lines()
        .filter(|l| l.starts_with("figs/") && !l.contains(".."))
    {
        if current.contains(&rel) {
            continue;
        }
        match std::fs::remove_file(dir.join(rel)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("Cannot remove {rel}")),
        }
    }
    Ok(())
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
        assert!(remove_stale_figures(dir.path(), &export(&[])).is_err());
    }
}
