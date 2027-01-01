//! Op の列 → ファイルの変更計画（適用後の検証込み）。**書き込みはしない。**
//!
//! Op を 1 つずつ解釈して store の編集（[`fune_store::Edits`]）に変え、そのたびに Design を読み直す。
//! 最後に適用前と適用後の `check` を比べ、新しく増えた error があれば [`OpError::Rejected`] で拒む
//! （元からある error と、取得で直る共有カタログの状態 [`fune_model::check::FETCH_STATE_CODES`] は編集を妨げない）。
//!
//! | モジュール | 中身 |
//! |---|---|
//! | `parts` | 部品の Op（追加・削除・名前・移動・値・フィールド・取付・ポート） |
//! | `groups` | 部品の置き先（グループ・組立品）の解釈（親の連鎖から `parts/` の下のディレクトリの列を作る。部品の Op が使う） |
//! | `dispatch` | Op 1 つを、解釈するモジュールの関数へ渡す。`Op` のすべての変種を挙げる `match`（`_` の腕なし。変種を足すとここがコンパイルできなくなる） |
//! | `ids` | 新しい ID の検査と既存の ID の確認（ID の規則・大文字小文字を無視した一意性・「無い」「既にある」の誤りの文。レコードの種類 `Record` を渡して呼ぶ） |
//! | `removal` | 削除の方針の表（まだ参照されているレコードは参照元を挙げて拒む。表にある削除と、表の外の削除とその理由はモジュールの説明） |
//! | `defs` | 定義（属性・種別）の Op（足す・置き換える・消す・名前を変える） |
//! | `modes` | モードの Op（足す・消す・名前・移動・最長継続時間・時刻の指定・表のセル）と電源のモードの並び（`SetSequence`・`RemoveSequence`） |
//! | `nets` | ネットの Op（足す・置き換える・欄を書く・消す） |
//! | `views` | 図の配置の Op（ノードの位置・線の経路・リセット） |
//! | `settings` | 設定の書き込み（`SetSetting`。移した設定・局の実在・判定のキーが名指す熱の節点の削除を先に確かめる） |
//! | `records` | 解析ケース・出典・ハーネス・マヌーバの Op |
//! | `phases` | フェーズの Op（足す・書く・消す・名前を変える・軌道と姿勢則の値・ケースのフェーズ） |
//! | `configurations` | 形態の Op（足す・見出しを書く・消す・名前を変える・部品の姿勢の上書きを消す）と、形態の中への配置（`Place` の `configuration`） |
//! | `joints` | 部品の関節 `[joint]` と、形態とモードの則の上書き `[joint.<部品>]` の Op |
//! | `ground` | 地上局の Op（足す・消す・名前を変える。通信の解析の `stations` に挙げられた局の削除の拒否もここ） |
//! | `remount` | 基準の取付の付け替えで形態の上書きが古い取付点に対するものになるときの警告（`configuration.mount_changed`） |
//! | `removed` | 置き換える Op が既存のレコードから落としたキーの一覧と、部品・ネットの削除が図の配置から刈り込んだノードと線（`RemovedKeys`。結果に載せて、書かなかった欄が黙って消えるのを知らせる） |
//! | `renamed` | 名前の変更の Op を適用前の診断に写す（元からある error を新しい error と取り違えない） |
//! | `renames` | ネット・ハーネス・解析ケース・出典・マヌーバの名前の変更の Op |
//! | `link` | 通信の回線の Op（足す・消す・名前を変える） |
//! | `project` | `fune.toml` の `[project]` の Op |
//! | `requirements` | 要求の Op（足す・書く・消す） |
//! | `tables` | 状態の表の Op（外のファイルから読んだ表を書く） |
//! | `catalog` | カタログ品の Op（このプロジェクトの `catalog/` だけ） |
//! | `catalog_source` | カタログの出所の Op（fune.toml の `[[catalog]]`。共有カタログ `git = …` とローカルのカタログ `path = …` を足す・外す） |
//! | `subdir` | ディレクトリの下に置けるエンティティ（カタログ品・出典）の Op に共通の計画（ディレクトリを選ぶ・移す） |
//! | `acknowledged` | 承知済みの組（幾何の所見）の Op（足す・取り消す） |
//! | `attr` | 属性の値の書き込み（部品とカタログ品で共有） |

mod acknowledged;
mod attr;
mod catalog;
mod catalog_source;
mod configurations;
mod defs;
mod dispatch;
mod ground;
mod groups;
mod ids;
mod joints;
mod link;
mod modes;
mod nets;
mod parts;
mod phases;
mod project;
mod record_field;
mod records;
mod remount;
mod removal;
mod removed;
mod renamed;
mod renames;
mod requirements;
mod settings;
mod subdir;
mod tables;
mod views;

use crate::error::OpError;
use crate::op::Op;
use fune_model::check::FETCH_STATE_CODES;
use fune_model::design::Revision;
use fune_model::{Design, Diagnostic, check};
use fune_store::read::design_of;
use fune_store::{Edits, FileChange, Snapshot, revision};
pub use removed::RemovedKeys;
pub use renamed::RenamedId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use ts_rs::TS;

/// 変更計画。
#[derive(Debug, Clone)]
pub struct Plan {
    /// 計画の元にした revision
    pub base_revision: Revision,
    /// 適用後の revision
    pub revision: Revision,
    pub changes: Vec<FileChange>,
    /// 適用後の設計の診断（全件）
    pub diagnostics: Vec<Diagnostic>,
    /// 適用後の設計
    pub design: Design,
    /// 置き換える Op が既存のレコードから落としたキー（書かなかった欄。ファイルごと）
    pub removed: Vec<RemovedKeys>,
    /// 名前の変更の結果（Op の順。確定した ID）
    pub renamed: Vec<RenamedId>,
}

