//! 適用前の文が、名前の変更の列で適用後の文に変わりうるかの判定。
//!
//! 文を ID の区切りで片に切り、片ごとに「名前の変更でなりうる綴り」を求めて、適用後の文の頭から順に突き合わせる。
//! 片どうしの組み合わせを作らないので、手間は ID の出現の数に対して掛け算で増えない。

use std::collections::BTreeSet;

/// 名前の変更 1 つと、文の中の出現の替え方。`from` が空なら何も替えない（作成の Op）。
#[derive(Debug, Clone)]
pub(super) struct Step {
    pub(super) from: String,
    pub(super) to: String,
    pub(super) choice: Choice,
}

/// 名前の変更 1 つで、文の中の `from` の出現をどう替えるか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    /// 出現ごとに、替えても替えなくてもよい
    Free,
    /// 出現があれば、少なくとも 1 か所は替える
    Some,
    /// すべて替える
    All,
}

/// 見ている名前の変更（[`Choice::Some`] の 1 つ）で、`from` の出現がどうなったか。文全体では最大のものを採る。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Seen {
    /// 出現が無い
    Absent,
    /// 出現があり、替えていない
    Kept,
    /// 替えた
    Replaced,
}

/// 片 1 つがなりうる綴りと、見ている名前の変更での扱い。
type Forms = BTreeSet<(String, Seen)>;

/// 適用前の文と、名前の変更でなりうる範囲。
///
/// [`Choice::Some`] の制約は文全体にかかる。制約が複数あるときは 1 つずつ別々に確かめる（すべてを同時に満たす選び方を
/// 探すと、制約の数で組み合わせが増えるため）。同時には満たせない形を許すことがあるが、同じ綴りの改名が何重にも重なる
/// 計画に限られ、そのときも各制約と、片ごとの替え方は守られる。
#[derive(Debug)]
pub(super) struct Text {
    /// 確かめる制約ごとの、片の並び（制約が無ければ、制約を見ない 1 つだけ）
    checks: Vec<Vec<Forms>>,
}

impl Text {
    pub(super) fn new(text: &str, steps: &[Step]) -> Self {
        let pieces = pieces(text, steps.iter().map(|s| s.from.as_str()));
        let checks = watches(steps)
            .into_iter()
            .map(|watch| pieces.iter().map(|p| forms(p, steps, watch)).collect())
            .collect();
        Self { checks }
    }

    /// 名前の変更で `after` になりうるか。
    pub(super) fn becomes(&self, after: &str) -> bool {
        self.checks.iter().all(|pieces| {
            // 前から順に、`after` のどこまで合ったか（と、見ている名前の変更での扱い）を進める
            let mut reached = BTreeSet::from([(0, Seen::Absent)]);
            for forms in pieces {
                reached = reached
                    .iter()
                    .flat_map(|&(at, seen)| {
                        forms
                            .iter()
                            .filter(move |(form, _)| after[at..].starts_with(form.as_str()))
                            .map(move |(form, s)| (at + form.len(), seen.max(*s)))
                    })
                    .collect();
            }
            reached
                .iter()
                .any(|&(at, seen)| at == after.len() && seen != Seen::Kept)
        })
    }
}

/// `text` に `steps` を当てたどの形にも、`id` の出現が残るか。
pub(super) fn always_has(text: &str, steps: &[Step], id: &str) -> bool {
    // `id` が区切りを含む（カタログ品）とき、片に分かれて見落とさないように、`id` の出現も 1 つの片にする
    let ids = steps.iter().map(|s| s.from.as_str()).chain([id]);
    let pieces = pieces(text, ids);
    // `id` の無い形が（どの制約の下でも）作れるなら、残るとは限らない
    let avoidable = watches(steps).into_iter().all(|watch| {
        let mut reached = BTreeSet::from([Seen::Absent]);
        for piece in &pieces {
            let without: BTreeSet<Seen> = forms(piece, steps, watch)
                .into_iter()
                .filter(|(form, _)| !has_id(form, id))
                .map(|(_, seen)| seen)
                .collect();
            reached = reached
                .iter()
                .flat_map(|a| without.iter().map(move |b| *a.max(b)))
                .collect();
        }
        reached.iter().any(|&seen| seen != Seen::Kept)
    });
    !avoidable
}

/// `text` の中に、独立した ID `id` があるか。
pub(super) fn has_id(text: &str, id: &str) -> bool {
    !id_spans(text, id).is_empty()
}

/// 1 つずつ確かめる制約（[`Choice::Some`] の位置）。無ければ、制約を見ない 1 回だけ。
fn watches(steps: &[Step]) -> Vec<Option<usize>> {
    let some: Vec<_> = (0..steps.len())
        .filter(|&i| steps[i].choice == Choice::Some)
        .map(Some)
        .collect();
    if some.is_empty() { vec![None] } else { some }
}

