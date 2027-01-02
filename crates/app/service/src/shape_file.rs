//! 部品の形状ファイル（`shapes/<名前>.glb`）の読み込みと保存。属性 `shape_file` が名前を持ち、3D の表示だけが使う（解析は使わない）。

use crate::dto::SavedShapeFile;
use crate::error::{Result, ServiceError};
use crate::workspace::{Workspace, store_error};
use fune_store::layout::SHAPES_DIR;
use fune_store::shapes::{self, ShapeReadError};

/// 読むファイルの大きさの上限 [byte]（取り違えた巨大なファイルで、サーバーとブラウザのメモリを使い切らないため）。
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// 形状ファイルの中身。名前は `shapes/` の直下の `.glb` に限る（`..`・区切り・シンボリックリンクで設計の外を読ませない）。
pub fn read(ws: &Workspace, file: &str) -> Result<Vec<u8>> {
    check_name(file)?;
    let bytes = shapes::read(ws.root(), file, MAX_BYTES).map_err(|e| read_error(file, e))?;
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
    let (exists, same) = match shapes::read(ws.root(), file, MAX_BYTES) {
        Ok(old) => (true, old == bytes),
        // 読めない大きさのファイルも、置き換えれば直せる
        Err(ShapeReadError::TooLarge) => (true, false),
        Err(ShapeReadError::NotFound) => (false, false),
        Err(e) => return Err(read_error(file, e)),
    };
    if exists && !same && !replace {
        return Err(ServiceError::AlreadyExists {
            what: format!("{SHAPES_DIR}/{file}"),
        });
    }
    if !same {
        shapes::write(ws.root(), file, bytes).map_err(store_error)?;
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

fn read_error(file: &str, e: ShapeReadError) -> ServiceError {
    let name = format!("{SHAPES_DIR}/{file}");
    match e {
        ShapeReadError::NotFound => ServiceError::NotFound {
            what: "shape file",
            id: name,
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
    }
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
