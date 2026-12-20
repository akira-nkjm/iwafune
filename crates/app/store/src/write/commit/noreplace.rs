//! 先にあるファイルを置き換えずに、完成した tmp をそのまま正本の名前にする（`renameat2(RENAME_NOREPLACE)`、Linux だけ）。
//! ハードリンクを張れない場所（FAT・一部のネットワークのファイルシステム）の新規作成に使う。中身を写す方式と違い、
//! 正本は完成した本文のまま現れるので、ロックを取らない読み側が書きかけを読まず、落ちても書きかけが残らない。

use std::io;
use std::path::Path;

/// `from` を、まだ無い `to` に名前を変えて置く。既にあれば `AlreadyExists`。
/// 使えない環境（Linux 以外・カーネルやファイルシステムが対応しない）では `Unsupported`（呼び出し側が別の方法に倒す）。
#[cfg(target_os = "linux")]
pub(super) fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(Errno::EXIST) => Err(io::Error::from(io::ErrorKind::AlreadyExists)),
        // フラグや呼び出しに対応しないときだけ別の方法に倒す。権限などほかの誤りはそのまま返す
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => {
            Err(io::Error::from(io::ErrorKind::Unsupported))
        }
        Err(e) => Err(io::Error::from_raw_os_error(e.raw_os_error())),
    }
}

#[cfg(not(target_os = "linux"))]
pub(super) fn rename_noreplace(_from: &Path, _to: &Path) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}
