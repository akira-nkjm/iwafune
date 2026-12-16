//! Rust paths in imports, expressions, types and macro tokens.
use super::Module;
use crate::scan::{
    is_test, is_test_impl_item, is_test_item, is_test_trait_item, use_paths, visit_token_paths,
};
use syn::Item;
use syn::visit::{self, Visit};
pub(super) fn absolute(module: &[String], path: &[String], local: bool) -> Option<Module> {
    let (head, tail) = path.split_first()?;
    match head.as_str() {
        "crate" => Some(tail.to_vec()),
        "self" => {
            let mut p = module.to_vec();
            p.extend_from_slice(tail);
            Some(p)
        }
        "super" => {
            let mut p = module.to_vec();
            p.pop();
            absolute(&p, tail, true)
        }
        _ if local => {
            let mut p = module.to_vec();
            p.extend_from_slice(path);
            Some(p)
        }
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct References {
    pub(super) paths: Vec<Module>,
}
impl<'ast> Visit<'ast> for References {
    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {} // Includes doc comments.
    fn visit_item_use(&mut self, u: &'ast syn::ItemUse) {
        let mut paths = Vec::new();
        use_paths(&u.tree, Vec::new(), &mut paths);
        self.paths.extend(paths.into_iter().map(|(p, _)| p));
    }
    fn visit_item(&mut self, item: &'ast Item) {
        if is_test_item(item) {
            return;
        }
        visit::visit_item(self, item);
    }
    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        if !is_test(&arm.attrs) {
            visit::visit_arm(self, arm);
        }
    }
    fn visit_local(&mut self, local: &'ast syn::Local) {
        if !is_test(&local.attrs) {
            visit::visit_local(self, local);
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
    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        self.visit_path(&m.path);
        visit_token_paths(m.tokens.clone(), &mut |path| {
            if matches!(path[0].as_str(), "crate" | "super") {
                self.paths.push(path);
            }
        });
    }
    fn visit_path(&mut self, p: &'ast syn::Path) {
        self.paths
            .push(p.segments.iter().map(|s| s.ident.to_string()).collect());
        visit::visit_path(self, p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn references(source: &str) -> Vec<Module> {
        let mut visitor = References::default();
        visitor.visit_file(&syn::parse_file(source).unwrap());
        visitor.paths
    }

    #[test]
    fn cfg_test_excludes_non_function_items() {
        for text in [
            "#[cfg(test)] impl crate::b::Trait for A {}",
            "#[cfg(test)] use crate::b::B;",
            "#[cfg(test)] const X: usize = crate::b::N;",
        ] {
            assert!(references(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn cfg_test_arms_and_members_are_excluded() {
        for text in [
            "fn f() { match n { #[cfg(test)] 0 => crate::b::m!(), _ => {} } }",
            "impl A { #[cfg(test)] fn t() { crate::b::f(); } }",
            "trait T { #[cfg(test)] fn t() { crate::b::f(); } }",
        ] {
            assert!(
                !references(text)
                    .iter()
                    .any(|p| p.contains(&"b".to_string())),
                "{text}"
            );
        }
        let kept = "impl A { fn t() { crate::b::f(); } }\nfn g() { match n { 0 => crate::b::m!(), _ => {} } }";
        let found = references(kept);
        assert!(found.contains(&vec!["crate".into(), "b".into(), "f".into()]));
        assert!(found.contains(&vec!["crate".into(), "b".into(), "m".into()]));
    }

    #[test]
    fn cfg_test_local_statements_are_excluded() {
        assert!(
            !references("fn f() { #[cfg(test)] let _ = crate::b::m!(); }")
                .iter()
                .any(|p| p.contains(&"b".to_string()))
        );
        assert!(
            references("fn f() { let _ = crate::b::m!(); }").contains(&vec![
                "crate".into(),
                "b".into(),
                "m".into()
            ])
        );
    }

    #[test]
    fn macro_callee_is_a_module_reference() {
        assert!(references("fn f() { crate::b::m!(); }").contains(&vec![
            "crate".into(),
            "b".into(),
            "m".into(),
        ]));
    }
}
