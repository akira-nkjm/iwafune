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
        match std::fs::read_to_string(root.join(entry)) {
            Ok(text) => errors.extend(undeclared(entry, &text, &rels)),
            Err(error) => errors.push(format!("{entry}: cannot read test entry: {error}")),
        }
    }
}

/// `entry`（`…/tests/it/main.rs`）の隣にあるのに、`mod` の行が無いファイルの違反の文。
fn undeclared(entry: &str, text: &str, rels: &[String]) -> Vec<String> {
    let dir = entry.trim_end_matches("main.rs");
    let declared = match declared_modules(text) {
        Ok(declared) => declared,
        Err(error) => {
            return vec![format!(
                "{entry}: cannot parse test module declarations: {error}"
            )];
        }
    };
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

/// `#[path = "…"]` の値。
fn path_attribute(attrs: &[syn::Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| match &attr.meta {
        syn::Meta::NameValue(meta) if meta.path.is_ident("path") => match &meta.value {
            syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(path),
                ..
            }) => Some(path.value()),
            _ => None,
        },
        _ => None,
    })
}

/// 外部ファイルを読むトップレベルのモジュール宣言を集める。
fn declared_modules(text: &str) -> syn::Result<BTreeSet<String>> {
    use syn::ext::IdentExt;
    let file = syn::parse_file(text)?;
    Ok(file
        .items
        .into_iter()
        .filter_map(|item| match item {
            syn::Item::Mod(module) if module.content.is_none() => {
                // `#[path = "x.rs"]` があれば、読まれるのは `mod` の名前ではなくそのファイル。
                match path_attribute(&module.attrs) {
                    Some(path) => path.strip_suffix(".rs").map(str::to_owned),
                    None => Some(module.ident.unraw().to_string()),
                }
            }
            _ => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) const ENTRY_FILE: &str = "crates/app/x/tests/it/main.rs";

    pub(super) fn rels(names: &[&str]) -> Vec<String> {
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

#[cfg(test)]
mod regressions {
    use super::*;

    #[test]
    fn declarations_are_parsed_as_rust_items() {
        let declared = declared_modules(
            "mod a; // note
pub mod b;
#[cfg(test)] mod c;
/*
mod d;
*/
mod e {}",
        )
        .unwrap();
        assert_eq!(declared.into_iter().collect::<Vec<_>>(), ["a", "b", "c"]);
    }

    #[test]
    fn path_attribute_declares_the_file_it_names() {
        let files = tests::rels(&[
            tests::ENTRY_FILE,
            "crates/app/x/tests/it/a.rs",
            "crates/app/x/tests/it/other.rs",
        ]);
        let text = "#[path = \"other.rs\"] mod a;\nmod other;\n";
        let errors = undeclared(tests::ENTRY_FILE, text, &files);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("tests/it/a.rs"));
        let renamed = "#[path = \"a.rs\"] mod renamed;\n#[path = \"other.rs\"] mod other_name;\n";
        assert!(undeclared(tests::ENTRY_FILE, renamed, &files).is_empty());
    }
}
