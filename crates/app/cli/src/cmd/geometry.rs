//! `fune geometry export`: サービスが返した形状データを標準出力か `--out` のファイルに書く（設計ファイルは変えない）。

use super::report::write_replacing;
use crate::args::{GeometryCmd, GeometryExportArgs};
use crate::output::{C, Out};
use anyhow::Context;
use fune_service::dto::{GeometryExport, GeometryQuery};
use fune_service::{Workspace, geometry};

/// `fune geometry …`
pub fn run(ws: &Workspace, cmd: &GeometryCmd, out: &Out) -> anyhow::Result<u8> {
    match cmd {
        GeometryCmd::Export(a) => export(ws, a, out),
    }
}

fn export(ws: &Workspace, a: &GeometryExportArgs, out: &Out) -> anyhow::Result<u8> {
    let result = geometry::export(
        ws,
        &GeometryQuery {
            configuration: a.configuration.clone(),
        },
    )?;
    let Some(path) = &a.out else {
        out.json(&result)?;
        return Ok(0);
    };
    geometry::refuse_design_file(ws, path)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Cannot create {}", parent.display()))?;
    }
    let mut text = serde_json::to_string_pretty(&result)?;
    text.push('\n');
    write_replacing(path, text.as_bytes())?;
    if out.json {
        out.json(&serde_json::json!({
            "out": path,
            "revision": result.revision,
            "missing": result.missing,
        }))?;
        return Ok(0);
    }
    out.ok(format!(
        "Wrote {} parts to {} (revision {})",
        result.parts.len(),
        path.display(),
        result.revision
    ));
    print_missing(&result, out);
    Ok(0)
}

fn print_missing(result: &GeometryExport, out: &Out) {
    if result.missing.is_empty() {
        return;
    }
    let mut t = out.table(&["Not in the export", "Value"]);
    for m in &result.missing {
        t.row(vec![C::Strong(m.path.clone()), C::Text(m.reason.clone())]);
    }
    t.print();
}
