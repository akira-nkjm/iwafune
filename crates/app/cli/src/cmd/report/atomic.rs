//! `fune report export`・`fune geometry export` のファイル書き出し: 一時ファイルへ書いてから名前を変えて置く。
//! 一時ファイルは置き先の名前に依らない短い名前にする（置き先の名前が長くても、ファイル名の長さの上限を超えない）。
//! 途中で止まって残った一時ファイルは消さない（ディレクトリを一覧せず、名前が似ているだけの利用者のファイルを消すおそれを持たない）。

use anyhow::Context;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// 一時ファイル名の先頭。
pub(super) const TMP_PREFIX: &str = ".fune-tmp-";

/// プロセス内で一時ファイル名を重ねないための連番。
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// 同じ場所の新しい一時ファイルへ書いてから名前を変えて置く（途中で書けなくなっても、置き先には前の内容か何も無い状態が残り、書きかけは残らない）。
/// 一時ファイルは `create_new` で作るので、先にあるファイルは上書きも削除もしない（作れなければ失敗する）。書けなければ、自分で作った一時ファイルを消す。
/// 置き先に普通のファイルがあれば、その権限を引き継ぐ（利用者が絞った権限が、置き換えで緩まない）。無ければ、直接作るときと同じ既定の権限になる。
pub(in crate::cmd) fn write_replacing(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!("{TMP_PREFIX}{}-{n}", std::process::id()));
    let existing = std::fs::symlink_metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file);
    let file = open_tmp(&tmp, existing.as_ref())
        .with_context(|| format!("Cannot write {}", path.display()))?;
    let written = fill(file, bytes, existing.as_ref()).and_then(|()| std::fs::rename(&tmp, path));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("Cannot write {}", path.display()));
    }
    Ok(())
}

/// 一時ファイルへ内容を書き、置き換える先の権限を写す。
fn fill(
    mut f: std::fs::File,
    bytes: &[u8],
    existing: Option<&std::fs::Metadata>,
) -> std::io::Result<()> {
    std::io::Write::write_all(&mut f, bytes)?;
    if let Some(m) = existing {
        f.set_permissions(m.permissions())?;
    }
    Ok(())
}

/// 一時ファイルを新しく作る。置き換えるときは、権限を写すまで他の利用者に読まれないよう 0600 で作る（unix）。
fn open_tmp(tmp: &Path, existing: Option<&std::fs::Metadata>) -> std::io::Result<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    if existing.is_some() {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = existing;
    opts.open(tmp)
}
