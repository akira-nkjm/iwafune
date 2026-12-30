//! 形状データの書き出し（`fune geometry export`・`GET /geometry/export`）。外部の CAD・熱・構造のツールが読む JSON の全体を作る。
//! 部品の行は `fune_projection::geometry` が集め、ここは設計の名前・revision・形態を添えるだけ。個別のツールの形式への変換は
//! iwafune の外で行う。設計は変えない。

use crate::dto::{GeometryExport, GeometryMissing, GeometryQuery};
use crate::error::{Result, ServiceError};
use crate::query::pose::{require_configuration, resolved_in};
use crate::workspace::Workspace;
use fune_projection::Context;
use fune_store::layout::is_design_file;
use std::path::{Component, Path, PathBuf};

/// 形式の名前。
pub const FORMAT: &str = "fune-geometry";
/// 形式の版。0 は仮の版。欄の意味を変えるか消すときに上げる（docs/geometry.md）。
pub const VERSION: u32 = 0;

/// 設計の全部品の形状データ。無い形態は NotFound。書かれていない・読めない値は `missing` に並べる（エラーにしない）。
pub fn export(ws: &Workspace, q: &GeometryQuery) -> Result<GeometryExport> {
    let snapshot = ws.snapshot()?;
    let configuration = q.configuration.as_deref();
    require_configuration(&snapshot.design, configuration)?;
    let ctx = Context::bare(
        &snapshot.design,
        resolved_in(&snapshot.resolved, configuration),
    );
    let (parts, missing) = fune_projection::geometry::parts(&ctx, configuration);
    Ok(GeometryExport {
        format: FORMAT.to_owned(),
        version: VERSION,
        project: snapshot.design.project.meta.name.clone(),
        revision: snapshot.design.revision.0.clone(),
        configuration: q.configuration.clone(),
        parts,
        missing: missing
            .into_vec()
            .into_iter()
            .map(|m| GeometryMissing {
                part: m.part,
                path: m.path,
                reason: m.reason,
            })
            .collect(),
    })
}

/// 書き出し先 `path` が設計のファイルの置き場所か、設計のファイルのリンク先なら断る（設計の編集は Op だけが行い、書き出しで
/// 置き換えると設計の内容を失う）。
pub fn refuse_design_file(ws: &Workspace, path: &Path) -> Result<()> {
    let snapshot = ws.snapshot()?;
    let design = snapshot.design;
    let root = located(&ws.root().join("fune.toml"));
    let is_design = |full: &Path| {
        let rel = root.parent().and_then(|root| full.strip_prefix(root).ok());
        rel.is_some_and(|rel| {
            let names: Vec<_> = rel.iter().map(|n| n.to_string_lossy()).collect();
            is_design_file(&design, &names.join("/"))
        })
    };
    let read_from = |full: &Path| {
        let mut files = snapshot.files.paths().map(|rel| ws.root().join(rel));
        files.any(|file| file.canonicalize().is_ok_and(|real| real == full))
    };
    // 置き先の名前そのものと、リンクや大文字小文字の違いをたどった先の両方を見る
    if is_design(&located(path))
        || path
            .canonicalize()
            .is_ok_and(|full| is_design(&full) || read_from(&full))
    {
        return Err(ServiceError::InvalidInput(format!(
            "{} is a design file or a place for one, so the export does not write there. Choose another file, for example exports/geometry.json",
            path.display()
        )));
    }
    Ok(())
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
