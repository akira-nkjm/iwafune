//! 設計ファイルの書き込みの入口の検査（CONTRIBUTING.md の「構成のルール」5）。
//!
//! 設計データへの編集は Op（`fune-ops` の `apply`）だけを通す。`fune_store::write::commit` を呼んでよいのは
//! `fune-store` と `fune-ops` の中だけで、そのほかの crate のテスト以外のコードが呼んだら違反にする。
//! Op にしない書き込みは [`EXCEPTIONS`] に理由付きで挙げたファイルだけが持つ（足すときは registry.md と CONTRIBUTING.md の例外の文も直す）。

use crate::scan::{is_test_file, is_test_item, use_paths, visit_token_paths};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use syn::visit::{self, Visit};
use syn::{Item, ItemUse, Stmt};

/// `commit` を呼んでよい crate のディレクトリ（store 自身と、Op の適用・取り消し・やり直し）。
const HOMES: &[&str] = &["crates/app/store/", "crates/app/ops/", "crates/xtask/"];

/// Op を通さずに書いてよいファイルと理由。
const EXCEPTIONS: &[(&str, &str)] = &[
    (
        "crates/app/service/src/format.rs",
        "`fune fmt`: rewrites every file into canonical form without changing the design (not an edit)",
    ),
    (
        "crates/app/service/src/shared_catalog.rs",
        "`fune catalog fetch`: writes only the derived `catalog.lock` decided by fetching the shared catalogs (not a design edit)",
    ),
];

/// 違反を `errors` に積む。
pub fn check(root: &Path, files: &[PathBuf], errors: &mut Vec<String>) {
    for file in files {
        let rel = file.trim_prefix(root).to_string_lossy().replace('\\', "/");
        if !rel.starts_with("crates/") || !rel.ends_with(".rs") {
            continue;
        }
        if !in_scope(&rel) {
            continue;
        }
        match std::fs::read_to_string(file) {
            Ok(text) => errors.extend(violation(&rel, &text)),
            Err(error) => errors.push(format!("{rel}: cannot read Rust source: {error}")),
        }
    }
}

/// 書き込みの入口を検査する Rust ファイルか。
fn in_scope(rel: &str) -> bool {
    !is_test_file(rel)
        && !HOMES.iter().any(|h| rel.starts_with(h))
        && !EXCEPTIONS.iter().any(|(path, _)| *path == rel)
}

/// そのファイルが Op を通さない書き込みの入口を持っていれば、その説明。
fn violation(rel: &str, text: &str) -> Option<String> {
    if !in_scope(rel) {
        return None;
    }
    let file = match syn::parse_file(text) {
        Ok(file) => file,
        Err(error) => return Some(format!("{rel}: cannot parse Rust source: {error}")),
    };
    let mut calls = CommitReferences::default();
    calls.visit_file(&file);
    calls.found.then(|| {
        format!(
            "{rel}: calls `fune_store::write::commit`. Design edits go through an Op (apply in fune-ops). \
             Writes that are not Ops are listed with a reason in EXCEPTIONS of crates/xtask/src/store_writes.rs"
        )
    })
}

#[derive(Default)]
struct CommitReferences {
    aliases: BTreeMap<String, Vec<String>>,
    found: bool,
}

impl CommitReferences {
    /// use の別名を現在のスコープに登録し、スコープを離れるときに復元する。
    fn scoped<'a>(
        &mut self,
        items: impl Iterator<Item = &'a Item>,
        inherit: bool,
        visit: impl FnOnce(&mut Self),
    ) {
        let saved = if inherit {
            self.aliases.clone()
        } else {
            std::mem::take(&mut self.aliases)
        };
        for item in items {
            if let Item::Use(ItemUse { tree, .. }) = item
                && !is_test_item(item)
            {
                let mut paths = Vec::new();
                use_paths(tree, Vec::new(), &mut paths);
                for (path, alias) in paths {
                    if alias != "*" {
                        self.aliases.insert(alias, path);
                    }
                }
            }
        }
        visit(self);
        self.aliases = saved;
    }

    fn is_commit(&self, path: &[String]) -> bool {
        let Some((head, tail)) = path.split_first() else {
            return false;
        };
        let alias = self.aliases.get(head);
        let mut segments = alias
            .iter()
            .flat_map(|segments| segments.iter())
            .chain(alias.is_none().then_some(head))
            .chain(tail)
            .map(String::as_str);
        match (segments.next(), segments.next(), segments.next()) {
            (Some("fune_store"), Some("write"), Some("commit"))
            | (Some("fune_store" | "write"), Some("commit"), None) => segments.next().is_none(),
            _ => false,
        }
    }
}

