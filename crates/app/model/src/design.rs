//! Design 層の型（書かれたままの設計。docs/model.md §4）。
//!
//! | モジュール | 中身 |
//! |---|---|
//! | `part` | Part・Group・NodeRef・Mount・Pose・PortBinding・CatalogItem |
//! | `defs` | AttributeDef・KindDef・BudgetKind・NetKind |
//! | `joint` | 部品の 1 軸の関節（`[joint]`。則 `JointLaw`・角度の範囲） |
//! | `configuration` | 形態（部品の姿勢を上書きする名前つきの層。有効な姿勢を決める `Design::pose_in`） |
//! | `mode` | Mode・StateAssign（運用モードの表） |
//! | `phase` | フェーズ（ミッションの段階。軌道と姿勢則の上書き・並び `Design::ordered_phases`） |
//! | `system` | Net・Harness・Case |
//! | `record_field` | 名前のついたレコード（ケース・マヌーバ・要求・ハーネス・出典・フェーズの見出し）の欄 1 つ（`RecordKind`・`RecordValue`。`fune set <集まり>.<ID>.<欄>`） |
//! | `source` | Source・SourceKind・Distribution（出典の台帳） |
//! | `maneuver` | マヌーバ（区分・計算の段階・目標の軌道・制約）と実行の順（`Design::ordered_maneuvers`） |
//! | `requirement` | 要求（文・制約・量化・出典・確かめる先）と解析の ID の一覧 |
//! | `data_table` | 表のデータ（`tables/<ID>.toml` と CSV。時刻ごとの状態） |
//! | `tool` | 追加の解析の設定ファイル（`tools/<ID>/tool.toml`）と、入力にできる計算値の表 `PUBLISHED_VALUES` |
//! | `budget` | 配分とマージン方針 |
//! | `moved_settings` | 基準・ミッション期間が要求へ移った旧い設定のキーの表（書かれていれば `check` が移し先を知らせる） |
//! | `criteria` | 判定の基準の置き場所（基準は要求だけが持つ。宣言の表 `CRITERIA` と、要求からの引き当て `Design::budget_limit`・`Design::criterion`） |
//! | `project` | `fune.toml` |
//! | `shared_catalog` | 共有カタログの固定（`catalog.lock`）と読み込みの状態の判定（`Design::shared_catalog_statuses`） |
//! | `attitude_law` | 姿勢則の設定（`[law.<モード>]`。種類・向ける天体・軸・副軸の基準・欄の検査） |
//! | `conditions` / `analysis` | `conditions/`・`analysis/` の型付きの設定。解析の系の一覧 `AnalysisSystem` |
//! | `thermal_nodes` | 熱の節点（既定は 1 部品 1 節点、`[nodes]` で部品をまとめる）と部品 → 節点の対応（`ThermalSettings::node_map`） |
//! | `thermal_settings` | 熱の解析の設定（`analysis/thermal.toml`。環境条件・プリセット・解析マージン・表面材・発熱の場所・節点間の明示の結合と外殻の放射） |
//! | `refs` | 参照の索引（ある ID をどのエンティティのどのキーが持っているか。`Design::references`） |
//! | `setting_dims` | 設定の量の次元の表（パスの形 → 次元。検査と射影が引く） |
//! | `setting_lists` | 値が文字列の一覧になる設定の欄の表（パスの形 → 一覧。人が打った文字列を読む型を決める） |
//! | `settings_view` | 型付きの設定をパス記法で読む（`Design::setting`・`setting_entries`・`settings_json`） |
//! | `unread` | 書かれているのに、読み込みがファイルごと飛ばした設定・部品・モードなど（`Design::unread_file`。書かれていないものとの区別） |
//! | `source_map` | エンティティ → ファイル・キー → 行 |
//! | `view` | 図の配置（見た目だけ） |

pub mod acknowledged;
pub mod analysis;
pub mod attitude_law;
pub mod budget;
pub mod conditions;
pub mod configuration;
pub mod criteria;
pub mod data_table;
pub mod defs;
pub mod joint;
pub mod joint_in;
pub mod launch;
pub mod maneuver;
mod maneuver_flyby;
pub mod modal_settings;
pub mod mode;
pub mod moved_settings;
pub mod net;
pub mod part;
pub mod phase;
pub mod power_sequences;
pub mod project;
pub mod provenance;
pub mod record_field;
pub mod refs;
pub mod requirement;
pub mod setting_dims;
pub mod setting_lists;
pub mod settings_view;
pub mod shared_catalog;
pub mod source;
pub mod source_map;
pub mod system;
pub mod thermal_nodes;
pub mod thermal_settings;
pub mod timing;
pub mod tool;
pub mod unread;
pub mod view;

