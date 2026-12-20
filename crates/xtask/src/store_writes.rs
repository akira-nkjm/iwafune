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

/// 別名の道と、それを定義したスコープ（`CommitReferences::tables` の添字）。道の先頭の名前は、そのスコープの表で読む。
#[derive(Clone)]
struct Alias {
    path: Vec<String>,
    scope: usize,
}

/// スコープ（モジュールとブロック）ごとの別名表（use と extern crate）を、外側から内側の順に積む。末尾が今いるスコープ。
struct CommitReferences {
    tables: Vec<BTreeMap<String, Alias>>,
    /// 今いるモジュールの名前（ファイルの根から）。`tables` の長さは `names` の長さ + 1。
    names: Vec<String>,
    /// ファイルの根と全インラインモジュールの別名表（根からのパスで引く）。別名の道を定義したモジュールで読むのに使う。
    modules: BTreeMap<Vec<String>, BTreeMap<String, Vec<String>>>,
    found: bool,
}

/// 別名表に登録する（use と extern crate）。テスト専用の項目は含めない。
fn aliases<'a>(items: impl Iterator<Item = &'a Item>) -> BTreeMap<String, Vec<String>> {
    let mut table = BTreeMap::new();
    for item in items.filter(|item| !is_test_item(item)) {
        match item {
            Item::Use(ItemUse { tree, .. }) => {
                let mut paths = Vec::new();
                use_paths(tree, Vec::new(), &mut paths);
                table.extend(
                    paths
                        .into_iter()
                        .filter(|(_, alias)| alias != "*")
                        .map(|(p, a)| (a, p)),
                );
            }
            // 名前を変えない `extern crate x;` も、`self::x`・`super::x` で外部 crate を指すので登録する
            Item::ExternCrate(extern_crate) => {
                let name = extern_crate.ident.to_string();
                let alias = extern_crate
                    .rename
                    .as_ref()
                    .map_or_else(|| name.clone(), |(_, alias)| alias.to_string());
                table.insert(alias, vec![name]);
            }
            _ => {}
        }
    }
    table
}

/// インラインモジュールの別名表を、入れ子も含めて集める。
fn collect_modules<'a>(
    items: impl Iterator<Item = &'a Item>,
    prefix: &[String],
    out: &mut BTreeMap<Vec<String>, BTreeMap<String, Vec<String>>>,
) {
    for item in items.filter(|item| !is_test_item(item)) {
        if let Item::Mod(module) = item
            && let Some((_, inner)) = &module.content
        {
            let mut path = prefix.to_vec();
            path.push(module.ident.to_string());
            out.insert(path.clone(), aliases(inner.iter()));
            collect_modules(inner.iter(), &path, out);
        }
    }
}

impl Default for CommitReferences {
    fn default() -> Self {
        Self {
            tables: vec![BTreeMap::new()],
            names: Vec::new(),
            modules: BTreeMap::new(),
            found: false,
        }
    }
}

