//! 追加の解析のフォルダ（`tools/<ID>/`）を新しく作る。設定ファイルとコードを一時フォルダにそろえてから、1 回の名前の変更で置く
//! （途中で失敗しても、作りかけは残らない）。あるフォルダには書かない。

use crate::error::StoreError;
use crate::layout::{TOOLS_DIR, WORK_DIR};
use std::io;
use std::path::{Path, PathBuf};

/// `root` の設計に、解析 `id` のフォルダを作る。`fill` が、渡された空のフォルダにファイルを書く。
/// 同じ名前のものが既にあれば誤り（`fill` を呼ばず、何も変えない）。できたフォルダの場所を返す。
pub fn create<E: From<StoreError>>(
    root: &Path,
    id: &str,
    fill: impl FnOnce(&Path) -> Result<(), E>,
) -> Result<PathBuf, E> {
    let place = root.join(TOOLS_DIR).join(id);
    let io_error = |path: &Path, e: io::Error| E::from(StoreError::io(path, e));
    let absent = || match place.symlink_metadata() {
        Ok(_) => Err(E::from(StoreError::AlreadyExists {
            path: format!("{TOOLS_DIR}/{id}"),
        })),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_error(&place, e)),
    };
    absent()?;
    let work = root.join(WORK_DIR);
    std::fs::create_dir_all(&work).map_err(|e| io_error(&work, e))?;
    let temporary = tempfile::tempdir_in(&work).map_err(|e| io_error(&work, e))?;
    // 一時フォルダそのものは持ち主しか読めないので、ふつうの権限の中のフォルダを置く
    let new = temporary.path().join(id);
    std::fs::create_dir(&new).map_err(|e| io_error(&new, e))?;
    fill(&new)?;
    let tools = root.join(TOOLS_DIR);
    std::fs::create_dir_all(&tools).map_err(|e| io_error(&tools, e))?;
    absent()?;
    std::fs::rename(&new, &place).map_err(|e| io_error(&place, e))?;
    Ok(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_appears_whole_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let failed = create(root, "a", |new| {
            std::fs::write(new.join("half"), "x").unwrap();
            Err(StoreError::Missing { path: "x".into() })
        });
        assert!(failed.is_err() && !root.join("tools").exists());
        assert_eq!(std::fs::read_dir(root.join(WORK_DIR)).unwrap().count(), 0);

        let write = |text: &'static str| {
            move |new: &Path| -> Result<(), StoreError> {
                std::fs::write(new.join("f"), text).map_err(|e| StoreError::io(new, e))
            }
        };
        let place = create(root, "a", write("first")).unwrap();
        assert_eq!(place, root.join("tools/a"));
        let again = create(root, "a", write("second"));
        assert!(matches!(again, Err(StoreError::AlreadyExists { path }) if path == "tools/a"));
        assert_eq!(std::fs::read_to_string(place.join("f")).unwrap(), "first");
    }
}
