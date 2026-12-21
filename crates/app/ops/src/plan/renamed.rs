//! 名前の変更の Op を、適用前の診断に写す。**名前の変更の Op の種類を並べるのはここだけ**（`rename_of`）。
//!
//! 適用前後の診断を比べて新しい error を拒む（`plan::new_errors`）とき、名前を変えたエンティティに元から error があると、
//! 診断の対象と文の中の ID が新しい名前になるので、同じ error が「新しく増えた」ように見えて名前の変更が拒まれる。
//! そこで適用前の診断の ID を、名前の変更の Op の列に沿って新しい名前に替えてから比べる。

use crate::op::Op;
use fune_model::path::ParamPath;
use fune_model::{Design, Diagnostic, Target};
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
    rename_parts(op).map(|(from, to, _)| (from, to))
}

/// 名前の変更の Op なら、`(変更前, 変更後, 変えるエンティティの種類)`。**名前の変更の Op の種類を並べるのはここだけ**。
/// 種類は [`target_ids`] の種類と同じ語（診断が指すエンティティと、改名するエンティティを取り違えないため）。
fn rename_parts(op: &Op) -> Option<(&str, &str, &'static str)> {
    match op {
        Op::RenamePart { id, to } => Some((id, to, "part")),
        Op::RenameGroup { id, to } => Some((id, to, "group")),
        Op::RenameAttribute { id, to } => Some((id, to, "attribute")),
        Op::RenameKind { id, to } => Some((id, to, "kind")),
        Op::RenameMode { id, to } => Some((id, to, "mode")),
        Op::RenameGroundStation { id, to } => Some((id, to, "ground_station")),
        Op::RenamePhase { id, to } => Some((id, to, "phase")),
        Op::RenameConfiguration { id, to } => Some((id, to, "configuration")),
        Op::RenameNet { id, to } => Some((id, to, "net")),
        Op::RenameHarness { id, to } => Some((id, to, "harness")),
        Op::RenameCase { id, to } => Some((id, to, "case")),
        Op::RenameSource { id, to } => Some((id, to, "source")),
        Op::RenameManeuver { id, to } => Some((id, to, "maneuver")),
        Op::RenameCommLink { id, to } => Some((id, to, "comm_link")),
        Op::RenameCatalogItem { from, to } => Some((from, to, "catalog")),
        _ => None,
    }
}

/// 新しいエンティティを作る Op なら、`(作る ID, 種類)`。種類は [`rename_parts`] の種類と同じ語。改名で空いた旧名を作成が
/// 再利用すると、旧名の診断の候補が新しいエンティティの同じ診断を隠すので、改名と同じ列に並べて旧名の再利用を数える。
fn created_parts(op: &Op) -> Option<(&str, &'static str)> {
    match op {
        Op::CreatePart { id, .. } => Some((id, "part")),
        Op::CreateAttribute { def } => Some((def.id.as_str(), "attribute")),
        Op::CreateKind { def } => Some((def.id.as_str(), "kind")),
        Op::CreateMode { id, .. } => Some((id, "mode")),
        Op::CreateGroundStation { id, .. } => Some((id, "ground_station")),
        Op::CreateNet { net } => Some((net.id.as_str(), "net")),
        Op::CreateManeuver { maneuver } => Some((maneuver.id.as_str(), "maneuver")),
        Op::CreatePhase { phase } => Some((phase.id.as_str(), "phase")),
        Op::CreateConfiguration { id, .. } => Some((id, "configuration")),
        Op::CreateCommLink { id, .. } => Some((id, "comm_link")),
        Op::CreateCatalogItem { id, .. } => Some((id, "catalog")),
        _ => None,
    }
}

/// 形態の `pose.<部品>` の接頭辞。
const POSE_PREFIX: &str = "pose.";

/// 形態の診断のフィールドが `pose.<部品>` か。
fn is_pose_field(field: &str) -> bool {
    field.len() > POSE_PREFIX.len() && field.starts_with(POSE_PREFIX)
}

