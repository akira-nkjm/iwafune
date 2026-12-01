//! 1 つのバイナリにまとめた統合テストの宣言漏れの検査。
//!
//! `tests/it/main.rs` を持つ crate では、テストのファイルは `tests/it/` に置き、`main.rs` の `mod` の行で読む。
//! `mod` に書かれていないファイルはコンパイルされず、試験が黙って実行されなくなるので、違反にする。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// まとめたテストの入口のファイル名（`tests/it/main.rs`）。
const ENTRY: &str = "/tests/it/main.rs";

/// 違反を `errors` に積む。
pub fn check(root: &Path, files: &[PathBuf], errors: &mut Vec<String>) {
    let rels: Vec<String> = files
        .iter()
        .map(|f| f.trim_prefix(root).to_string_lossy().replace('\\', "/"))
        .collect();
    for entry in rels.iter().filter(|r| r.ends_with(ENTRY)) {
        let Ok(text) = std::fs::read_to_string(root.join(entry)) else {
            continue;
        };
        errors.extend(undeclared(entry, &text, &rels));
    }
}

/// `entry`（`…/tests/it/main.rs`）の隣にあるのに、`mod` の行が無いファイルの違反の文。
fn undeclared(entry: &str, text: &str, rels: &[String]) -> Vec<String> {
    let dir = entry.trim_end_matches("main.rs");
    let declared = declared_modules(text);
    rels.iter()
        .filter_map(|r| r.strip_prefix(dir)?.strip_suffix(".rs"))
        .filter(|stem| !stem.contains('/') && *stem != "main" && !declared.contains(*stem))
        .map(|stem| {
            format!(
                "{dir}{stem}.rs: not declared in {entry} (add `mod {stem};`), so its tests are never run. \
                 A test that needs a process of its own goes directly under tests/"
            )
        })
        .collect()
}

/// `mod x;` の行で宣言されたモジュールの名前。
fn declared_modules(text: &str) -> BTreeSet<&str> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("mod ")?.strip_suffix(';'))
        .map(str::trim)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY_FILE: &str = "crates/app/x/tests/it/main.rs";

    fn rels(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    #[test]
    fn a_file_without_a_mod_line_is_reported() {
        let files = rels(&[
            ENTRY_FILE,
            "crates/app/x/tests/it/a.rs",
            "crates/app/x/tests/it/b.rs",
        ]);
        let errors = undeclared(ENTRY_FILE, "//! doc\nmod a;\n", &files);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("tests/it/b.rs") && errors[0].contains("`mod b;`"));
    }

    #[test]
    fn declared_files_nested_files_and_other_crates_are_not_reported() {
        let files = rels(&[
            ENTRY_FILE,
            "crates/app/x/tests/it/a.rs",
            "crates/app/x/tests/it/a/samples.rs",
            "crates/app/x/tests/alone.rs",
            "crates/app/y/tests/it/c.rs",
        ]);
        assert!(undeclared(ENTRY_FILE, "mod a;\n", &files).is_empty());
    }
}