pub use acknowledged::{AcknowledgedFinding, FindingKind};
pub use analysis::*;
pub use attitude_law::*;
pub use budget::*;
pub use conditions::*;
pub use configuration::*;
pub use criteria::{
    CRITERIA, Criterion, CriterionDecl, declared, declared_for_requirement, key_covers,
};
pub use data_table::*;
pub use defs::*;
pub use joint::*;
pub use joint_in::JointSource;
pub use launch::LaunchInterface;
pub use maneuver::*;
pub use maneuver_flyby::ManeuverFlyby;
pub use modal_settings::ModalSettings;
pub use mode::*;
pub use moved_settings::{MOVED_SETTINGS, MovedSetting};
pub use part::*;
pub use phase::*;
pub use power_sequences::{DEFAULT_SEQUENCE, SequenceView};
pub use project::*;
pub use record_field::{
    FieldSpec, FieldType, RecordFieldError, RecordKind, RecordValue, parse_record_field, patched,
};
pub use refs::{HarnessEnd, NetEnd, RefSite, Referent};
pub use requirement::*;
pub use settings_view::SettingEntry;
pub use shared_catalog::{CatalogLock, LockedCatalog, SharedCatalogState, SharedCatalogStatus};
pub use source_map::{EntityKey, Loc, SourceMap};
pub use system::*;
pub use thermal_nodes::*;
pub use thermal_settings::*;
pub use timing::*;
pub use tool::*;
pub use view::{EdgeEnd, ViewEdge, ViewEdgeKey, ViewLayout, ViewNode, ViewPortSide};

use crate::chain::chain;
use crate::diagnostic::Diagnostic;
use crate::id::Id;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

/// 追跡ファイルの (path, bytes) の BLAKE3（store が計算する）。楽観ロックに使う。
#[derive(
    Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS,
)]
pub struct Revision(pub String);

impl Revision {
    /// 表示用の短い形（先頭 12 文字）。
    pub fn short(&self) -> &str {
        let end = self
            .0
            .char_indices()
            .nth(12)
            .map_or(self.0.len(), |(i, _)| i);
        &self.0[..end]
    }
}

impl std::fmt::Display for Revision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// 書かれたままの設計。不変のスナップショットで、編集のたびに新しいものを作る。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Design {
    pub project: Project,
    pub budget: Budget,
    /// プロジェクト独自の属性定義（組み込みは [`Design::attribute`] が合わせて引く）
    pub attributes: BTreeMap<Id<AttributeDef>, AttributeDef>,
    /// プロジェクト独自の種別定義
    pub kinds: BTreeMap<Id<KindDef>, KindDef>,
    /// カタログ品（`"local/rw_10mNms"` → 定義）
    pub catalog: BTreeMap<CatalogRef, CatalogItem>,
    pub groups: BTreeMap<Id<Group>, Group>,
    pub parts: BTreeMap<Id<Part>, Part>,
    pub modes: BTreeMap<Id<Mode>, Mode>,
    pub nets: BTreeMap<Id<Net>, Net>,
    pub harnesses: BTreeMap<Id<Harness>, Harness>,
    pub cases: BTreeMap<Id<Case>, Case>,
    /// マヌーバ（`maneuvers/<ID>.toml`。実行の順は [`Design::ordered_maneuvers`]）
    pub maneuvers: BTreeMap<Id<Maneuver>, Maneuver>,
    /// フェーズ（`phases/<ID>.toml`。並びは [`Design::ordered_phases`]）
    pub phases: BTreeMap<Id<Phase>, Phase>,
    /// 形態（`configurations/<ID>.toml`。部品の姿勢の上書き。有効な姿勢は [`Design::pose_in`]）
    pub configurations: BTreeMap<Id<Configuration>, Configuration>,
    pub sources: BTreeMap<Id<Source>, Source>,
    /// 要求（`requirements/<ID>.toml`。平らな一覧）
    pub requirements: BTreeMap<Id<Requirement>, Requirement>,
    /// 表のデータ（`tables/<ID>.toml` と `tables/<ID>.csv`）
    pub tables: BTreeMap<Id<DataTable>, DataTable>,
    /// 追加の解析（`tools/<ID>/tool.toml`）
    pub tools: BTreeMap<Id<Tool>, Tool>,
    pub conditions: ConditionsSettings,
    pub analysis: AnalysisSettings,
    /// 図の配置（`view/<名前>.toml`。見た目だけ）
    pub views: BTreeMap<String, ViewLayout>,
    /// `catalog.lock`（無ければ None。共有カタログの固定した commit）
    pub catalog_lock: Option<CatalogLock>,
    /// lock の commit のキャッシュ（`.fune/catalogs/`）を読んだ共有カタログの名前
    pub fetched_catalogs: BTreeSet<String>,
    pub revision: Revision,
    /// 読み込みのときに見つかった問題（構文・型の誤り。該当エンティティは読み飛ばされている）
    pub load_diagnostics: Vec<Diagnostic>,
    /// 値の形が誤っていて読み込みが除いた属性（部品かカタログ品 → 属性の ID。API には出さない。診断は `load_diagnostics` の
    /// `value.syntax`）。書かれていない属性と区別するために残す（[`Design::is_malformed`]）
    #[serde(skip)]
    #[ts(skip)]
    pub malformed_attrs: BTreeMap<EntityKey, BTreeSet<String>>,
    /// 読めなかった部品・カタログ品のファイルから、種別を知るためだけに拾ったキー（API には出さない。[`unread::UnreadHead`]）
    #[serde(skip)]
    #[ts(skip)]
    pub unread_heads: BTreeMap<EntityKey, unread::UnreadHead>,
    /// 読み込みが飛ばした要求（ID → 拾えたもの。`unread`）
    #[serde(skip)]
    #[ts(skip)]
    pub unread_requirements: BTreeMap<String, unread::UnreadRequirement>,
    /// 位置の索引（API には出さない）
    #[serde(skip)]
    #[ts(skip)]
    pub source_map: SourceMap,
}

