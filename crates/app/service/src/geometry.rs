//! 形状データの書き出し（`fune geometry export`・`GET /geometry/export`）。外部の CAD・熱・構造のツールが読む JSON の全体を作る。
//! 部品の行は `fune_projection::geometry` が集め、ここは設計の名前・revision・形態を添えるだけ。個別のツールの形式への変換は
//! iwafune の外で行う。設計は変えない。

use crate::dto::{GeometryExport, GeometryMissing, GeometryQuery};
use crate::error::{Result, ServiceError};
use crate::query::pose::{require_configuration, resolved_in};
use crate::workspace::Workspace;
use fune_projection::Context;
use fune_store::design_path::is_design_path;
use std::path::Path;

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
    if is_design_path(ws.root(), &snapshot.design, &snapshot.files, path) {
        return Err(ServiceError::InvalidInput(format!(
            "{} is a design file or a place for one, so the export does not write there. Choose another file, for example exports/geometry.json",
            path.display()
        )));
    }
    Ok(())
}
