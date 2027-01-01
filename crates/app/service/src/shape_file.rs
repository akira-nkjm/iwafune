//! 部品の形状ファイル（`shapes/<名前>.glb`）の読み込み。属性 `shape_file` が名前を持ち、3D の表示だけが使う（解析は使わない）。

use crate::error::{Result, ServiceError};
use crate::workspace::Workspace;
use fune_store::layout::SHAPES_DIR;
use fune_store::shapes::{self, ShapeReadError};

/// 読むファイルの大きさの上限 [byte]（取り違えた巨大なファイルで、サーバーとブラウザのメモリを使い切らないため）。
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// 形状ファイルの中身。名前は `shapes/` の直下の `.glb` に限る（`..`・区切り・シンボリックリンクで設計の外を読ませない）。
pub fn read(ws: &Workspace, file: &str) -> Result<Vec<u8>> {
    if !is_shape_name(file) {
        return Err(ServiceError::InvalidInput(format!(
            "'{file}' is not a shape file name. Use letters, digits, '_', '-' and '.', ending in .glb, without a directory"
        )));
    }
    let name = format!("{SHAPES_DIR}/{file}");
    let bytes = shapes::read(ws.root(), file, MAX_BYTES).map_err(|e| match e {
        ShapeReadError::NotFound => ServiceError::NotFound {
            what: "shape file",
            id: name.clone(),
        },
        ShapeReadError::LinkedDirectory => ServiceError::InvalidInput(format!(
            "{SHAPES_DIR} is not a regular directory (links are not followed)"
        )),
        ShapeReadError::NotRegular => {
            ServiceError::InvalidInput(format!("{name} is not a regular file"))
        }
        ShapeReadError::TooLarge => ServiceError::InvalidInput(format!(
            "{name} is larger than {} MiB. Export it with a coarser mesh",
            MAX_BYTES / (1024 * 1024)
        )),
        ShapeReadError::Io(e) => ServiceError::Store(format!("Cannot read {name}: {e}")),
    })?;
    if !is_glb(&bytes) {
        return Err(ServiceError::InvalidInput(format!(
            "{name} is not a complete GLB file (binary glTF 2.0)"
        )));
    }
    Ok(bytes)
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

/// GLB の見出し（`glTF`・版 2・全体の長さ）が実際の長さと合い、必須の JSON のチャンクが最初にあって全体に収まるか。
fn is_glb(bytes: &[u8]) -> bool {
    /// チャンクの種類 `JSON`。
    const JSON: u32 = 0x4E4F_534A;
    /// 全体の見出し（12 バイト）と、最初のチャンクの見出し（8 バイト）。
    const HEADERS: u64 = 20;
    let word = |at: usize| {
        bytes
            .get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_le_bytes)
    };
    let (Some(total), Some(json)) = (word(8).map(u64::from), word(12).map(u64::from)) else {
        return false;
    };
    bytes.starts_with(b"glTF")
        && word(4) == Some(2)
        && u64::try_from(bytes.len()) == Ok(total)
        && word(16) == Some(JSON)
        && json > 0
        && HEADERS + json <= total
}
