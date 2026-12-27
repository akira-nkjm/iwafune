//! 部品の形状ファイル（`shapes/<名前>.glb`）の読み込み。属性 `shape_file` が名前を持ち、3D の表示だけが使う（解析は使わない）。

use crate::error::{Result, ServiceError};
use crate::workspace::Workspace;
use fune_store::layout::SHAPES_DIR;
use std::fs;
use std::io::ErrorKind;

/// 読むファイルの大きさの上限 [byte]（取り違えた巨大なファイルで、サーバーとブラウザのメモリを使い切らないため）。
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// 形状ファイルの中身。名前は `shapes/` の直下の `.glb` に限る（`..`・区切り・シンボリックリンクで設計の外を読ませない）。
pub fn read(ws: &Workspace, file: &str) -> Result<Vec<u8>> {
    if !is_shape_name(file) {
        return Err(ServiceError::InvalidInput(format!(
            "'{file}' is not a shape file name. Use letters, digits, '_', '-' and '.', ending in .glb, without a directory"
        )));
    }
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
    if !is_glb(&bytes) {
        return Err(ServiceError::InvalidInput(format!(
            "{SHAPES_DIR}/{file} is not a complete GLB file (binary glTF 2.0)"
        )));
    }
    Ok(bytes)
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
