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

/// GLB の見出し（`glTF`・版 2・全体の長さ）が実際の長さと合い、最初のチャンクが JSON として読めて、
/// 残りのチャンクもファイルの終わりまでちょうど収まるか。JSON のチャンクが続けてあるものは、読む側によって
/// 使うチャンクが違うので認めない。
fn is_glb(bytes: &[u8]) -> bool {
    /// チャンクの種類 `JSON`。
    const JSON: u32 = 0x4E4F_534A;
    let (Some((b"glTF", rest)), Some(total)) = (bytes.split_first_chunk::<4>(), word(bytes, 8))
    else {
        return false;
    };
    if word(rest, 0) != Some(2) || usize::try_from(total) != Ok(bytes.len()) {
        return false;
    }
    let Some((JSON, json, mut rest)) = bytes.get(12..).and_then(split_chunk) else {
        return false;
    };
    if serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(json).is_err() {
        return false;
    }
    while !rest.is_empty() {
        match split_chunk(rest) {
            Some((kind, _, next)) if kind != JSON => rest = next,
            _ => return false,
        }
    }
    true
}

/// 先頭のチャンクの種類・中身と、その後ろ。見出し（長さと種類）か中身が足りなければ `None`。
fn split_chunk(bytes: &[u8]) -> Option<(u32, &[u8], &[u8])> {
    let length = usize::try_from(word(bytes, 0)?).ok()?;
    let kind = word(bytes, 4)?;
    let (body, rest) = bytes.get(8..)?.split_at_checked(length)?;
    Some((kind, body, rest))
}

/// `at` から 4 バイトの整数（リトルエンディアン）。
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let (word, _) = bytes.get(at..)?.split_first_chunk::<4>()?;
    Some(u32::from_le_bytes(*word))
}
