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

mod text;
use text::{Choice, Step, Text};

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

/// 形態の部品ごとの表（`pose.<部品>`・`joint.<部品>`）の接頭辞。
const PART_TABLE_PREFIXES: [&str; 2] = ["pose.", "joint."];

/// 形態の診断のフィールドが部品ごとの表なら、その接頭辞。
fn part_table_prefix(field: &str) -> Option<&'static str> {
    PART_TABLE_PREFIXES
        .into_iter()
        .find(|p| field.len() > p.len() && field.starts_with(p))
}

/// 診断の対象が持つ、型付きのエンティティの ID の場所（種類と ID。パスに出る順）。種類は [`rename_parts`] の種類と同じ語。
/// 対象が構造で持たない（種類を決められない）ものは `None`（その診断では、種類を区別せずに写す）。
/// 取付点名・状態名・フィールド名は、型付きの ID ではないので含めない（形態の `pose.<部品>`・`joint.<部品>` の部品 ID だけは含める）。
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
            // `pose.<部品>`・`joint.<部品>` の部品 ID は型付きの ID。接頭辞を外して部品 ID だけを場所にする（戻すのは [`render`]）
            if let Some(f) = field
                && let Some(prefix) = part_table_prefix(f)
            {
                f.drain(..prefix.len());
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
        // [`slots_mut`] が外した接頭辞を戻す
        if let (
            Target::Configuration { field: Some(f), .. },
            Target::Configuration {
                field: Some(orig), ..
            },
        ) = (&mut t, target)
            && let Some(prefix) = part_table_prefix(orig)
        {
            f.insert_str(0, prefix);
        }
    }
    t.to_string()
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

/// 適用前の診断 1 つと、名前の変更で変わりうる範囲。適用後の診断がこの診断と同じものか（[`Followed::is`]）を判定する。
/// 診断の文は ID の種類を持たないので、同じ文字列の別の種類の ID（名前を変えていないモードなど）や定型語を取り違えて
/// 有効な名前の変更を拒まないよう、ID の出現ごとに「替える・替えない」の両方を許す。許す形を増やす分だけ、増えた error を
/// 見逃す側に寄るが、同じ文の error は元からあったものと同じ内容なので、見逃しは起きにくい。
/// 許す形の文字列は作らず、適用後の文と突き合わせる（[`Text`]。出現の数で組み合わせが増えないように）。
pub(super) struct Followed {
    code: String,
    path: FollowedPath,
    message: Text,
}

/// 対象のパスの変わりうる範囲。型付きの ID を持つ対象（[`slots_mut`]）のパスは、文字列の出現ではなく型付きの ID の
/// 場所ごとに「替える・替えない」を選ぶ（取付点名・モードの行キーなど、同じ綴りの別の場所や別の種類の ID を書き換えない）。
enum FollowedPath {
    /// 対象が無い
    None,
    /// 型付きの ID の場所から作ったパスすべて
    Typed(BTreeSet<String>),
    /// 種類を決められない対象のパス（文と同じく出現ごとに突き合わせる）
    Untyped(Text),
}

impl Followed {
    /// 適用前の診断 `d` に、名前の変更 `renames`（Op の順）を沿わせる。改名が進むごとに、改名したエンティティ
    /// （同じ種類・同じ ID）の ID を新しい名前に更新して、次の改名の判定に引き継ぐ。
    pub(super) fn new(d: &Diagnostic, renames: &[Rename]) -> Self {
        let path = d.path();
        let mut typed = d.target.as_ref().and_then(TypedPaths::new);
        let mut held = d.target.as_ref().and_then(target_ids);
        let mut path_steps: Vec<Step> = Vec::new();
        let mut message_steps: Vec<Step> = Vec::new();
        for (i, r) in renames.iter().enumerate() {
            let (reused, ambiguous) = forcing(renames, i, held.as_deref());
            // パスで区別できるなら、強制はパスで足りる（替えたパスが、元の名前を引き継いだ別のエンティティのパスと区別する）。
            // 文は ID と定型語（`active must be at most count` の `count`）を区別できないので強制しない
            let pinned = reused
                && match (&typed, &path) {
                    (Some(t), _) => t.pins(r),
                    (None, Some(p)) => text::always_has(p, &path_steps, &r.from),
                    (None, None) => false,
                };
            let step = |choice| Step {
                from: r.from.clone(),
                to: r.to.clone(),
                choice,
            };
            path_steps.push(step(if reused { Choice::Some } else { Choice::Free }));
            message_steps.push(step(match (reused && !pinned, ambiguous) {
                (false, _) => Choice::Free,
                (true, true) => Choice::Some,
                (true, false) => Choice::All,
            }));
            if let Some(t) = typed.as_mut() {
                t.advance(r, reused);
            }
            for (kind, id) in held.iter_mut().flatten() {
                if *kind == r.kind && *id == r.from {
                    id.clone_from(&r.to);
                }
            }
        }
        Self {
            code: d.code.clone(),
            path: match (typed, path) {
                (Some(t), _) => FollowedPath::Typed(t.paths()),
                (None, Some(p)) => FollowedPath::Untyped(Text::new(&p, &path_steps)),
                (None, None) => FollowedPath::None,
            },
            message: Text::new(&d.message, &message_steps),
        }
    }

