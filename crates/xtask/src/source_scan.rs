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

/// 一覧の順に対象ファイルの相対パスと行を渡す。読めないファイルは飛ばす。
pub fn for_each_file(
    root: &Path,
    files: &[PathBuf],
    in_scope: impl Fn(&str) -> bool,
    mut visit: impl FnMut(&str, NumberedLines<'_>),
) {
    for file in files {
        let rel = file.trim_prefix(root).to_string_lossy().replace('\\', "/");
        if in_scope(&rel)
            && let Ok(text) = std::fs::read_to_string(file)
        {
            visit(&rel, numbered_lines(&text));
        }
    }
}

/// `web/src/` のテスト以外の TS（生成物とテストの補助を除く）。
pub fn is_web_production(rel: &str) -> bool {
    let code = rel.ends_with(".ts") || rel.ends_with(".tsx");
    code && rel.starts_with("web/src/")
        && !rel.contains("/gen/")
        && !rel.starts_with("web/src/test/")
        && !rel.contains(".test.")
}
