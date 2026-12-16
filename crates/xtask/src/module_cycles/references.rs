//! Rust paths in imports, expressions, types and macro tokens.
use super::Module;
use crate::scan::{is_test_item, use_paths, visit_token_paths};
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
    fn macro_callee_is_a_module_reference() {
        assert!(references("fn f() { crate::b::m!(); }").contains(&vec![
            "crate".into(),
            "b".into(),
            "m".into(),
        ]));
    }
}
