//! 名前の変更の Op を、適用前の診断に写す。**名前の変更の Op の種類を並べるのはここだけ**（`rename_of`）。
//!
//! 適用前後の診断を比べて新しい error を拒む（`plan::new_errors`）とき、名前を変えたエンティティに元から error があると、
//! 診断の対象と文の中の ID が新しい名前になるので、同じ error が「新しく増えた」ように見えて名前の変更が拒まれる。
//! そこで適用前の診断の ID を、名前の変更の Op の列に沿って新しい名前に替えてから比べる。

use crate::op::Op;
use fune_model::{Design, Diagnostic};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use ts_rs::TS;

/// 名前の変更の結果。`to` はサーバーが確定した ID（カタログ品はカタログ名を補った `<カタログ>/<ID>`）。
/// GUI は打った文字列ではなくこれで、変更後の対象を選び直す。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RenamedId {
    pub from: String,
    pub to: String,
}

/// 名前の変更の Op の結果の ID（`design` は Op を適用する前の設計。カタログ名を補う元）。名前の変更でなければ `None`。
pub(super) fn settled(design: &Design, op: &Op) -> Option<RenamedId> {
    let (from, to) = rename_of(op)?;
    let id = |text: &str| match op {
        Op::RenameCatalogItem { .. } => design
            .qualify_catalog_ref(text)
            .map_or_else(|| text.to_owned(), |r| r.to_string()),
        _ => text.to_owned(),
    };
    Some(RenamedId {
        from: id(from),
        to: id(to),
    })
}

/// 名前の変更の Op なら、`(変更前, 変更後)`。
pub(super) fn rename_of(op: &Op) -> Option<(&str, &str)> {
    match op {
        Op::RenamePart { id, to }
        | Op::RenameGroup { id, to }
        | Op::RenameAttribute { id, to }
        | Op::RenameKind { id, to }
        | Op::RenameMode { id, to }
        | Op::RenameGroundStation { id, to }
        | Op::RenamePhase { id, to }
        | Op::RenameConfiguration { id, to }
        | Op::RenameNet { id, to }
        | Op::RenameHarness { id, to }
        | Op::RenameCase { id, to }
        | Op::RenameSource { id, to }
        | Op::RenameManeuver { id, to }
        | Op::RenameCommLink { id, to } => Some((id, to)),
        Op::RenameCatalogItem { from, to } => Some((from, to)),
        _ => None,
    }
}

/// 診断の比較に使う印（コード・対象の表示用のパス・文）。
pub(super) type Key = (String, Option<String>, String);

/// 診断の印。
pub(super) fn key(d: &Diagnostic) -> Key {
    (d.code.clone(), d.path(), d.message.clone())
}

/// 名前の変更の Op の列を `(変更前, 変更後)` の列にする（診断の比較用）。カタログ品の名前は、Op がカタログ名を省いた形
/// （古い Op）でも、診断に出る `<カタログ>/<ID>` に揃える（Op の解釈と同じ `qualify_catalog_ref`）。
pub(super) fn renames_of(design: &Design, ops: &[Op]) -> Vec<(String, String)> {
    let qualified = |text: &str| {
        design
            .qualify_catalog_ref(text)
            .map_or_else(|| text.to_owned(), |r| r.to_string())
    };
    ops.iter()
        .filter_map(|op| {
            let (from, to) = rename_of(op)?;
            Some(match op {
                Op::RenameCatalogItem { .. } => (qualified(from), qualified(to)),
                _ => (from.to_owned(), to.to_owned()),
            })
        })
        .collect()
}

/// 変えた名前が同じ文字列の別の種類の ID（部品 `BUS` とモード `BUS` など）にも当たりうる上限（出現の数）。
/// これを超えるときは「全部替える」と「何も替えない」の 2 通りだけ数える。
const MAX_OCCURRENCES: usize = 8;
/// 比べる印の数の上限（超えたら、全部替えた印だけにする）。
const MAX_VARIANTS: usize = 4096;

/// 適用前の診断の印として許す形。名前の変更 `renames`（Op の順）の ID を、出現ごとに「替える・替えない」の組み合わせで作る。
/// 診断の文は ID の種類を持たないので、同じ文字列の別の種類の ID（名前を変えていないモードなど）を取り違えて、
/// 有効な名前の変更を拒まないため。許す形を増やす分だけ、増えた error を見逃す側に寄るが、同じ文の error は元から
/// あったものと同じ内容なので、見逃しは起きにくい。
pub(super) fn through_renames(d: &Diagnostic, renames: &[(String, String)]) -> Vec<Key> {
    let (code, path, message) = key(d);
    let paths: Vec<Option<String>> = match path {
        Some(p) => variants(&p, renames).into_iter().map(Some).collect(),
        None => vec![None],
    };
    let messages = variants(&message, renames);
    let mut out = Vec::new();
    for p in &paths {
        for m in &messages {
            out.push((code.clone(), p.clone(), m.clone()));
        }
    }
    out
}

