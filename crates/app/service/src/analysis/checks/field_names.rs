//! 解析の出力の型のどこに判定があっても `collect_checks` が集めることを、型の側から確かめる。
//! `collect_checks` は欄の名前で JSON をたどるので、ほかの名前の欄や `series` の中に判定を入れると、エラーにもならずに
//! 集計から漏れる。デモに出てこない欄（`None` や空の配列）も見られるように、値ではなく TS の型の宣言を調べる。

use super::{MTQ_FIELD_GAP, SPAN_FALLBACK};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::{Config, Dependency, TS, TypeVisitor};

/// `collect_checks` が判定にする型と、それを入れる欄の名前。
const COLLECTED: [(&str, &str); 3] = [
    ("Check", "checks"),
    ("SpanFallback", SPAN_FALLBACK),
    ("MtqFieldGap", MTQ_FIELD_GAP),
];

/// 集めなくてよい欄（型、欄）。足すときは、判定が見落とされない理由を書く。
const NOT_COLLECTED: [(&str, &str); 2] = [
    // 解析の入力。解析が出力の `checks` の先頭に写す
    ("DataThroughputInput", "generated_checks"),
    // モード別の内訳。必要量が最大の運用の判定が出力の `checks` に入る
    ("SizingOutput", "mode_checks"),
];

/// 型の名前 → TS の宣言。
struct Declarations<'a> {
    cfg: &'a Config,
    found: BTreeMap<String, String>,
}

impl TypeVisitor for Declarations<'_> {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        if let Some(dep) = Dependency::from_ty::<T>(self.cfg) {
            if self.found.contains_key(&dep.ts_name) {
                // 総称型は宣言を共有しても、型引数が違うことがある
                T::visit_generics(self);
                return;
            }
            self.found.insert(dep.ts_name, T::decl(self.cfg));
            T::visit_dependencies(self);
        }
        T::visit_generics(self);
    }
}

/// 宣言の中で使われている型の名前と、それを囲む欄の名前（外側から順。添字 `[key in string]` は数えない）。
fn uses(decl: &str) -> Vec<(Vec<String>, String)> {
    let mut rest = decl.split_once('=').expect("a type declaration").1;
    let mut keys: Vec<Option<String>> = Vec::new();
    let mut out = Vec::new();
    while let Some(c) = rest.chars().next() {
        if let Some(comment) = rest.strip_prefix("/*") {
            rest = comment.split_once("*/").expect("a closed comment").1;
            continue;
        }
        let quoted = c == '"';
        if !(quoted || c.is_alphanumeric() || c == '_') {
            match c {
                '{' => keys.push(None),
                '}' => drop(keys.pop()),
                _ => {}
            }
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let word;
        (word, rest) = if quoted {
            rest[1..].split_once('"').expect("a closed string")
        } else {
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            rest.split_at(end)
        };
        let next = rest.trim_start();
        if next.strip_prefix('?').unwrap_or(next).starts_with(':') {
            *keys.last_mut().expect("a field is inside braces") = Some(word.to_owned());
        } else if !quoted {
            out.push((keys.iter().flatten().cloned().collect(), word.to_owned()));
        }
    }
    out
}

/// 判定の型を、`collect_checks` が見ない場所で使っている欄（型、欄）。
fn missed(declarations: &BTreeMap<String, String>) -> BTreeSet<(String, String)> {
    let uses: BTreeMap<&str, _> = declarations
        .iter()
        .map(|(name, decl)| (name.as_str(), uses(decl)))
        .collect();
    let mut missed = BTreeSet::new();
    let mut in_series = Vec::new();
    for (owner, used) in &uses {
        for (path, ty) in used {
            let field = path.last().map_or("", String::as_str);
            if COLLECTED.iter().any(|(t, f)| t == ty && *f != field) {
                missed.insert(((*owner).to_owned(), field.to_owned()));
            }
            if path.iter().any(|f| f == "series") {
                in_series.push((*owner, ty.as_str()));
            }
        }
    }
    // `series` の中は、その先の型まで判定が無いこと
    let mut seen = BTreeSet::new();
    while let Some((owner, ty)) = in_series.pop() {
        if COLLECTED.iter().any(|(t, _)| *t == ty) {
            missed.insert((owner.to_owned(), "series".to_owned()));
        }
        if seen.insert((owner, ty)) {
            let inner = uses.get(ty).into_iter().flatten();
            in_series.extend(inner.map(|(_, t)| (owner, t.as_str())));
        }
    }
    missed
}

#[test]
fn every_check_in_an_output_type_is_in_a_collected_field() {
    let cfg = Config::new();
    let mut types = Declarations {
        cfg: &cfg,
        found: BTreeMap::new(),
    };
    fune_projection::dispatch::visit_ts(&mut types);
    for (ty, _) in COLLECTED {
        assert!(types.found.contains_key(ty), "no output has a {ty}");
    }
    let expected: BTreeSet<_> = NOT_COLLECTED
        .iter()
        .map(|(ty, field)| ((*ty).to_owned(), (*field).to_owned()))
        .collect();
    assert_eq!(
        missed(&types.found),
        expected,
        "collect_checks does not see these fields: rename them, collect them, or list them in NOT_COLLECTED with the reason"
    );
}

#[test]
fn a_check_in_another_field_or_in_series_is_reported() {
    let declarations = [
        ("Check", r#"type Check = { key: string, };"#),
        (
            "Good",
            r#"type Good = { "kind": "a", /** other: Check */ checks: Array<Check>, span_fallback?: SpanFallback | null, };"#,
        ),
        ("Renamed", "type Renamed = { verdicts: Array<Check>, checks: Array<Check>, };"),
        (
            "PerMode",
            "type PerMode = { by_mode: { [key in string]: Array<Check> }, };",
        ),
        ("Bare", "type Bare = Array<Check>;"),
        ("Plot", "type Plot = { series: Line, };"),
        ("Line", "type Line = { checks: Array<Check>, };"),
    ]
    .map(|(name, decl)| (name.to_owned(), decl.to_owned()));
    let found = missed(&declarations.into());
    let found: Vec<_> = found
        .iter()
        .map(|(t, f)| (t.as_str(), f.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("Bare", ""),
            ("PerMode", "by_mode"),
            ("Plot", "series"),
            ("Renamed", "verdicts"),
        ]
    );
}