impl Design {
    /// 部品かカタログ品 `entity` の属性 `attr` が、書かれているのに形が誤っていて読み込みが除いたものか。
    pub fn is_malformed(&self, entity: &EntityKey, attr: &str) -> bool {
        self.malformed_attrs
            .get(entity)
            .is_some_and(|attrs| attrs.contains(attr))
    }

    /// 部品の種別 ID（部品に書かれた `kind`、無ければカタログ品の `kind`）。
    pub fn part_kind_id<'a>(&'a self, part: &'a Part) -> Option<&'a str> {
        part.kind.as_ref().map(Id::as_str).or_else(|| {
            part.catalog
                .as_ref()
                .and_then(|c| self.catalog.get(c))
                .map(|item| item.kind.as_str())
        })
    }

    /// 種別の状態の語彙（継承を含む。最初に見つかった空でない語彙）。
    pub fn kind_states(&self, kind: &str) -> &[String] {
        self.kind_chain(kind)
            .into_iter()
            .map(|k| k.states.as_slice())
            .find(|s| !s.is_empty())
            .unwrap_or(&[])
    }

    /// 部品の状態の語彙。
    pub fn part_states<'a>(&'a self, part: &'a Part) -> &'a [String] {
        self.part_kind_id(part)
            .map_or(&[], |kind| self.kind_states(kind))
    }

    /// 種別の役割（継承を含む）。
    pub fn kind_role(&self, kind: &str) -> Option<crate::role::Role> {
        self.kind_chain(kind).into_iter().find_map(|k| k.role)
    }

    /// マヌーバのスラスタに選べる部品か（種別の役割（継承を含む）が `propulsion_thruster` か `thruster`）。
    /// 検査（`maneuver.thruster_role`）と部品の一覧（`PartRow.maneuver_thruster`）が共有する唯一の判定
    pub fn is_maneuver_thruster(&self, part: &Part) -> bool {
        self.part_kind_id(part)
            .and_then(|k| self.kind_role(k))
            .is_some_and(|r| {
                matches!(
                    r,
                    crate::role::Role::PropulsionThruster | crate::role::Role::Thruster
                )
            })
    }

    /// Group か Part の ID が存在するか。
    pub fn node_exists(&self, id: &str) -> bool {
        self.parts.contains_key(id) || self.groups.contains_key(id)
    }

    /// ID が指すノード。
    pub fn node(&self, id: &str) -> Option<NodeRef> {
        if self.parts.contains_key(id) {
            Some(NodeRef::Part(Id::new(id)))
        } else if self.groups.contains_key(id) {
            Some(NodeRef::Group(Id::new(id)))
        } else {
            None
        }
    }

    /// ノードの親。
    pub fn parent_of(&self, node: &NodeRef) -> Option<&NodeRef> {
        match node {
            NodeRef::Group(id) => self.groups.get(id).and_then(|g| g.parent.as_ref()),
            NodeRef::Part(id) => self.parts.get(id).and_then(|p| p.parent.as_ref()),
        }
    }

    /// ノードの祖先の連鎖（親 → 最上位の順。循環していればそこで止める）。
    pub fn ancestors(&self, node: &NodeRef) -> Vec<NodeRef> {
        chain(self.parent_of(node).cloned(), NodeRef::clone, |n| {
            self.parent_of(n).cloned()
        })
        .collect()
    }

    /// カタログ品を参照しているもの（部品の ID、ハーネスは `harness/<ID>`、打ち上げ条件は `conditions.launch.<launcher|dispenser>`。部品 → ハーネス → 打ち上げ条件の順）。
    /// 参照の所在は [`Design::references`]（削除を拒む文に使う）。
    pub fn catalog_users(&self, reference: &str) -> Vec<String> {
        let others = self
            .references(Referent::Catalog(reference))
            .into_iter()
            .filter_map(|site| match site {
                RefSite::HarnessWire { harness } => Some(format!("harness/{harness}")),
                RefSite::LaunchSelection { which } => Some(format!("conditions.launch.{which}")),
                _ => None,
            });
        self.catalog_part_users(reference)
            .into_iter()
            .chain(others)
            .collect()
    }

    /// カタログ品を選択中（`catalog`）か候補（`candidates`）に入れている部品の ID（ID 順）。参照の所在は [`Design::references`]。
    pub fn catalog_part_users(&self, reference: &str) -> Vec<String> {
        let mut parts: Vec<String> = self
            .references(Referent::Catalog(reference))
            .into_iter()
            .filter_map(|site| match site {
                RefSite::PartCatalog { part } | RefSite::PartCandidate { part } => Some(part),
                _ => None,
            })
            .collect();
        parts.dedup();
        parts
    }
}