impl<'ast> Visit<'ast> for CommitReferences {
    fn visit_file(&mut self, file: &'ast syn::File) {
        self.scoped(file.items.iter(), false, |this| {
            visit::visit_file(this, file)
        });
    }

    fn visit_item(&mut self, item: &'ast Item) {
        if self.found || is_test_item(item) {
            return;
        }
        if let Item::Mod(module) = item
            && let Some((_, items)) = &module.content
        {
            self.scoped(items.iter(), false, |this| visit::visit_item(this, item));
        } else {
            visit::visit_item(self, item);
        }
    }

    fn visit_block(&mut self, block: &'ast syn::Block) {
        let items = block.stmts.iter().filter_map(|statement| match statement {
            Stmt::Item(item) => Some(item),
            _ => None,
        });
        self.scoped(items, true, |this| visit::visit_block(this, block));
    }

    fn visit_item_use(&mut self, item: &'ast ItemUse) {
        let mut paths = Vec::new();
        use_paths(&item.tree, Vec::new(), &mut paths);
        self.found |= paths.iter().any(|(path, _)| self.is_commit(path));
    }

    fn visit_expr_path(&mut self, expr: &'ast syn::ExprPath) {
        let path: Vec<_> = expr
            .path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();
        self.found |= expr.qself.is_none() && self.is_commit(&path);
        visit::visit_expr_path(self, expr);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        visit_token_paths(mac.tokens.clone(), &mut |path| {
            self.found |= self.is_commit(&path)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALL: &str = "fn f() { fune_store::write::commit(root, &changes); }";

    #[test]
    fn commit_outside_store_and_ops_is_rejected() {
        assert!(violation("crates/app/server/src/routes.rs", CALL).is_some());
        assert!(violation("crates/app/service/src/edit.rs", CALL).is_some());
        assert!(
            violation(
                "crates/app/service/src/edit.rs",
                "use fune_store::{commit, load};"
            )
            .is_some()
        );
        assert!(
            violation(
                "crates/app/service/src/edit.rs",
                "fn f() { fune_store::commit(a, b); }"
            )
            .is_some()
        );
    }

    #[test]
    fn store_ops_exceptions_and_tests_are_allowed() {
        assert!(violation("crates/app/ops/src/apply.rs", CALL).is_none());
        assert!(violation("crates/app/store/src/project.rs", CALL).is_none());
        for (path, _) in EXCEPTIONS {
            assert!(violation(path, CALL).is_none());
        }
        assert!(violation("crates/app/service/tests/x.rs", CALL).is_none());
        let in_tests = format!("fn f() {{}}\n#[cfg(test)]\nmod tests {{ {CALL} }}");
        assert!(violation("crates/app/service/src/edit.rs", &in_tests).is_none());
    }

    #[test]
    fn a_commit_variable_is_not_a_call() {
        let text = "use fune_store::load;\nfn f() { let commit = mirror.resolve(rev)?; }";
        assert!(violation("crates/app/service/src/shared_catalog/git.rs", text).is_none());
    }
}

#[cfg(test)]
mod regressions {
    use super::*;

    #[test]
    fn commit_text_in_comments_and_strings_is_ignored() {
        let path = "crates/app/service/src/edit.rs";
        for text in [
            "// write::commit(a, b)",
            r#"const DOC: &str = "write::commit(a, b)";"#,
        ] {
            assert!(violation(path, text).is_none(), "{text}");
        }
    }

    #[test]
    fn commit_called_through_store_module_alias_is_detected() {
        let path = "crates/app/service/src/edit.rs";
        let text = "use fune_store::{write as writer}; fn f() { writer::commit(a, b); }";
        assert!(violation(path, text).is_some());
    }
}
