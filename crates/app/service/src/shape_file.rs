//! 部品の形状ファイル（`shapes/<名前>.glb`）の読み込みと保存。属性 `shape_file` が名前を持ち、3D の表示だけが使う（解析は使わない）。

use crate::dto::SavedShapeFile;
use crate::error::{Result, ServiceError};
use crate::workspace::{Workspace, store_error};
use fune_store::layout::SHAPES_DIR;
use std::fs;
use std::io::ErrorKind;

/// 読むファイルの大きさの上限 [byte]（取り違えた巨大なファイルで、サーバーとブラウザのメモリを使い切らないため）。
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// 形状ファイルの中身。名前は `shapes/` の直下の `.glb` に限る（`..`・区切り・シンボリックリンクで設計の外を読ませない）。
pub fn read(ws: &Workspace, file: &str) -> Result<Vec<u8>> {
    check_name(file)?;
    let path = ws.root().join(SHAPES_DIR).join(file);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => {
            return Err(ServiceError::InvalidInput(format!(
                "{SHAPES_DIR}/{file} is not a regular file"
            )));
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(ServiceError::NotFound {
                what: "shape file",
                id: format!("{SHAPES_DIR}/{file}"),
            });
        }
        Err(e) => return Err(unreadable(file, &e)),
    };
    if meta.len() > MAX_BYTES {
        return Err(ServiceError::InvalidInput(format!(
            "{SHAPES_DIR}/{file} is {} MiB; the limit is {} MiB. Export it with a coarser mesh",
            meta.len().div_ceil(1024 * 1024),
            MAX_BYTES / (1024 * 1024)
        )));
    }
    let bytes = fs::read(&path).map_err(|e| unreadable(file, &e))?;
    check_glb(&format!("{SHAPES_DIR}/{file}"), &bytes)?;
    Ok(bytes)
}

/// 形状ファイルを `shapes/<file>` に保存する。同じ名前の違う中身があれば、`replace` のときだけ置き換える
/// （編集の履歴に入らず、取り消せないため）。中身が同じなら書かない。設計（`shape_file` の値）は変えない。
pub fn save(ws: &Workspace, file: &str, bytes: &[u8], replace: bool) -> Result<SavedShapeFile> {
    check_name(file)?;
    if u64::try_from(bytes.len()).map_or(true, |n| n > MAX_BYTES) {
        return Err(ServiceError::InvalidInput(format!(
            "The file is larger than {} MiB. Export it with a coarser mesh",
            MAX_BYTES / (1024 * 1024)
        )));
    }
    check_glb("The file", bytes)?;
    let _lock = fune_store::lock::ProjectLock::acquire(ws.root(), fune_ops::apply::LOCK_WAIT)
        .map_err(store_error)?;
    let path = ws.root().join(SHAPES_DIR).join(file);
    let exists = match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() => true,
        Ok(_) => {
            return Err(ServiceError::InvalidInput(format!(
                "{SHAPES_DIR}/{file} is not a regular file"
            )));
        }
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        Err(e) => return Err(unreadable(file, &e)),
    };
    let same = exists && fs::read(&path).map_err(|e| unreadable(file, &e))? == bytes;
    if exists && !same && !replace {
        return Err(ServiceError::AlreadyExists {
            what: format!("{SHAPES_DIR}/{file}"),
        });
    }
    if !same {
        fune_store::shapes::write(ws.root(), file, bytes).map_err(store_error)?;
    }
    Ok(SavedShapeFile {
        file: file.to_owned(),
        replaced: exists && !same,
    })
}

fn check_name(file: &str) -> Result<()> {
    if is_shape_name(file) {
        return Ok(());
    }
    Err(ServiceError::InvalidInput(format!(
        "'{file}' is not a shape file name. Use letters, digits, '_', '-' and '.', ending in .glb, without a directory"
    )))
}

fn check_glb(what: &str, bytes: &[u8]) -> Result<()> {
    if is_glb(bytes) {
        return Ok(());
    }
    Err(ServiceError::InvalidInput(format!(
        "{what} is not a complete GLB file (binary glTF 2.0)"
    )))
}

fn unreadable(file: &str, e: &std::io::Error) -> ServiceError {
    ServiceError::Store(format!("Cannot read {SHAPES_DIR}/{file}: {e}"))
}

/// `shapes/` の直下のファイル名として使えるか。
fn is_shape_name(file: &str) -> bool {
    file.strip_suffix(".glb").is_some_and(|stem| {
        !stem.is_empty()
            && !stem.starts_with('.')
            && stem
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
    })
}

/// GLB の 12 バイトの見出し（`glTF`・版 2・全体の長さ）が実際の長さと合うか。
fn is_glb(bytes: &[u8]) -> bool {
    let word = |at: usize| {
        bytes
            .get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_le_bytes)
    };
    bytes.starts_with(b"glTF")
        && word(4) == Some(2)
        && word(8).map(u64::from) == u64::try_from(bytes.len()).ok()
}