impl CommitReferences {
    /// 別名を新しいスコープに登録し、スコープを離れるときに捨てる。
    /// モジュール（`inherit` が偽）は空の表を、ブロックは今の表の写しを積む（外側の表は残るので、別名の道を
    /// 定義したスコープの表で読み直せる）。
    fn scoped<'a>(
        &mut self,
        items: impl Iterator<Item = &'a Item>,
        inherit: bool,
        visit: impl FnOnce(&mut Self),
    ) {
        let base = if inherit {
            self.tables.last().cloned().unwrap_or_default()
        } else {
            BTreeMap::new()
        };
        self.tables.push(base);
        let scope = self.tables.len() - 1;
        for (alias, path) in aliases(items) {
            if let Some(table) = self.tables.last_mut() {
                table.insert(alias, Alias { path, scope });
            }
        }
        visit(self);
        self.tables.pop();
    }

    /// 先頭の名前をたどって別名と子モジュールを展開する。`self::` と `super::` は今いるモジュールから読む。
    /// 先頭が別名と同じ名前で道が続く別名（`pub use x::y as x;`）は、その先頭を crate の根の表で読む。
    /// 展開した先の別名は、それを定義したスコープの表で読む（別名の道は定義したスコープからの相対。
    /// 内側のブロックの `use` が同じ名前を隠していても、外側の別名の先は外側の表で読む）。
    /// モジュールをたどった後は、そのモジュール直下の別名表（ブロックの `use` は含まない）で読む。
    /// たどったモジュールの中で別名にも子モジュールにも当たらなかった名前は、たどったモジュールの所属を残して返す
    /// （外部ファイルのモジュールの `write::commit` を、`fune_store::write::commit` と取り違えない）。
    fn resolve(&self, path: &[String]) -> Vec<String> {
        let mut module = self.names.clone();
        let mut scope = self.tables.len().checked_sub(1);
        // 最後の別名の展開より後にモジュールをたどったか（残った名前がそのモジュールの中の名前か）
        let mut navigated = false;
        let mut segments = path.to_vec();
        for _ in 0..64 {
            let Some(head) = segments.first().cloned() else {
                break;
            };
            match head.as_str() {
                "self" => {
                    segments.remove(0);
                    scope = None;
                    navigated = true;
                }
                "super" => {
                    if module.pop().is_none() {
                        // ファイルの根の `super` は、別ファイルの親モジュールを指す（ファイルごとに解析するので親は見えない）。
                        // 親が `use fune_store::write;` を持つ場合を見逃さないよう、`super` を 1 つだけ外して残りの道で判定する。
                        // 2 つ以上こえた先（祖父母）の `write` はローカルの `mod write` かもしれないので、外部 crate の名前
                        // （`fune_store`）が続くときだけ残りの道を読み、それ以外は `super` を残して一致させない。
                        let mut stripped = 0;
                        while segments.first().is_some_and(|s| s == "super") {
                            segments.remove(0);
                            stripped += 1;
                        }
                        if stripped > 1 && segments.first().is_none_or(|s| s != "fune_store") {
                            segments.insert(0, "super".to_owned());
                        }
                        break;
                    }
                    segments.remove(0);
                    scope = None;
                    navigated = true;
                }
                _ => {
                    let alias = match scope {
                        Some(i) => self.tables.get(i).and_then(|t| t.get(&head)).cloned(),
                        None => self
                            .modules
                            .get(&module)
                            .and_then(|t| t.get(&head))
                            .map(|path| Alias {
                                path: path.clone(),
                                scope: 0,
                            }),
                    };
                    if let Some(alias) = alias {
                        // 外部 crate そのものの同名の別名（`extern crate x;`・`pub use x;`）は、これ以上展開しない。
                        // 残った道は外部 crate からの道なので、たどったモジュールの所属を付けない。
                        if alias.path == [head.clone()] {
                            navigated = false;
                            break;
                        }
                        segments.splice(0..1, alias.path.iter().cloned());
                        if alias.path.first() == Some(&head) {
                            // 道が続く同名の別名（`pub use x::y as x;`）の先頭は、別名自身でなく外部 crate の名前。
                            // crate の根の表（`extern crate` を持つ）で読む（残りの道 `y` は落とさない）。
                            module.clear();
                            scope = None;
                            navigated = false;
                            continue;
                        }
                        // 別名の道は定義したスコープで読む（モジュールの外を読んだ後は、そのモジュールの表）。
                        scope = scope.map(|_| alias.scope);
                        navigated = false;
                    } else if segments.len() > 1 && self.is_module(&module, &head) {
                        module.push(head);
                        segments.remove(0);
                        scope = None;
                        navigated = true;
                    } else {
                        break;
                    }
                }
            }
        }
        if navigated {
            // たどったモジュールの所属を残す（根は `crate`）
            let mut qualified = vec!["crate".to_owned()];
            qualified.extend(module);
            qualified.extend(segments);
            return qualified;
        }
        segments
    }

    /// `module` の子に、名前が `name` のインラインモジュールがあるか。
    fn is_module(&self, module: &[String], name: &str) -> bool {
        let mut child = module.to_vec();
        child.push(name.to_owned());
        self.modules.contains_key(&child)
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
        self.modules.insert(Vec::new(), aliases(file.items.iter()));
        collect_modules(file.items.iter(), &[], &mut self.modules);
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
            self.names.push(module.ident.to_string());
            // 関数のブロックの中のモジュールは `collect_modules` が集めないので、ここで別名表を登録する（`self::` の解決に使う）
            self.modules
                .entry(self.names.clone())
                .or_insert_with(|| aliases(items.iter()));
            self.scoped(items.iter(), false, |this| visit::visit_item(this, item));
            self.names.pop();
        } else {
            visit::visit_item(self, item);
        }
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        if !is_test(&local.attrs) {
            visit::visit_local(self, local);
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

    /// 名前を変えない `extern crate` と、外部 crate そのものの再公開（`pub use fune_store;`）を `self::`・`super::` で
    /// 読んでも外部 crate の道のまま（`crate::` の所属を付けて見逃さない）。
    #[test]
    fn an_external_crate_reached_through_self_or_super_is_resolved() {
        let path = "crates/app/service/src/edit.rs";
        for text in [
            "extern crate fune_store; fn f() { self::fune_store::write::commit(a, b); }",
            "pub use fune_store; fn f() { self::fune_store::write::commit(a, b); }",
            "extern crate fune_store; mod nested { fn f() { super::fune_store::write::commit(a, b); } }",
            "pub use fune_store; mod nested { fn f() { super::fune_store::write::commit(a, b); } }",
            "mod outer { pub use fune_store; } fn f() { outer::fune_store::write::commit(a, b); }",
        ] {
            assert!(violation(path, text).is_some(), "{text}");
        }
        // 同じ名前のローカルモジュールは外部 crate ではない
        let local = "mod fune_store { pub mod write { pub fn commit() {} } } fn f() { self::fune_store::write::commit(); }";
        assert!(violation(path, local).is_none());
    }

    /// 先頭が別名と同じ名前でも、道が続く別名（`pub use write::other as write;`）は外部 crate そのものの再公開ではない。
    /// 先頭の名前は crate の根（外部 crate の名前）で読み、残りの道（`other`）を落とさない。
    #[test]
    fn a_partial_reexport_named_like_its_head_is_resolved_from_the_root() {
        let path = "crates/app/service/src/edit.rs";
        let unrelated = "extern crate self as write; pub mod other { pub fn commit() {} } \
            mod storage { pub use write::other as write; } fn main() { storage::write::commit(); }";
        assert!(violation(path, unrelated).is_none());
        let store = "extern crate fune_store as write; \
            mod storage { pub use write::write as write; } fn f() { storage::write::commit(a, b); }";
        assert!(violation(path, store).is_some());
    }

    /// 関数のブロックの中のモジュールでも、`self::` はそのモジュールの別名表で読む。
    #[test]
    fn a_module_declared_inside_a_function_resolves_self_in_its_own_aliases() {
        let path = "crates/app/service/src/edit.rs";
        let text = "fn main() { mod local { use fune_store::write; pub fn f() { self::write::commit(); } } local::f(); }";
        assert!(violation(path, text).is_some());
        let unrelated = "fn main() { mod local { use other::write; pub fn f() { self::write::commit(); } } local::f(); }";
        assert!(violation(path, unrelated).is_none());
    }

    /// 別ファイルのモジュールの根にある `super::write::commit` は、親の `use fune_store::write;` を指す（親は見えない）。
    #[test]
    fn super_at_the_root_of_a_file_module_is_flagged() {
        let path = "crates/app/service/src/edit/child.rs";
        for text in [
            "pub fn f() { super::write::commit(a, b); }",
            "pub fn f() { super::super::fune_store::write::commit(a, b); }",
        ] {
            assert!(violation(path, text).is_some(), "{text}");
        }
        assert!(violation(path, "pub fn f() { super::other::commit(a, b); }").is_none());
    }

    /// 根を 2 つ以上こえる `super::super::write::commit` は祖父母の `write` を指し、祖父母が持つローカルの `mod write` かもしれない
    /// （`use fune_store::write;` の別名とは決めつけない）。外部 crate の道（`fune_store`）が続くときだけ違反にする。
    #[test]
    fn several_supers_at_the_root_of_a_file_module_do_not_guess_the_alias() {
        let path = "crates/app/service/src/outer/child.rs";
        assert!(violation(path, "pub fn f() { super::super::write::commit(); }").is_none());
        assert!(
            violation(
                path,
                "pub fn f() { super::super::fune_store::write::commit(a, b); }"
            )
            .is_some()
        );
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
    fn cfg_test_local_statements_are_excluded_but_production_ones_are_not() {
        let path = "crates/app/service/src/edit.rs";
        let test_only = "fn f() { #[cfg(test)] let _ = fune_store::write::commit(a, b); }";
        assert!(violation(path, test_only).is_none());
        let production = "fn f() { let _ = fune_store::write::commit(a, b); }";
        assert!(violation(path, production).is_some());
    }

    #[test]
    fn reexport_through_a_child_module_is_resolved() {
        let path = "crates/app/service/src/edit.rs";
        for text in [
            "mod storage { pub use fune_store::write; } fn f() { storage::write::commit(a, b); }",
            "fn f() { storage::write::commit(a, b); } mod storage { pub use fune_store::write; }",
            "use fune_store::write; mod storage { pub use super::write as w; } fn f() { storage::w::commit(a, b); }",
            "mod a { pub mod b { pub use fune_store::write; } } fn f() { a::b::write::commit(a, b); }",
        ] {
            assert!(violation(path, text).is_some(), "{text}");
        }
        for text in [
            "mod storage { pub use other::write; } fn f() { storage::write::commit(a, b); }",
            "mod storage { pub use fune_store::write; } mod other { fn f() { storage::write::commit(a, b); } }",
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

    #[test]
    fn chained_aliases_are_followed_to_the_commit() {
        let path = "crates/app/service/src/edit.rs";
        for text in [
            "use fune_store as s; use s::write as w; fn f() { w::commit(a, b); }",
            "use fune_store::write::commit as c; use c as d; fn f() { d(a, b); }",
            "use fune_store::write as w; use w as x; fn f() { x::commit(a, b); }",
            "use fune_store as s; use s::write; use write as x; use x::commit as y; fn f() { y(a, b); }",
        ] {
            assert!(violation(path, text).is_some(), "{text}");
        }
    }

    #[test]
    fn a_child_module_is_looked_up_after_an_alias_expansion() {
        let path = "crates/app/service/src/edit.rs";
        for text in [
            "mod storage { pub use fune_store::write; } use storage as s; fn f() { s::write::commit(a, b); }",
            "use fune_store::write as w; mod m { pub use super::w as v; } use m as n; fn f() { n::v::commit(a, b); }",
        ] {
            assert!(violation(path, text).is_some(), "{text}");
        }
    }

    #[test]
    fn a_reexport_is_resolved_in_the_module_that_defines_it() {
        let path = "crates/app/service/src/edit.rs";
        for text in [
            "mod storage { mod inner { pub use fune_store::write as w; } pub use self::inner::w as writer; } fn f() { storage::writer::commit(a, b); }",
            "mod storage { mod inner { pub use fune_store::write as w; } pub use inner::w; } fn f() { storage::w::commit(a, b); }",
            "mod a { pub mod b { pub use super::w2; } pub use fune_store::write as w2; } fn f() { a::b::w2::commit(x, y); }",
            "mod a { pub mod b { pub use super::super::w3 as w4; } } use fune_store::write as w3; fn f() { a::b::w4::commit(x, y); }",
            "mod a { pub mod b { pub use fune_store::write as w5; } pub use self::b as c; } fn f() { a::c::w5::commit(x, y); }",
        ] {
            assert!(violation(path, text).is_some(), "{text}");
        }
        for text in [
            "mod storage { mod inner { pub use other::write as w; } pub use self::inner::w as writer; } fn f() { storage::writer::commit(a, b); }",
            "mod a { pub mod b { pub use super::w2; } pub use other::write as w2; } fn f() { a::b::w2::commit(x, y); }",
        ] {
            assert!(violation(path, text).is_none(), "{text}");
        }
    }

    /// 別名の先の名前は、別名を定義したスコープで読む: 関数の中の `use std::io as write;` が、
    /// モジュール直下の `use write as w;` の `write` を隠さない（`w::commit` は `fune_store::write::commit`）。
    #[test]
    fn an_alias_target_is_read_in_the_scope_that_defines_the_alias() {
        let path = "crates/app/service/src/edit.rs";
        let text = "use fune_store::write; use write as w; fn f() { use std::io as write; w::commit(a, b); }";
        assert!(violation(path, text).is_some());
        // 関数の中で隠した名前そのものは、隠した先（`std::io`）で読む
        let shadowed =
            "use fune_store::write; fn f() { use std::io as write; write::commit(a, b); }";
        assert!(violation(path, shadowed).is_none());
    }

    /// 外部ファイルのモジュール（`pub mod write;`）の中の `commit` は、たどったモジュールの所属を残す:
    /// `storage::write::commit()` を `write::commit` と取り違えない。
    #[test]
    fn a_module_the_path_went_through_is_not_lost_when_nothing_resolves() {
        let path = "crates/app/service/src/edit.rs";
        let text = "mod storage { pub mod write; } fn f() { storage::write::commit(); }";
        assert!(violation(path, text).is_none());
        // 別名に当たるものは、これまでどおり検出する
        let aliased =
            "mod storage { pub use fune_store::write; } fn f() { storage::write::commit(a, b); }";
        assert!(violation(path, aliased).is_some());
    }
}