/// 計画の要約（API・CLI の `--dry-run` 向け）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct PlanSummary {
    pub base_revision: Revision,
    pub revision: Revision,
    pub changes: Vec<FileChange>,
    pub diagnostics: Vec<Diagnostic>,
    /// 置き換える Op が既存のレコードから落としたキー（`fune case set` で書かなかった `beta` など。無ければ空）
    #[serde(default)]
    pub removed: Vec<RemovedKeys>,
    /// 名前の変更の結果（Op の順。`to` はサーバーが確定した ID。無ければ空）
    #[serde(default)]
    pub renamed: Vec<RenamedId>,
}

impl From<&Plan> for PlanSummary {
    fn from(plan: &Plan) -> Self {
        Self {
            base_revision: plan.base_revision.clone(),
            revision: plan.revision.clone(),
            changes: plan.changes.clone(),
            diagnostics: plan.diagnostics.clone(),
            removed: plan.removed.clone(),
            renamed: plan.renamed.clone(),
        }
    }
}

/// 設計の検査。fune-model の `check` だけではできない（暦や単位の換算が要る）ものを、上の層が渡す。
pub type DesignCheck = fn(&Design) -> Vec<Diagnostic>;

/// Op の列を計画する。
pub fn plan(snapshot: &Snapshot, ops: &[Op]) -> Result<Plan, OpError> {
    plan_with(snapshot, ops, |_| Vec::new())
}

/// Op の列を計画する。新しく増えた error を拒むとき、`extra` の診断も `check` の診断と同じに扱う。
pub fn plan_with(snapshot: &Snapshot, ops: &[Op], extra: DesignCheck) -> Result<Plan, OpError> {
    let check = |design: &Design| {
        let mut found = check(design);
        found.extend(extra(design));
        found
    };
    let mut edits = Edits::new(&snapshot.files);
    let mut design = snapshot.design.clone();
    let mut remounts = Vec::new();
    let mut removed = Vec::new();
    let mut renamed = Vec::new();
    for op in ops {
        renamed.extend(renamed::settled(&design, op));
        remounts.extend(remount::remount_of(&design, op));
        let only_views = removed::prunes_views(op);
        let before = (removed::replaces_record(op) || only_views).then(|| edits.files().clone());
        dispatch::interpret(&mut edits, &design, op)?;
        if let Some(before) = before {
            removed.extend(removed::between(&before, edits.files(), only_views));
        }
        removed::follow_rename(&mut removed, op, edits.files());
        design = design_of(edits.files());
        remount::follow(&mut remounts, op);
    }
    let before = check(&snapshot.design);
    let after = check(&design);
    let renames = renamed::renames_of(&snapshot.design, ops);
    let new_errors = new_errors(&before, &after, &renames);
    if !new_errors.is_empty() {
        return Err(OpError::Rejected {
            diagnostics: new_errors,
        });
    }
    let mut diagnostics = after;
    diagnostics.extend(remount::diagnostics(&design, &remounts));
    Ok(Plan {
        base_revision: snapshot.design.revision.clone(),
        revision: revision::of(edits.files()),
        changes: edits.changes(),
        diagnostics,
        design,
        removed: removed::settled(removed, edits.files()),
        renamed,
    })
}

/// 診断が何についてのものか（対象のパス。状態の表には診断の対象が無いので、表のファイル）。
/// 表の名前を変える Op は無いので、ファイルは編集で変わらない。
fn subject(d: &Diagnostic) -> Option<String> {
    d.path().or_else(|| table_file(d).map(str::to_owned))
}

/// 対象の無い診断が、状態の表のファイルについてのものなら、そのファイル。
fn table_file(d: &Diagnostic) -> Option<&str> {
    let file = d.file.as_deref().filter(|_| d.target.is_none())?;
    file.starts_with("tables/").then_some(file)
}

/// 適用後に新しく増えた error（位置は比べない。編集で行がずれ、名前の変更でファイルも変わるため）。
/// 取得で直る共有カタログの状態（共有カタログを足した直後の `catalog.not_locked` など）は数えない。
/// 名前の変更があれば、適用前の error の対象と文の中の ID が新しい名前に変わったものも、元からある error とみなす（`renamed`）。
fn new_errors(
    before: &[Diagnostic],
    after: &[Diagnostic],
    renames: &[renamed::Rename],
) -> Vec<Diagnostic> {
    let added = after
        .iter()
        .filter(|d| d.is_error() && !FETCH_STATE_CODES.contains(&d.code.as_str()));
    let key = |d: &Diagnostic| (d.code.clone(), subject(d), d.message.clone());
    let same: BTreeSet<_> = before.iter().filter(|d| d.is_error()).map(key).collect();
    // 名前の変更が無ければ（通常の編集）、同じ診断があるかを引くだけで済む
    if renames.is_empty() {
        return added.filter(|d| !same.contains(&key(d))).cloned().collect();
    }
    // 状態の表は設計の ID を参照しないので、その診断は名前の変更で変わらない（文に ID と同じ綴りがあっても替えない）
    let old: Vec<_> = before
        .iter()
        .filter(|d| d.is_error() && table_file(d).is_none())
        .map(|d| renamed::Followed::new(d, renames))
        .collect();
    added
        .filter(|d| match table_file(d) {
            Some(_) => !same.contains(&key(d)),
            None => !old.iter().any(|o| o.is(d)),
        })
        .cloned()
        .collect()
}
