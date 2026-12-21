//! 中身を写す新規作成（ハードリンクも置き換えない名前の変更も使えない場所の最後の手）が途中で失敗したときの後片付け。
//! 書きかけは自分が作ったファイルなので消す。消せなければ、正本の名前に書きかけが残る（次の新規作成も `AlreadyExists` で
//! 止まる）ので、そのパスを誤りに書き、呼び出し側が「元に戻した」と報告しないよう印を付ける（[`is_left_behind`]）。

use std::error::Error;
use std::fmt;
use std::io;
use std::path::Path;

/// 消せずに残った書きかけ（誤りの中身。[`is_left_behind`] で見分ける）。
#[derive(Debug)]
struct LeftBehind(String);

impl fmt::Display for LeftBehind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for LeftBehind {}

/// 写す途中の誤り `error` のあと、書きかけ `target` を消した結果 `removed` から返す誤りを作る。
/// 消せたら `error` のまま。消せなければ、`error` と、残ったパスと消せなかった理由を併せた誤り。
pub(super) fn discard(target: &Path, error: io::Error, removed: io::Result<()>) -> io::Error {
    match removed {
        Ok(()) => error,
        Err(cleanup) => io::Error::new(
            error.kind(),
            LeftBehind(format!(
                "{error}; the partial file {} could not be removed ({cleanup})",
                target.display()
            )),
        ),
    }
}

/// 書きかけが正本の名前に残った誤りか（[`discard`] が作ったもの）。
pub(super) fn is_left_behind(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|e| e.is::<LeftBehind>())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 書きかけを消せたら、写す途中の誤りをそのまま返す（残ったものは無い）。
    #[test]
    fn a_removed_partial_file_keeps_the_copy_error() {
        let error = discard(
            Path::new("parts/X.toml"),
            io::Error::other("disk full"),
            Ok(()),
        );
        assert_eq!(error.to_string(), "disk full");
        assert!(!is_left_behind(&error));
    }

    /// 書きかけを消せなければ、そのパスと消せなかった理由を誤りに書き、残ったと見分けられる。
    #[test]
    fn an_unremovable_partial_file_is_named_and_marked() {
        let error = discard(
            Path::new("parts/X.toml"),
            io::Error::other("disk full"),
            Err(io::Error::from(io::ErrorKind::PermissionDenied)),
        );
        let text = error.to_string();
        assert!(text.contains("disk full"), "{text}");
        assert!(text.contains("parts/X.toml"), "{text}");
        assert!(is_left_behind(&error));
    }
}