/// 片 `piece` に `steps` を順に当てた綴りすべて。片の中では「全部替える・何も替えない」の 2 通りだけを選ぶ
/// （片は ID 1 つなので、中に同じ ID が 2 回以上あるのは `a/a` のようなカタログ品だけ）。
fn forms(piece: &str, steps: &[Step], watch: Option<usize>) -> Forms {
    let mut forms = Forms::from([(piece.to_owned(), Seen::Absent)]);
    for (i, step) in steps.iter().enumerate() {
        let mut next = Forms::new();
        for (form, seen) in forms {
            if !has_id(&form, &step.from) {
                next.insert((form, seen));
                continue;
            }
            let mark = |s| if watch == Some(i) { s } else { seen };
            next.insert((
                replace_id(&form, &step.from, &step.to),
                mark(Seen::Replaced),
            ));
            if step.choice != Choice::All {
                next.insert((form, mark(Seen::Kept)));
            }
        }
        forms = next;
    }
    forms
}

/// `text` を片に切る。つなぐと `text` に戻る。片は、ID に使う文字の続き・それ以外の文字の続き・`ids`（改名の `from` など）の
/// うち区切りを含むもの（カタログ品の `<カタログ>/<ID>`）の出現のどれか。
fn pieces<'a, 'i>(text: &'a str, ids: impl Iterator<Item = &'i str>) -> Vec<&'a str> {
    let mut compound: Vec<(usize, usize)> = ids
        .filter(|id| !id.chars().all(is_id_char))
        .flat_map(|id| id_spans(text, id))
        .collect();
    // 重なるときは、先に始まるもの、同じ位置なら長いものを採る
    compound.sort_by_key(|&(start, end)| (start, std::cmp::Reverse(end)));
    let mut out = Vec::new();
    let mut at = 0;
    for (start, end) in compound {
        if start < at {
            continue;
        }
        out.extend(runs(&text[at..start]));
        out.push(&text[start..end]);
        at = end;
    }
    out.extend(runs(&text[at..]));
    out
}

/// `text` を、ID に使う文字の続きと、それ以外の文字の続きに切る。
fn runs(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let end = rest
            .find(|c| is_id_char(c) != is_id_char(first))
            .unwrap_or(rest.len());
        out.push(&rest[..end]);
        rest = &rest[end..];
    }
    out
}

/// `text` の中の、ID として独立している `from` の位置（開始, 終了）。
fn id_spans(text: &str, from: &str) -> Vec<(usize, usize)> {
    if from.is_empty() {
        return Vec::new();
    }
    let mut spans = Vec::new();
    let mut pos = 0;
    while let Some(found) = text[pos..].find(from) {
        let start = pos + found;
        let end = start + from.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        if !before.is_some_and(is_id_char) && !after.is_some_and(is_id_char) {
            spans.push((start, end));
        }
        pos = end;
    }
    spans
}

/// ID に使う文字（英数字・`_`・`-`）。これに続く・先立つ文字の中には ID の一部を置き換えない。
fn is_id_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

