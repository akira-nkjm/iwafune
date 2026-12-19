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

/// `./` と `a/../` を畳んだ相対パス（`#[path = "./a.rs"]` と `mod a;` が同じファイルを読むのを同じ名前にする）。
fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// `#[cfg(…)]` を、テストをビルドするときの条件で評価する。`test` は真、`any()` は偽、`all()` は真。
/// feature やターゲットなど、ここで決められない条件は None（宣言を数える側に倒す）。
fn eval_cfg(meta: &syn::Meta) -> Option<bool> {
    use syn::punctuated::Punctuated;
    match meta {
        syn::Meta::Path(path) if path.is_ident("test") || path.is_ident("true") => Some(true),
        syn::Meta::Path(path) if path.is_ident("false") => Some(false),
        syn::Meta::List(list) => {
            let args = list
                .parse_args_with(Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated)
                .ok()?;
            let values: Vec<Option<bool>> = args.iter().map(eval_cfg).collect();
            if list.path.is_ident("not") && values.len() == 1 {
                values[0].map(|value| !value)
            } else if list.path.is_ident("any") {
                if values.contains(&Some(true)) {
                    Some(true)
                } else if values.iter().all(|value| *value == Some(false)) {
                    Some(false)
                } else {
                    None
                }
            } else if list.path.is_ident("all") {
                if values.contains(&Some(false)) {
                    Some(false)
                } else if values.iter().all(|value| *value == Some(true)) {
                    Some(true)
                } else {
                    None
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

/// 項目の `#[cfg(…)]` が、テストのビルドで偽と決まらないか（偽と決まる宣言のファイルは読まれない）。
fn cfg_enabled(attrs: &[syn::Attribute]) -> bool {
    attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"))
        .all(|attr| {
            attr.parse_args::<syn::Meta>()
                .ok()
                .and_then(|meta| eval_cfg(&meta))
                != Some(false)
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
            syn::Item::Mod(module) if module.content.is_none() && cfg_enabled(&module.attrs) => {
                // `#[path = "x.rs"]` があれば、読まれるのは `mod` の名前ではなくそのファイル。
                match path_attribute(&module.attrs) {
                    Some(path) => normalize(&path).strip_suffix(".rs").map(str::to_owned),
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

    #[test]
    fn a_path_attribute_equals_the_plain_declaration() {
        for text in [
            "#[path = \"./a.rs\"] mod x;\n",
            "#[path = \"sub/../a.rs\"] mod x;\n",
            "#[path = \"././a.rs\"] mod x;\n",
        ] {
            let files = tests::rels(&[tests::ENTRY_FILE, "crates/app/x/tests/it/a.rs"]);
            assert!(
                undeclared(tests::ENTRY_FILE, text, &files).is_empty(),
                "{text}"
            );
        }
    }

    #[test]
    fn a_declaration_that_cfg_disables_does_not_count() {
        let files = tests::rels(&[tests::ENTRY_FILE, "crates/app/x/tests/it/a.rs"]);
        for text in [
            "#[cfg(any())] mod a;\n",
            "#[cfg(not(test))] mod a;\n",
            "#[cfg(all(test, any()))] mod a;\n",
            "#[cfg(not(all()))] mod a;\n",
            "#[cfg(test)] #[cfg(not(test))] mod a;\n",
        ] {
            assert_eq!(
                undeclared(tests::ENTRY_FILE, text, &files).len(),
                1,
                "{text}"
            );
        }
        for text in [
            "#[cfg(test)] mod a;\n",
            "#[cfg(not(any()))] mod a;\n",
            "#[cfg(feature = \"x\")] mod a;\n",
            "#[cfg(all())] mod a;\n",
            "#[cfg(any(test, feature = \"x\"))] mod a;\n",
            "#[cfg_attr(test, allow(dead_code))] mod a;\n",
        ] {
            assert!(
                undeclared(tests::ENTRY_FILE, text, &files).is_empty(),
                "{text}"
            );
        }
    }
}