/// 診断の対象が持つ、型付きのエンティティの ID の場所（種類と ID。パスに出る順）。種類は [`rename_parts`] の種類と同じ語。
/// 対象が構造で持たない（種類を決められない）ものは `None`（その診断では、種類を区別せずに写す）。
/// 取付点名・状態名・フィールド名は、型付きの ID ではないので含めない（形態の `pose.<部品>` の部品 ID だけは含める）。
fn slots_mut(target: &mut Target) -> Option<Vec<(&'static str, &mut String)>> {
    let slots = match target {
        Target::Part { id } => vec![("part", id)],
        Target::Param(ParamPath::Attr { part, attr, .. }) => {
            vec![("part", part), ("attribute", attr)]
        }
        Target::Param(ParamPath::Field { part, .. }) => vec![("part", part)],
        Target::Port(port) => vec![("part", &mut port.part)],
        Target::Mount { part } | Target::Pose { part, .. } => vec![("part", part)],
        Target::Group { id } => vec![("group", id)],
        Target::Mode { id, part } => {
            let mut v = vec![("mode", id)];
            v.extend(part.as_mut().map(|p| ("part", p)));
            v
        }
        Target::Net { id, .. } => vec![("net", id)],
        Target::Harness { id, .. } => vec![("harness", id)],
        Target::Case { id, .. } => vec![("case", id)],
        Target::Maneuver { id, .. } => vec![("maneuver", id)],
        Target::Phase { id, .. } => vec![("phase", id)],
        Target::Configuration { id, field } => {
            let mut v = vec![("configuration", id)];
            // `pose.<部品>` の部品 ID は型付きの ID。接頭辞を外して部品 ID だけを場所にする（戻すのは [`render`]）
            if let Some(f) = field.as_mut().filter(|f| is_pose_field(f)) {
                f.drain(..POSE_PREFIX.len());
                v.push(("part", f));
            }
            v
        }
        Target::Source { id } => vec![("source", id)],
        Target::KindDef { id } => vec![("kind", id)],
        Target::AttributeDef { id } => vec![("attribute", id)],
        _ => return None,
    };
    Some(slots)
}

/// 診断の対象が指すエンティティ（種類と ID）。[`slots_mut`] を所有する値で取り出す。
fn target_ids(target: &Target) -> Option<Vec<(&'static str, String)>> {
    let mut t = target.clone();
    let slots = slots_mut(&mut t)?;
    Some(slots.into_iter().map(|(k, id)| (k, id.clone())).collect())
}

/// 対象 `target` の型付きの ID を `ids`（[`target_ids`] と同じ順）に替えたもののパス（`Target` の `Display`）。
/// 取付点名・状態名・フィールド名など型付きでない部分は元のまま。
fn render(target: &Target, ids: &[String]) -> String {
    let mut t = target.clone();
    if let Some(slots) = slots_mut(&mut t) {
        for ((_, slot), id) in slots.into_iter().zip(ids) {
            slot.clone_from(id);
        }
        // [`slots_mut`] が外した `pose.` を戻す
        if let (
            Target::Configuration { field: Some(f), .. },
            Target::Configuration {
                field: Some(orig), ..
            },
        ) = (&mut t, target)
            && is_pose_field(orig)
        {
            f.insert_str(0, POSE_PREFIX);
        }
    }
    t.to_string()
}

/// 診断の比較に使う印（コード・対象の表示用のパス・文）。
pub(super) type Key = (String, Option<String>, String);

/// 診断の印。
pub(super) fn key(d: &Diagnostic) -> Key {
    (d.code.clone(), d.path(), d.message.clone())
}

/// 名前の変更 1 つ（変更前・変更後の ID と、変えるエンティティの種類）。作成の Op は `from` が空の `Rename`
/// （[`Rename::created`]）で並べる。何も替えず、後の改名の判定（旧名の再利用）にだけ数える。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Rename {
    from: String,
    to: String,
    kind: &'static str,
}

impl Rename {
    pub(super) fn new(from: impl Into<String>, to: impl Into<String>, kind: &'static str) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            kind,
        }
    }
}

impl Rename {
    /// 新しいエンティティ `id` を作る Op（何も替えない）。
    fn created(id: impl Into<String>, kind: &'static str) -> Self {
        Self::new("", id, kind)
    }
}