/// `text` の名前の変更ごとの、替える出現の選び方すべて（上限を超えたら全部替えるものと元のもの）。
fn variants(text: &str, renames: &[(String, String)]) -> Vec<String> {
    let mut all: BTreeSet<String> = BTreeSet::from([text.to_owned()]);
    for (i, (from, to)) in renames.iter().enumerate() {
        // 後の改名が `from` を新しい名前に使うと、変えない形は同じ種類の別のエンティティ（元の名前を引き継いだもの）の error と
        // 区別できない。そのときは全部替えた形だけにする（有効な計画を拒む側に倒す）
        let reused = renames[i + 1..].iter().any(|(_, later)| later == from);
        let mut next = BTreeSet::new();
        for t in &all {
            if reused {
                next.insert(replace_id(t, from, to));
            } else {
                next.extend(replace_some(t, from, to));
            }
        }
        if next.len() > MAX_VARIANTS {
            // 組み合わせが多すぎるときは、全部替えた形だけにして打ち切る
            return vec![
                renames
                    .iter()
                    .fold(text.to_owned(), |t, (f, to)| replace_id(&t, f, to)),
            ];
        }
        all = next;
    }
    all.into_iter().collect()
}

/// `text` の中の独立した `from` の出現のうち、選んだものだけを `to` に替えた文字列すべて（選ばない形を含む）。
fn replace_some(text: &str, from: &str, to: &str) -> Vec<String> {
    let spans = id_spans(text, from);
    if spans.is_empty() {
        return vec![text.to_owned()];
    }
    if spans.len() > MAX_OCCURRENCES {
        return vec![text.to_owned(), replace_id(text, from, to)];
    }
    (0..1usize << spans.len())
        .map(|mask| {
            let mut out = String::with_capacity(text.len());
            let mut at = 0;
            for (i, &(start, end)) in spans.iter().enumerate() {
                out.push_str(&text[at..start]);
                out.push_str(if mask >> i & 1 == 1 {
                    to
                } else {
                    &text[start..end]
                });
                at = end;
            }
            out.push_str(&text[at..]);
            out
        })
        .collect()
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

    /// 部品 `BUS` を改名するとき、名前を変えていないモード `BUS` の error の文は、そのままの形も許される。
    #[test]
    fn a_same_named_entity_of_another_kind_keeps_its_text() {
        let d = Diagnostic::error("mode.empty", "mode `BUS` has no states");
        let renames = [("BUS".to_owned(), "BUS2".to_owned())];
        let keys = through_renames(&d, &renames);
        assert!(keys.contains(&key(&d)), "{keys:?}");
        // 部品の側の改名に追従した形も許される
        assert!(keys.iter().any(|k| k.2 == "mode `BUS2` has no states"));
        // 無関係な文は許さない
        assert!(!keys.iter().any(|k| k.2 == "mode `BUS3` has no states"));
    }

    /// カタログ名を省いた古い形の Op でも、診断に出る `<カタログ>/<ID>` の形に揃う。
    #[test]
    fn a_catalog_rename_is_qualified_like_the_op() {
        let snap = fune_store::load(
            &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"),
        )
        .unwrap();
        let ops = [Op::RenameCatalogItem {
            from: "fss_60".into(),
            to: "fss_61".into(),
        }];
        assert_eq!(
            renames_of(&snap.design, &ops),
            [("local/fss_60".to_owned(), "local/fss_61".to_owned())]
        );
        let full = [Op::RenameCatalogItem {
            from: "local/fss_60".into(),
            to: "local/fss_61".into(),
        }];
        assert_eq!(
            renames_of(&snap.design, &full),
            renames_of(&snap.design, &ops)
        );
    }

    /// 名前の変更の Op はどれも `rename_of` が拾う（Op の名前が `Rename` で始まるものを 1 つずつ作って確かめる）。
    #[test]
    fn every_rename_op_is_mapped() {
        let pair = |id: &str, to: &str| (id.to_owned(), to.to_owned());
        let (id, to) = pair("a", "b");
        let ops = [
            Op::RenamePart {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameGroup {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameAttribute {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameKind {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameMode {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameGroundStation {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenamePhase {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameConfiguration {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameNet {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameHarness {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameCase {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameSource {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameManeuver {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameCommLink {
                id: id.clone(),
                to: to.clone(),
            },
            Op::RenameCatalogItem { from: id, to },
        ];
        for op in &ops {
            assert_eq!(rename_of(op), Some(("a", "b")), "{op:?}");
        }
        // Op の定義に `Rename*` が増えたら、この数と `rename_of` の両方を直す
        let source = include_str!("../op.rs");
        let declared = source
            .lines()
            .filter(|l| l.starts_with("    Rename"))
            .count();
        assert_eq!(declared, ops.len());
    }

    #[test]
    fn rename_ops_give_their_pair() {
        let op = Op::RenameCatalogItem {
            from: "local/a".into(),
            to: "local/b".into(),
        };
        assert_eq!(rename_of(&op), Some(("local/a", "local/b")));
        assert_eq!(rename_of(&Op::RemovePart { id: "x".into() }), None);
    }
}