    /// 適用後の診断 `after` は、この診断が名前の変更で変わったもの（または変わらなかったもの）か。
    pub(super) fn is(&self, after: &Diagnostic) -> bool {
        self.code == after.code
            && match (&self.path, after.path()) {
                (FollowedPath::None, None) => true,
                (FollowedPath::Typed(paths), Some(p)) => paths.contains(&p),
                (FollowedPath::Untyped(text), Some(p)) => text.becomes(&p),
                _ => false,
            }
            && self.message.becomes(&after.message)
    }
}

/// 型付きの ID を持つ対象のパスの、ID の組（形ごと）。ID の場所は対象ごとに 2 つまでなので、
/// 組の数は多くても改名の件数の 2 乗に比例する。
struct TypedPaths<'a> {
    target: &'a Target,
    kinds: Vec<&'static str>,
    sets: BTreeSet<Vec<String>>,
}

impl<'a> TypedPaths<'a> {
    fn new(target: &'a Target) -> Option<Self> {
        let (kinds, ids): (Vec<_>, Vec<_>) = target_ids(target)?.into_iter().unzip();
        Some(Self {
            target,
            kinds,
            sets: BTreeSet::from([ids]),
        })
    }

    fn paths(&self) -> BTreeSet<String> {
        self.sets
            .iter()
            .map(|ids| render(self.target, ids))
            .collect()
    }

    /// 改名 `r` を強制するとき、対象のパスの形だけで、元の名前を引き継いだ別のエンティティの診断と区別できるか。
    /// 強制するのは、診断の対象が改名するエンティティ（同じ種類・同じ ID）を指すときだけ（[`forcing`]）なので、実際のパスは
    /// `from` を含む形で、`from` を含まない形は前の改名で「替えない」を選んだ形（中間名を経由した改名の、改名しなかった場合）。
    /// どれか 1 つの形に `from` があれば足りる。
    fn pins(&self, r: &Rename) -> bool {
        self.paths().iter().any(|p| text::has_id(p, &r.from))
    }

    /// 改名 `r` を当てた形に進める。
    fn advance(&mut self, r: &Rename, forced: bool) {
        self.sets = self
            .sets
            .iter()
            .flat_map(|ids| slot_step(&self.kinds, ids, r, forced))
            .collect();
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 部品 `BUS` を改名するとき、名前を変えていないモード `BUS` の error の文は、そのままの形も許される。
    #[test]
    fn a_same_named_entity_of_another_kind_keeps_its_text() {
        let d = Diagnostic::error("mode.empty", "mode `BUS` has no states");
        let renames = [Rename::new("BUS", "BUS2", "part")];
        let followed = Followed::new(&d, &renames);
        let is = |message: &str| followed.is(&Diagnostic::error("mode.empty", message));
        assert!(is("mode `BUS` has no states"));
        // 部品の側の改名に追従した形も許される
        assert!(is("mode `BUS2` has no states"));
        // 無関係な文・別のコードは許さない
        assert!(!is("mode `BUS3` has no states"));
        assert!(!followed.is(&Diagnostic::error("mode.other", "mode `BUS` has no states")));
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