/// 名前の変更と作成の Op の列を `Rename` の列にする（診断の比較用）。カタログ品の名前は、Op がカタログ名を省いた形
/// （古い Op）でも、診断に出る `<カタログ>/<ID>` に揃える（Op の解釈と同じ `qualify_catalog_ref`）。
pub(super) fn renames_of(design: &Design, ops: &[Op]) -> Vec<Rename> {
    let qualified = |text: &str| {
        design
            .qualify_catalog_ref(text)
            .map_or_else(|| text.to_owned(), |r| r.to_string())
    };
    ops.iter()
        .filter_map(|op| {
            let Some((from, to, kind)) = rename_parts(op) else {
                // カタログ品の ID は Op がカタログ名を省くことがあるので、改名と同じ形に揃える
                return created_parts(op).map(|(id, kind)| match op {
                    Op::CreateCatalogItem { .. } => Rename::created(qualified(id), kind),
                    _ => Rename::created(id, kind),
                });
            };
            Some(match op {
                Op::RenameCatalogItem { .. } => Rename::new(qualified(from), qualified(to), kind),
                _ => Rename::new(from, to, kind),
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
pub(super) fn through_renames(d: &Diagnostic, renames: &[Rename]) -> Vec<Key> {
    let (code, path, message) = key(d);
    let (paths, messages) = variants(path, &message, renames, d.target.as_ref());
    let mut out = Vec::new();
    for p in &paths {
        for m in &messages {
            out.push((code.clone(), p.clone(), m.clone()));
        }
    }
    out
}

/// 対象のパス `path` と文 `message` の、名前の変更ごとの替える出現の選び方すべて（上限を超えたら全部替えるものと元のもの）。
/// `target` は診断の対象。型付きの ID を持つ対象（[`slots_mut`]）のパスは、文字列の出現ではなく型付きの ID の場所ごとに
/// 「替える・替えない」を選ぶ（取付点名・モードの行キーなど、同じ綴りの別の場所や別の種類の ID を書き換えない）。
/// 改名が進むごとに、改名したエンティティ（同じ種類・同じ ID）の ID を新しい名前に更新して、次の改名の判定に引き継ぐ。
fn variants(
    path: Option<String>,
    message: &str,
    renames: &[Rename],
    target: Option<&Target>,
) -> (Vec<Option<String>>, Vec<String>) {
    let mut paths: BTreeSet<Option<String>> = BTreeSet::from([path.clone()]);
    let mut messages: BTreeSet<String> = BTreeSet::from([message.to_owned()]);
    let mut held: Option<Vec<(&'static str, String)>> = target.and_then(target_ids);
    let held0 = held.clone();
    // パスが対象から作り直せるとき、型付きの ID の場所ごとの ID の組（形ごと）を持つ
    let typed: Option<&Target> = target.filter(|t| {
        path.as_deref() == Some(render(t, &typed_ids(&held)).as_str()) && held.is_some()
    });
    let kinds: Vec<&'static str> = held.iter().flatten().map(|&(kind, _)| kind).collect();
    let mut slot_sets: BTreeSet<Vec<String>> = BTreeSet::new();
    if typed.is_some() {
        slot_sets.insert(typed_ids(&held));
    }
    for (i, r) in renames.iter().enumerate() {
        let (reused, ambiguous) = forcing(renames, i, held.as_deref());
        // パスで区別できるなら、強制はパスで足りる（替えたパスが、元の名前を引き継いだ別のエンティティのパスと区別する）。
        // 文は ID と定型語（`active must be at most count` の `count`）を区別できないので強制しない
        let pinned_by_path = pinned_by_path(&paths, r, held.as_deref());
        let next_paths: BTreeSet<Option<String>> = if let Some(t) = typed {
            slot_sets = slot_sets
                .iter()
                .flat_map(|ids| slot_step(&kinds, ids, r, reused))
                .collect();
            slot_sets.iter().map(|ids| Some(render(t, ids))).collect()
        } else {
            paths
                .iter()
                .flat_map(|p| match p {
                    Some(p) => step(p, r, reused, ambiguous || reused)
                        .into_iter()
                        .map(Some)
                        .collect(),
                    None => vec![None],
                })
                .collect()
        };
        let next_messages: BTreeSet<String> = messages
            .iter()
            .flat_map(|m| step(m, r, reused && !pinned_by_path, ambiguous))
            .collect();
        if next_paths.len() > MAX_VARIANTS || next_messages.len() > MAX_VARIANTS {
            // 組み合わせが多すぎるときは、全部替えた形だけにして打ち切る
            let all = |text: &str| {
                renames
                    .iter()
                    .fold(text.to_owned(), |t, r| replace_id(&t, &r.from, &r.to))
            };
            let all_path = match typed {
                Some(t) => Some(render(t, &all_slots(&kinds, typed_ids(&held0), renames))),
                None => path.as_deref().map(all),
            };
            return (vec![all_path], vec![all(message)]);
        }
        paths = next_paths;
        messages = next_messages;
        if let Some(h) = held.as_mut() {
            for entry in h.iter_mut() {
                if entry.0 == r.kind && entry.1 == r.from {
                    entry.1.clone_from(&r.to);
                }
            }
        }
    }
    (paths.into_iter().collect(), messages.into_iter().collect())
}

/// 型付きの ID の組 `ids` に、改名 `r` を当てた形すべて。`forced`（元の名前を後の改名が引き継ぐ）なら、替えた形だけ。
fn slot_step(kinds: &[&str], ids: &[String], r: &Rename, forced: bool) -> Vec<Vec<String>> {
    let hit: Vec<usize> = (0..ids.len())
        .filter(|&j| kinds[j] == r.kind && ids[j] == r.from)
        .collect();
    let with = |mask: usize| {
        let mut v = ids.to_vec();
        for (bit, &j) in hit.iter().enumerate() {
            if mask >> bit & 1 == 1 {
                v[j].clone_from(&r.to);
            }
        }
        v
    };
    if hit.is_empty() {
        vec![ids.to_vec()]
    } else if forced {
        vec![with((1 << hit.len()) - 1)]
    } else {
        (0..1usize << hit.len()).map(with).collect()
    }
}

/// 型付きの ID の組に、改名をすべて当てた形。
fn all_slots(kinds: &[&str], ids: Vec<String>, renames: &[Rename]) -> Vec<String> {
    renames.iter().fold(ids, |ids, r| {
        ids.into_iter()
            .enumerate()
            .map(|(j, id)| {
                if kinds[j] == r.kind && id == r.from {
                    r.to.clone()
                } else {
                    id
                }
            })
            .collect()
    })
}

/// 診断の対象が持つ型付きの ID だけ（種類は捨てる）。
fn typed_ids(held: &Option<Vec<(&'static str, String)>>) -> Vec<String> {
    held.iter().flatten().map(|(_, id)| id.clone()).collect()
}

/// 改名 `r` を強制するとき、対象のパスの形だけで、元の名前を引き継いだ別のエンティティの診断と区別できるか。
/// パスの無い形があれば区別できない。診断の対象が改名するエンティティ（同じ種類・同じ ID）を指すなら、実際のパスは
/// `from` を含む形で、`from` を含まない形は前の改名で「替えない」を選んだ形（中間名を経由した改名の、改名しなかった場合）
/// なので、どれか 1 つの形に `from` があれば足りる。対象の種類を決められないときは、どの形にも `from` があることを求める。
fn pinned_by_path(
    paths: &BTreeSet<Option<String>>,
    r: &Rename,
    held: Option<&[(&'static str, String)]>,
) -> bool {
    let has_from = |p: &Option<String>| {
        p.as_deref()
            .is_some_and(|p| !id_spans(p, &r.from).is_empty())
    };
    if !paths.iter().all(Option::is_some) {
        return false;
    }
    if held.is_some_and(|h| h.iter().any(|(k, id)| *k == r.kind && *id == r.from)) {
        paths.iter().any(has_from)
    } else {
        paths.iter().all(has_from)
    }
}

/// 改名 `renames[i]` で、替えた形だけにするか（`reused`）と、少なくとも 1 か所替えた形に絞るか（`ambiguous`）。
fn forcing(renames: &[Rename], i: usize, held: Option<&[(&'static str, String)]>) -> (bool, bool) {
    let r = &renames[i];
    // 後の同じ種類の改名が `from` を新しい名前に使うと、変えない形は同じ種類の別のエンティティ（元の名前を引き継いだもの）の
    // error と区別できない。そのときは替えた形だけにする（有効な計画を拒む側に倒す）。ただし診断の対象が、
    // 改名するエンティティ（同じ種類・同じ ID）を指していなければ、強制しない（改名しないモード `GPS` の診断は、
    // 部品 `GPS` の改名に引きずられない）
    let reused = renames[i + 1..]
        .iter()
        .any(|later| later.to == r.from && later.kind == r.kind)
        && held.is_none_or(|h| h.iter().any(|(k, id)| *k == r.kind && *id == r.from));
    // 診断の対象が、同じ文字列の別の種類の ID（モード `GPS` の行キー `GPS` など）も持つなら、文字列だけでは
    // どちらの出現か決められない。全部替えると改名しない側（モード）まで替わって実際の書き換えと食い違うので、
    // 少なくとも 1 か所は替えた形に絞る（元のままの形だけを除く）。文の側の判定で、パスは型付きの場所で選ぶ
    let ambiguous = held.is_some_and(|h| h.iter().any(|(k, id)| *k != r.kind && *id == r.from));
    (reused, ambiguous)
}

/// 改名 `r` 1 つで `text` から作る形。`forced` なら替えた形だけ（`ambiguous` なら、少なくとも 1 か所替えた形）。
fn step(text: &str, r: &Rename, forced: bool, ambiguous: bool) -> Vec<String> {
    if !forced {
        replace_some(text, &r.from, &r.to)
    } else if ambiguous {
        let mut v = replace_some(text, &r.from, &r.to);
        if v.len() > 1 {
            v.retain(|s| s != text);
        }
        v
    } else {
        vec![replace_id(text, &r.from, &r.to)]
    }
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
        let renames = [Rename::new("BUS", "BUS2", "part")];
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
            [Rename::new("local/fss_60", "local/fss_61", "catalog")]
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
