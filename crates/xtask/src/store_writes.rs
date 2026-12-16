//! 設計ファイルの書き込みの入口の検査（CONTRIBUTING.md の「構成のルール」5）。
//!
//! 設計データへの編集は Op（`fune-ops` の `apply`）だけを通す。`fune_store::write::commit` を呼んでよいのは
//! `fune-store` と `fune-ops` の中だけで、そのほかの crate のテスト以外のコードが呼んだら違反にする。
//! Op にしない書き込みは [`EXCEPTIONS`] に理由付きで挙げたファイルだけが持つ（足すときは registry.md と CONTRIBUTING.md の例外の文も直す）。

use crate::scan::{
    is_test, is_test_file, is_test_impl_item, is_test_item, is_test_trait_item, use_paths,
    visit_token_paths,
};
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

/// モジュールごとの別名表（use と extern crate）を、外側から内側の順に積む。末尾が今いるモジュール。
struct CommitReferences {
    tables: Vec<BTreeMap<String, Vec<String>>>,
    found: bool,
}

impl Default for CommitReferences {
    fn default() -> Self {
        Self {
            tables: vec![BTreeMap::new()],
            found: false,
        }
    }
}

impl CommitReferences {
    /// 別名を現在のスコープに登録し、スコープを離れるときに復元する。
    /// モジュール（`inherit` が偽）は新しい表を積み、ブロックは今の表を引き継ぐ。
    fn scoped<'a>(
        &mut self,
        items: impl Iterator<Item = &'a Item>,
        inherit: bool,
        visit: impl FnOnce(&mut Self),
    ) {
        let saved = self.tables.last().cloned().unwrap_or_default();
        if !inherit {
            self.tables.push(BTreeMap::new());
        }
        for item in items.filter(|item| !is_test_item(item)) {
            match item {
                Item::Use(ItemUse { tree, .. }) => {
                    let mut paths = Vec::new();
                    use_paths(tree, Vec::new(), &mut paths);
                    for (path, alias) in paths.into_iter().filter(|(_, alias)| alias != "*") {
                        self.register(alias, path);
                    }
                }
                Item::ExternCrate(extern_crate) => {
                    if let Some((_, alias)) = &extern_crate.rename {
                        self.register(alias.to_string(), vec![extern_crate.ident.to_string()]);
                    }
                }
                _ => {}
            }
        }
        visit(self);
        if inherit {
            if let Some(table) = self.tables.last_mut() {
                *table = saved;
            }
        } else {
            self.tables.pop();
        }
    }

    fn register(&mut self, alias: String, path: Vec<String>) {
        if let Some(table) = self.tables.last_mut() {
            table.insert(alias, path);
        }
    }

    /// `self::` と `super::` をたどり、先頭の名前を別名表で展開する（`super` は外側のモジュールの表で読む）。
    fn resolve(&self, path: &[String]) -> Vec<String> {
        let mut depth = self.tables.len().saturating_sub(1);
        let mut segments = path.to_vec();
        let mut looked = false;
        for _ in 0..32 {
            match segments.first().map(String::as_str) {
                Some("self") => {
                    segments.remove(0);
                    looked = false;
                }
                Some("super") if depth > 0 => {
                    depth -= 1;
                    segments.remove(0);
                    looked = false;
                }
                Some(head) if !looked => {
                    looked = true;
                    let Some(alias) = self.tables.get(depth).and_then(|table| table.get(head))
                    else {
                        break;
                    };
                    segments.splice(0..1, alias.iter().cloned());
                }
                _ => break,
            }
        }
        segments
    }

    fn is_commit(&self, path: &[String]) -> bool {
        let segments = self.resolve(path);
        let names: Vec<&str> = segments.iter().map(String::as_str).collect();
        matches!(
            names[..],
            ["fune_store", "write", "commit"] | ["fune_store" | "write", "commit"]
        )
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

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        if !is_test(&arm.attrs) {
            visit::visit_arm(self, arm);
        }
    }

    fn visit_impl_item(&mut self, item: &'ast syn::ImplItem) {
        if !is_test_impl_item(item) {
            visit::visit_impl_item(self, item);
        }
    }

    fn visit_trait_item(&mut self, item: &'ast syn::TraitItem) {
        if !is_test_trait_item(item) {
            visit::visit_trait_item(self, item);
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

    #[test]
    fn extern_crate_alias_and_super_imports_are_resolved() {
        let path = "crates/app/service/src/edit.rs";
        for text in [
            "extern crate fune_store as store; fn f() { store::write::commit(a, b); }",
            "use fune_store::write; mod nested { use super::write; fn f() { let _ = write::commit(a, b); } }",
            "use fune_store::write; mod a { mod b { use super::super::write as w; fn f() { w::commit(a, b); } } }",
            "use fune_store::write; mod nested { fn f() { super::write::commit(a, b); } }",
            "use fune_store::write as w; mod nested { use super::w as x; fn f() { x::commit(a, b); } }",
            "use fune_store::write::commit; mod nested { use super::commit; fn f() { commit(a, b); } }",
        ] {
            assert!(violation(path, text).is_some(), "{text}");
        }
    }

    #[test]
    fn unrelated_super_and_self_aliases_are_not_flagged() {
        let path = "crates/app/service/src/edit.rs";
        for text in [
            "use other::write; mod nested { use super::write; fn f() { write::commit(a, b); } }",
            "mod write { pub fn commit() {} } mod nested { fn f() { super::write::other(); } }",
            "use self::a as a; fn f() { a::commit(); }",
        ] {
            assert!(violation(path, text).is_none(), "{text}");
        }
    }

    #[test]
    fn cfg_test_members_and_arms_are_excluded_but_production_ones_are_not() {
        let path = "crates/app/service/src/edit.rs";
        for text in [
            "impl Foo { #[cfg(test)] fn helper() { fune_store::write::commit(a, b); } }",
            "trait Foo { #[cfg(test)] fn helper() { fune_store::write::commit(a, b); } }",
            "fn f() { match n { #[cfg(test)] 0 => fune_store::write::commit(a, b), _ => {} } }",
        ] {
            assert!(violation(path, text).is_none(), "{text}");
        }
        for text in [
            "impl Foo { fn helper() { fune_store::write::commit(a, b); } }",
            "trait Foo { fn helper() { fune_store::write::commit(a, b); } }",
            "fn f() { match n { 0 => fune_store::write::commit(a, b), _ => {} } }",
        ] {
            assert!(violation(path, text).is_some(), "{text}");
        }
    }
}