/// `text` の中の、ID として独立している `from` を全部 `to` に替える（`RW` は `RW_X` の一部には当たらない）。
fn replace_id(text: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end) in id_spans(text, from) {
        out.push_str(&text[at..start]);
        out.push_str(to);
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(from: &str, to: &str, choice: Choice) -> Step {
        Step {
            from: from.into(),
            to: to.into(),
            choice,
        }
    }

    fn becomes(before: &str, steps: &[Step], after: &str) -> bool {
        Text::new(before, steps).becomes(after)
    }

    #[test]
    fn replaces_only_whole_ids() {
        assert_eq!(replace_id("RW_X.mass", "RW_X", "RW_Y"), "RW_Y.mass");
        assert_eq!(
            replace_id("part `RW` and RW_X", "RW", "W"),
            "part `W` and RW_X"
        );
        assert_eq!(replace_id("A A.b xA", "A", "B"), "B B.b xA");
        assert_eq!(replace_id("AA A", "A", "B"), "AA B");
        assert_eq!(replace_id("abc", "", "x"), "abc");
    }

    /// 出現がいくつあっても、替えた出現と替えない出現の混ざった文を認め、改名に無い違いは認めない。
    #[test]
    fn many_occurrences_are_matched_one_by_one() {
        let steps = [step("a", "x", Choice::Free), step("b", "y", Choice::Free)];
        let before = "a b ".repeat(40) + "end";
        let after = "x b a y ".repeat(20) + "end";
        assert!(becomes(&before, &steps, &before));
        assert!(becomes(&before, &steps, &after));
        assert!(!becomes(&before, &steps, &after.replacen('x', "y", 1)));
        assert!(!becomes(&before, &steps, &format!("{after}s")));
        assert!(!becomes(&before, &steps, &after[..after.len() - 1]));
    }

    /// カタログ品の `<カタログ>/<ID>` は 1 つの ID として替わり、連なる改名と、同じ綴りの部品の改名にも沿う。
    #[test]
    fn a_catalog_reference_is_one_id() {
        let steps = [
            step("local/a", "local/b", Choice::Free),
            step("a", "z", Choice::Free),
            step("local/b", "local/c", Choice::Free),
        ];
        let before = "`local/a` in local/ab of a";
        assert!(becomes(before, &steps, "`local/c` in local/ab of z"));
        assert!(becomes(before, &steps, "`local/b` in local/ab of a"));
        assert!(!becomes(before, &steps, "`local/c` in local/c of z"));
        assert!(!becomes(before, &steps, "`local/a` in local/ab of c"));
    }

    #[test]
    fn an_id_that_every_form_keeps_is_found() {
        let free = [step("A", "B", Choice::Free)];
        assert!(always_has("A.mount", &[], "A"));
        // 区切りを含むカタログ品の ID も見落とさない
        assert!(always_has("local/a.mass", &[], "local/a"));
        assert!(!always_has("local/ab.mass", &[], "local/a"));
        assert!(!always_has("A.mount", &free, "A"));
        assert!(!always_has("A.mount", &free, "B"));
        // 少なくとも 1 か所は替わるので、`B` の無い形は無い
        assert!(always_has("A.A", &[step("A", "B", Choice::Some)], "B"));
        assert!(!always_has("A.A", &[step("A", "B", Choice::Some)], "A"));
    }

    /// 文字列を数え上げる素朴な実装。突き合わせの結果の答え合わせに使う。
    fn enumerate(words: &[&str], steps: &[Step]) -> BTreeSet<Vec<String>> {
        let start: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
        let mut all = BTreeSet::from([start]);
        for s in steps {
            let mut next = BTreeSet::new();
            for text in all {
                let hits: Vec<_> = (0..text.len()).filter(|&j| text[j] == s.from).collect();
                for mask in 0..1usize << hits.len() {
                    let full = (1usize << hits.len()) - 1;
                    let allowed = match s.choice {
                        Choice::Free => true,
                        Choice::Some => hits.is_empty() || mask != 0,
                        Choice::All => mask == full,
                    };
                    if !allowed {
                        continue;
                    }
                    let mut t = text.clone();
                    for (bit, &j) in hits.iter().enumerate() {
                        if mask >> bit & 1 == 1 {
                            t[j].clone_from(&s.to);
                        }
                    }
                    next.insert(t);
                }
            }
            all = next;
        }
        all
    }

    /// 短い文と 2 段の改名のすべての組で、数え上げた形と判定が一致する。`Choice::Some` が 2 つあるときは 1 つずつ確かめるので、
    /// 数え上げた形を必ず含む（拒みすぎない）ことだけを確かめる。
    #[test]
    fn agrees_with_enumerating_every_form() {
        let ids = ["A", "B", "C"];
        let choices = [Choice::Free, Choice::Some, Choice::All];
        let triples: Vec<[&str; 3]> = (0..27)
            .map(|n| [ids[n / 9], ids[n / 3 % 3], ids[n % 3]])
            .collect();
        let steps: Vec<Step> = (0..27)
            .map(|n| step(ids[n / 9], ids[n / 3 % 3], choices[n % 3]))
            .filter(|s| s.from != s.to)
            .collect();
        for first in &steps {
            for second in &steps {
                let plan = [first.clone(), second.clone()];
                let exact = !plan.iter().all(|s| s.choice == Choice::Some);
                for before in &triples {
                    let expected = enumerate(before, &plan);
                    let text = Text::new(&before.join(" "), &plan);
                    for after in &triples {
                        let owned: Vec<String> = after.iter().map(|w| (*w).to_owned()).collect();
                        let (got, want) =
                            (text.becomes(&after.join(" ")), expected.contains(&owned));
                        assert!(
                            got == want || (got && !exact),
                            "{before:?} -> {after:?} through {plan:?}: {got}"
                        );
                    }
                    for id in ids {
                        let got = always_has(&before.join(" "), &plan, id);
                        let want = expected.iter().all(|t| t.iter().any(|w| w == id));
                        assert!(
                            got == want || (want && !exact),
                            "{id} in {before:?} through {plan:?}: {got}"
                        );
                    }
                }
            }
        }
    }
}
