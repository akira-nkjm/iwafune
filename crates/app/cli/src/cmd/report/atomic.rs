//! `fune report export` のファイル書き出し: 一時ファイルへ書いてから名前を変えて置く。
//! 一時ファイルは置き先の名前に依らない短い固定の名前にする（置き先の名前が長くても、ファイル名の長さの上限を超えない）。

use anyhow::Context;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// 一時ファイル名の先頭（書き出しが途中で止まって残ったものを、次の書き出しが見分けて消す目印）。
pub(super) const TMP_PREFIX: &str = ".fune-tmp-";

/// プロセス内で一時ファイル名を重ねないための連番。
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// 同じ場所の新しい一時ファイルへ書いてから名前を変えて置く（途中で書けなくなっても、置き先には前の内容か何も無い状態が残り、書きかけは残らない）。
/// 先にあった一時ファイル（シンボリックリンクを含む）は、リンク先は触らずに消す。書けなければ一時ファイルを消す。
/// 置き先に普通のファイルがあれば、その権限を引き継ぐ（利用者が絞った権限が、置き換えで緩まない）。無ければ、直接作るときと同じ既定の権限になる。
pub(super) fn write_replacing(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!("{TMP_PREFIX}{}-{n}", std::process::id()));
    if std::fs::symlink_metadata(&tmp).is_ok() {
        std::fs::remove_file(&tmp).with_context(|| format!("Cannot remove {}", tmp.display()))?;
    }
    let existing = std::fs::symlink_metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file);
    let written = open_tmp(&tmp, existing.as_ref())
        .and_then(|mut f| {
            std::io::Write::write_all(&mut f, bytes)?;
            if let Some(m) = &existing {
                f.set_permissions(m.permissions())?;
            }
            Ok(())
        })
        .and_then(|()| std::fs::rename(&tmp, path));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("Cannot write {}", path.display()));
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

/// 書き出しが途中で止まって残った一時ファイル（`TMP_PREFIX` で始まる普通のファイルとシンボリックリンク）を `dirs` の直下から消す。
/// リンクはたどらず、ほかのファイルとディレクトリは触らない。出力先のロックを持っている間に呼ぶ（ほかの書き出しの一時ファイルを消さない）。
pub(super) fn remove_leftover_temps(dirs: &[&Path]) -> anyhow::Result<()> {
    for dir in dirs {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e).with_context(|| format!("Cannot read {}", dir.display())),
        };
        for entry in entries {
            let entry = entry.with_context(|| format!("Cannot read {}", dir.display()))?;
            if !entry.file_name().to_string_lossy().starts_with(TMP_PREFIX) {
                continue;
            }
            let removable = entry
                .file_type()
                .is_ok_and(|t| t.is_file() || t.is_symlink());
            if removable {
                let p = entry.path();
                std::fs::remove_file(&p)
                    .with_context(|| format!("Cannot remove {}", p.display()))?;
            }
        }
    }
    Ok(())
}
