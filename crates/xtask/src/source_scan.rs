//! ワークスペースのソースを行ごとに読む検査が共有する走査。

use std::iter::Zip;
use std::ops::RangeFrom;
use std::path::{Path, PathBuf};
use std::str::Lines;

/// 元のテキストの行とその行番号（1 始まり）。
pub type NumberedLines<'a> = Zip<RangeFrom<usize>, Lines<'a>>;

/// テキストを行番号つきで読む。
pub fn numbered_lines(text: &str) -> NumberedLines<'_> {
    (1..).zip(text.lines())
}

/// 一覧の順に対象ファイルの相対パスと行を渡す。読み取りに失敗したファイルの診断を返す。
pub fn for_each_file(
    root: &Path,
    files: &[PathBuf],
    in_scope: impl Fn(&str) -> bool,
    mut visit: impl FnMut(&str, NumberedLines<'_>),
) -> Vec<String> {
    let mut errors = Vec::new();
    for file in files {
        let rel = file.trim_prefix(root).to_string_lossy().replace('\\', "/");
        if in_scope(&rel) {
            match std::fs::read_to_string(file) {
                Ok(text) => visit(&rel, numbered_lines(&text)),
                Err(error) => errors.push(format!("{rel}: cannot read source: {error}")),
            }
        }
    }
    errors
}

/// `web/src/` のテスト以外の TS（生成物とテストの補助を除く）。
pub fn is_web_production(rel: &str) -> bool {
    let code = rel.ends_with(".ts") || rel.ends_with(".tsx");
    code && rel.starts_with("web/src/")
        && !rel.contains("/gen/")
        && !rel.starts_with("web/src/test/")
        && !is_web_test(rel)
}

/// Vitest の対象となるテストファイルの接尾辞か。
pub(crate) fn is_web_test(path: &str) -> bool {
    path.ends_with(".test.ts") || path.ends_with(".test.tsx")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_web_source_is_an_architecture_error() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let file = root.join("web/src/absent.ts");
        let mut errors = Vec::new();
        crate::web_strings::check(root, &[file], &mut errors);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("web/src/absent.ts"))
        );
    }

    #[test]
    fn web_test_exclusion_matches_vitest_suffix() {
        assert!(is_web_production("web/src/part.test.helpers.ts"));
        assert!(!is_web_production("web/src/part.test.ts"));
        assert!(!is_web_production("web/src/part.test.tsx"));
    }
}
