//! `fune geometry shape`: 設計の形状ファイル（GLB）を確かめるか、`--out` に写す。
//! `fune geometry export`: サービスが返した形状データを標準出力か `--out` のファイルに書く（設計ファイルは変えない）。

use super::report::write_replacing;
use crate::args::{GeometryAddShapeArgs, GeometryCmd, GeometryExportArgs, GeometryShapeArgs};
use crate::output::{C, Out};
use anyhow::Context;
use fune_service::dto::{GeometryExport, GeometryQuery};
use fune_service::{Workspace, geometry, shape_file};
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// `fune geometry …`
pub fn run(ws: &Workspace, cmd: &GeometryCmd, out: &Out) -> anyhow::Result<u8> {
    match cmd {
        GeometryCmd::Export(a) => export(ws, a, out),
        GeometryCmd::Shape(a) => shape(ws, a, out),
        GeometryCmd::AddShape(a) => add_shape(ws, a, out),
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
    create_parent(path)?;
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

fn shape(ws: &Workspace, a: &GeometryShapeArgs, out: &Out) -> anyhow::Result<u8> {
    let bytes = shape_file::read(ws, &a.file)?;
    if let Some(path) = &a.out {
        geometry::refuse_design_file(ws, path)?;
        create_parent(path)?;
        write_replacing(path, &bytes)?;
    }
    if out.json {
        out.json(&serde_json::json!({ "file": a.file, "bytes": bytes.len(), "out": a.out }))?;
        return Ok(0);
    }
    out.ok(match &a.out {
        Some(path) => format!(
            "Copied {} ({} bytes) to {}",
            a.file,
            bytes.len(),
            path.display()
        ),
        None => format!("{} is a GLB file of {} bytes", a.file, bytes.len()),
    });
    Ok(0)
}

fn add_shape(ws: &Workspace, a: &GeometryAddShapeArgs, out: &Out) -> anyhow::Result<u8> {
    let name = match &a.name {
        Some(name) => name.clone(),
        None => a
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    let bytes = read_shape(&a.path).with_context(|| format!("Cannot read {}", a.path.display()))?;
    let saved = shape_file::save(ws, &name, &bytes, a.replace)?;
    if out.json {
        out.json(&saved)?;
        return Ok(0);
    }
    let verb = if saved.replaced { "Replaced" } else { "Saved" };
    out.ok(format!(
        "{verb} shapes/{0}. Name it in a part with `fune set <PART>.shape_file {0}`",
        saved.file
    ));
    Ok(0)
}

/// 大きすぎるファイルは、`shape_file::save` が断れるところまでしか読まない。
fn read_shape(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(shape_file::MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn create_parent(path: &Path) -> anyhow::Result<()> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    std::fs::create_dir_all(parent).with_context(|| format!("Cannot create {}", parent.display()))
}
