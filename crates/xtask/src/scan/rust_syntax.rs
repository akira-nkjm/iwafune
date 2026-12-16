//! Rust の属性、match のアーム、use の構造を読む。

use std::ops::Range;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Item, UseTree};

/// `#[cfg(test)]` が直接付いているか。
pub(crate) fn is_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("cfg")
            && a.parse_args::<syn::Path>()
                .is_ok_and(|p| p.is_ident("test"))
    })
}

/// テスト専用の Rust 項目か。
pub(crate) fn is_test_item(item: &Item) -> bool {
    let attrs = match item {
        Item::Const(item) => &item.attrs,
        Item::Enum(item) => &item.attrs,
        Item::ExternCrate(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::ForeignMod(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Macro(item) => &item.attrs,
        Item::Mod(item) => &item.attrs,
        Item::Static(item) => &item.attrs,
        Item::Struct(item) => &item.attrs,
        Item::Trait(item) => &item.attrs,
        Item::TraitAlias(item) => &item.attrs,
        Item::Type(item) => &item.attrs,
        Item::Union(item) => &item.attrs,
        Item::Use(item) => &item.attrs,
        _ => return false,
    };
    is_test(attrs)
}

/// テスト専用の impl の項目（メソッド・定数・型）か。
pub(crate) fn is_test_impl_item(item: &syn::ImplItem) -> bool {
    match item {
        syn::ImplItem::Const(item) => is_test(&item.attrs),
        syn::ImplItem::Fn(item) => is_test(&item.attrs),
        syn::ImplItem::Type(item) => is_test(&item.attrs),
        syn::ImplItem::Macro(item) => is_test(&item.attrs),
        _ => false,
    }
}

/// テスト専用の trait の項目（メソッド・定数・型）か。
pub(crate) fn is_test_trait_item(item: &syn::TraitItem) -> bool {
    match item {
        syn::TraitItem::Const(item) => is_test(&item.attrs),
        syn::TraitItem::Fn(item) => is_test(&item.attrs),
        syn::TraitItem::Type(item) => is_test(&item.attrs),
        syn::TraitItem::Macro(item) => is_test(&item.attrs),
        _ => false,
    }
}

/// use の木を、対象のパスとその名前の組に展開する。
pub(crate) fn use_paths(
    tree: &UseTree,
    mut prefix: Vec<String>,
    out: &mut Vec<(Vec<String>, String)>,
) {
    match tree {
        UseTree::Path(p) => {
            prefix.push(p.ident.to_string());
            use_paths(&p.tree, prefix, out);
        }
        UseTree::Name(n) => {
            let name = if n.ident == "self" {
                prefix
                    .last()
                    .cloned()
                    .unwrap_or_else(|| n.ident.to_string())
            } else {
                let name = n.ident.to_string();
                prefix.push(name.clone());
                name
            };
            out.push((prefix, name));
        }
        UseTree::Rename(n) => {
            if n.ident != "self" {
                prefix.push(n.ident.to_string());
            }
            out.push((prefix, n.rename.to_string()));
        }
        UseTree::Glob(_) => out.push((prefix, "*".into())),
        UseTree::Group(g) => {
            for t in &g.items {
                use_paths(t, prefix.clone(), out);
            }
        }
    }
}

/// テスト用アームを同じバイト長の空白で隠す。構文として読めない断片は呼び出し側で扱う。
pub(super) fn strip_test_arms(text: &str) -> Option<String> {
    if !text.contains("cfg") || !text.contains("match") {
        return None;
    }
    let file = syn::parse_file(text).ok()?;
    // syn は解析の前に BOM と shebang の行を取り除く。範囲はその後の文字列が基準なので、元の文字列の位置へ戻す。
    let bom = if text.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let prefix = bom + file.shebang.as_ref().map_or(0, String::len);
    let mut arms = TestArms::default();
    arms.visit_file(&file);
    if arms.ranges.is_empty() {
        return None;
    }
    let mut bytes = text.as_bytes().to_vec();
    for range in arms.ranges {
        for byte in &mut bytes[range.start + prefix..range.end + prefix] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8(bytes).ok()
}

#[derive(Default)]
struct TestArms {
    ranges: Vec<Range<usize>>,
}

impl<'ast> Visit<'ast> for TestArms {
    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        if is_test(&arm.attrs) {
            self.ranges.push(arm.span().byte_range());
        } else {
            visit::visit_arm(self, arm);
        }
    }
}

/// マクロのトークンに現れる修飾パスを読む。リテラルには入らない。
pub(crate) fn visit_token_paths(
    tokens: proc_macro2::TokenStream,
    visit: &mut impl FnMut(Vec<String>),
) {
    use proc_macro2::TokenTree::{Group, Ident, Punct};
    let tokens: Vec<_> = tokens.into_iter().collect();
    let mut rest = tokens.as_slice();
    while let Some((token, tail)) = rest.split_first() {
        rest = tail;
        match token {
            Group(group) => visit_token_paths(group.stream(), visit),
            Ident(head) => {
                let mut path = vec![head.to_string()];
                while let [Punct(a), Punct(b), Ident(segment), tail @ ..] = rest {
                    if a.as_char() != ':' || b.as_char() != ':' {
                        break;
                    }
                    path.push(segment.to_string());
                    rest = tail;
                }
                if path.len() > 1 {
                    visit(path);
                }
            }
            _ => {}
        }
    }
}
