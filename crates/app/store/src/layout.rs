//! ディレクトリの規約（どのエンティティがどこに置かれるか。docs/model.md §6・§11）。
//!
//! - `parts/` の下のディレクトリは、同じ名前のファイルが無ければ Group、あればその部品（物理的な組立品）の子。
//! - `catalog/`（`[[catalog]] path = …`）の下のディレクトリは置き場所だけ（ID はファイル名。`layout::catalog`）。
//! - `sources/` の下のディレクトリも置き場所だけ（`layout::source`。置き場所の規則はカタログと同じ `layout::subdir`）。
//! - `nets/`・`harness/`・`modes/` などは平らに並べる。ディレクトリが親の意味を持つのは `parts/` だけ。
//! - `.` で始まる名前・`.fune/`・`results/`・`exports/` は読まない。`view/` は見た目だけの情報（整数の座標）。

use crate::error::StoreError;
use fune_model::Target;
use fune_model::design::{AnalysisSystem, Design, EntityKey, NodeRef};
use fune_model::path::{ANALYSIS_COMMON, SettingPath, SettingScope};

pub const PROJECT_FILE: &str = "fune.toml";
pub const ALLOCATION_FILE: &str = "budget/allocation.toml";
pub const POLICY_FILE: &str = "budget/policy.toml";
pub const ATTRIBUTE_DIR: &str = "defs/attribute";
pub const KIND_DIR: &str = "defs/kind";
pub const PARTS_DIR: &str = "parts";
pub const MODES_DIR: &str = "modes";
pub const NETS_DIR: &str = "nets";
pub const HARNESS_DIR: &str = "harness";
pub const CASES_DIR: &str = "cases";
pub const SOURCES_DIR: &str = "sources";
/// マヌーバ（`maneuvers/<ID>.toml`）。
pub const MANEUVERS_DIR: &str = "maneuvers";
/// フェーズ（`phases/<ID>.toml`）。
pub const PHASES_DIR: &str = "phases";
/// 形態（`configurations/<ID>.toml`）。
pub const CONFIGURATIONS_DIR: &str = "configurations";
/// 要求（`requirements/<ID>.toml`）。
pub const REQUIREMENTS_DIR: &str = "requirements";
/// 表のデータの宣言（`tables/<ID>.toml`。数値は同じ名前の `.csv`）。
pub const TABLES_DIR: &str = "tables";
/// 追加の解析（`tools/<ID>/tool.toml` と、そのコード）。
pub const TOOLS_DIR: &str = "tools";
/// 規約にあるが まだ読まないディレクトリ（#9 のミッション）。
pub const RESERVED_DIRS: &[&str] = &["mission"];
pub const CONDITIONS_DIR: &str = "conditions";
pub const GROUND_DIR: &str = "conditions/ground";
pub const ANALYSIS_DIR: &str = "analysis";
/// 系に属さない解析の共通設定。
pub const COMMON_ANALYSIS_FILE: &str = "analysis/common.toml";
/// 内部の作業ディレクトリ（ロック・キャッシュ）。
pub const WORK_DIR: &str = ".fune";
/// 中のファイルがすべて設計の一部か fune の管理するもののディレクトリ（ルートの直下）。設計を変えない書き出しは、中のどこにも書かない。
pub const MANAGED_DIRS: &[&str] = &[WORK_DIR, SHAPES_DIR];
/// 編集の履歴（取り消し・やり直しのための、変えたファイルの前後の中身。1 行 1 レコードの JSON Lines で、
/// 作業ディレクトリの下にあり git の管理外）。
pub const HISTORY_FILE: &str = ".fune/history.jsonl";
/// 履歴のかつての置き場所（1 つの JSON）。もう読まず、新しい履歴を初めて書くときに消す。
pub const LEGACY_HISTORY_FILE: &str = ".fune/history.json";
/// 共有カタログの固定（`[[catalog]] git = …` の解決した commit。`fune catalog fetch`・`update` が書き、git で管理する）。
pub const LOCK_FILE: &str = "catalog.lock";
/// 共有カタログのキャッシュの置き場所（作業ディレクトリの下。`<名前>/repo.git` と `<名前>/<commit>/`）。
pub const SHARED_CATALOG_ROOT: &str = ".fune/catalogs";
/// 共有カタログのリポジトリのうち読むディレクトリ（`catalog/<ID>.toml` が品、`sources/<ID>.toml` が出典）。
pub const SHARED_CATALOG_DIRS: &[&str] = &[SHARED_ITEMS_DIR, SOURCES_DIR];
/// 共有カタログのリポジトリの品のディレクトリ。
pub const SHARED_ITEMS_DIR: &str = "catalog";
/// 読まないディレクトリ。
pub const IGNORED_DIRS: &[&str] = &["results", "exports", "target", "node_modules"];
/// 規約が読む最上位のディレクトリ（[`RESERVED_DIRS`]・[`IGNORED_DIRS`] とともに、ローカルカタログのディレクトリにはできない）
/// （`defs` は `defs/attribute`・`defs/kind` の親、`budget` は `budget/allocation.toml` の親）。
pub const PROJECT_DIRS: &[&str] = &[
    "defs",
    "budget",
    PARTS_DIR,
    MODES_DIR,
    NETS_DIR,
    HARNESS_DIR,
    CASES_DIR,
    SOURCES_DIR,
    MANEUVERS_DIR,
    CONFIGURATIONS_DIR,
    REQUIREMENTS_DIR,
    TABLES_DIR,
    TOOLS_DIR,
    CONDITIONS_DIR,
    ANALYSIS_DIR,
    VIEW_DIR,
    SHAPES_DIR,
];
/// 部品の形状ファイル（`shapes/<名前>.glb`。属性 `shape_file` が指す。表示だけに使い、追跡ファイルの集合には入れない）。
pub const SHAPES_DIR: &str = "shapes";
/// 図の配置（見た目だけ。`view/<名前>.toml`）。
pub const VIEW_DIR: &str = "view";
/// `conditions/` の直下のファイル。
pub const CONDITIONS_FILES: &[&str] = &["orbit", "launch"];

/// ファイルの役割。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileRole {
    Project,
    Allocation,
    Policy,
    Attribute(String),
    Kind(String),
    /// `dirs` はカタログのディレクトリからのディレクトリの列（置き場所だけで、ID にも参照にも入らない）
    Catalog {
        source: String,
        dirs: Vec<String>,
        id: String,
    },
    /// `dirs` は `parts/` からのディレクトリの列
    Part {
        dirs: Vec<String>,
        id: String,
    },
    Mode(String),
    Net(String),
    Harness(String),
    Case(String),
    /// `dirs` は `sources/` からのディレクトリの列（置き場所だけで、ID にも参照にも入らない）
    Source {
        dirs: Vec<String>,
        id: String,
    },
    Maneuver(String),
    Phase(String),
    Configuration(String),
    Requirement(String),
    /// `tables/<ID>.toml`
    Table(String),
    /// `tools/<ID>/tool.toml`
    Tool(String),
    /// `view/<名前>.toml`
    View(String),
    /// 規約にあるが まだ読まない（#9 用の `mission/`）か、追加の解析のコードと一緒に置いたもの
    Reserved,
    /// `conditions/orbit.toml`・`conditions/launch.toml`
    Conditions(String),
    Ground(String),
    /// `analysis/<系>.toml`（系の一覧は [`AnalysisSystem`]）
    Analysis(AnalysisSystem),
    /// 系に属さない共通解析設定。
    CommonAnalysis,
    /// 規約の外（読み飛ばす。check が warning を出す）
    Other,
}

/// ID → 役割。
type RoleOf = fn(String) -> FileRole;

/// 相対パス（`/` 区切り）の役割を決める。`catalogs` は (カタログ名, ディレクトリ) の列。
pub fn classify(rel: &str, catalogs: &[(String, String)]) -> FileRole {
    let Some(stem_path) = rel.strip_suffix(".toml") else {
        return FileRole::Other;
    };
    match rel {
        PROJECT_FILE => return FileRole::Project,
        COMMON_ANALYSIS_FILE => return FileRole::CommonAnalysis,
        ALLOCATION_FILE => return FileRole::Allocation,
        POLICY_FILE => return FileRole::Policy,
        _ => {}
    }
    if let Some(role) = catalog_role(stem_path, catalogs) {
        return role;
    }
    if let Some((dirs, id)) = split_below(stem_path, SOURCES_DIR) {
        return FileRole::Source { dirs, id };
    }
    if let Some(name) = flat_child(stem_path, ANALYSIS_DIR) {
        return name
            .parse::<AnalysisSystem>()
            .map_or(FileRole::Other, FileRole::Analysis);
    }
    if let Some(id) = tool_id(rel) {
        return FileRole::Tool(id.to_owned());
    }
    if is_tool_content(rel) {
        return FileRole::Reserved;
    }
    let flat: [(&str, RoleOf); 13] = [
        (ATTRIBUTE_DIR, FileRole::Attribute),
        (KIND_DIR, FileRole::Kind),
        (MODES_DIR, FileRole::Mode),
        (NETS_DIR, FileRole::Net),
        (HARNESS_DIR, FileRole::Harness),
        (CASES_DIR, FileRole::Case),
        (MANEUVERS_DIR, FileRole::Maneuver),
        (PHASES_DIR, FileRole::Phase),
        (CONFIGURATIONS_DIR, FileRole::Configuration),
        (REQUIREMENTS_DIR, FileRole::Requirement),
        (TABLES_DIR, FileRole::Table),
        (GROUND_DIR, FileRole::Ground),
        (VIEW_DIR, FileRole::View),
    ];
    for (dir, make) in flat {
        if let Some(id) = flat_child(stem_path, dir) {
            return make(id);
        }
    }
    if let Some(id) = flat_child(stem_path, CONDITIONS_DIR)
        && CONDITIONS_FILES.contains(&id.as_str())
    {
        return FileRole::Conditions(id);
    }
    if RESERVED_DIRS
        .iter()
        .any(|d| stem_path.starts_with(&format!("{d}/")))
    {
        return FileRole::Reserved;
    }
    if let Some(rest) = stem_path.strip_prefix("parts/") {
        let mut segments: Vec<String> = rest.split('/').map(str::to_string).collect();
        if let Some(id) = segments.pop()
            && !id.is_empty()
        {
            return FileRole::Part { dirs: segments, id };
        }
    }
    FileRole::Other
}

/// 設計のローカルカタログ（カタログ名, ディレクトリ）。[`classify`] に渡す。
pub fn local_catalogs(design: &Design) -> Vec<(String, String)> {
    let dir = |p: &String| p.trim_end_matches('/').to_string();
    let sources = design.project.catalogs.iter();
    sources
        .filter_map(|c| Some((c.name.clone(), c.path.as_ref().map(dir)?)))
        .collect()
}

/// ルートからの相対パス `rel`（`/` 区切り）が、設計として読むファイル（部品の形状ファイルを含む）か、fune が管理するファイル（固定・作業ディレクトリ）の置き場所か。
/// まだ無いファイルも含む。Op を通さない書き出しは、ここへは書かない。
pub fn is_design_file(design: &Design, rel: &str) -> bool {
    rel == LOCK_FILE
        || MANAGED_DIRS.contains(&rel.split('/').next().unwrap_or_default())
        || is_table_data(rel)
        || classify(rel, &local_catalogs(design)) != FileRole::Other
}

/// 表の数値のファイル（`tables/<ID>.csv`）か。宣言の TOML と対で読む（[`classify`] は TOML だけを見る）。
fn is_table_data(rel: &str) -> bool {
    let stem = rel.strip_suffix(".csv");
    stem.is_some_and(|stem| flat_child(stem, TABLES_DIR).is_some())
}

/// `dir/<id>`（入れ子なし）なら id。
fn flat_child(stem_path: &str, dir: &str) -> Option<String> {
    let rest = stem_path.strip_prefix(dir)?.strip_prefix('/')?;
    (!rest.is_empty() && !rest.contains('/')).then(|| rest.to_string())
}

/// 役割 → 位置を引くためのエンティティの名前。
pub fn entity_key(role: &FileRole) -> Option<EntityKey> {
    Some(match role {
        FileRole::Project => EntityKey::Project,
        FileRole::Allocation => EntityKey::Allocation,
        FileRole::Policy => EntityKey::Policy,
        FileRole::Attribute(id) => EntityKey::Attribute(id.clone()),
        FileRole::Kind(id) => EntityKey::Kind(id.clone()),
        FileRole::Catalog { source, id, .. } => {
            EntityKey::Catalog(fune_model::design::CatalogRef::new(source, id))
        }
        FileRole::Part { id, .. } => EntityKey::Part(id.clone()),
        FileRole::Mode(id) => EntityKey::Mode(id.clone()),
        FileRole::Net(id) => EntityKey::Net(id.clone()),
        FileRole::Harness(id) => EntityKey::Harness(id.clone()),
        FileRole::Case(id) => EntityKey::Case(id.clone()),
        FileRole::Source { id, .. } => EntityKey::Source(id.clone()),
        FileRole::Maneuver(id) => EntityKey::Maneuver(id.clone()),
        FileRole::Phase(id) => EntityKey::Phase(id.clone()),
        FileRole::Configuration(id) => EntityKey::Configuration(id.clone()),
        FileRole::Requirement(id) => EntityKey::Requirement(id.clone()),
        FileRole::Table(id) => EntityKey::Table(id.clone()),
        FileRole::Tool(id) => EntityKey::Tool(id.clone()),
        FileRole::View(id) => EntityKey::View(id.clone()),
        FileRole::Reserved => return None,
        FileRole::Conditions(id) => EntityKey::Setting(SettingPath::conditions(&[id])),
        FileRole::Ground(id) => EntityKey::Setting(SettingPath::conditions(&["ground", id])),
        FileRole::Analysis(system) => EntityKey::Setting(system.setting_path()),
        FileRole::CommonAnalysis => EntityKey::Setting(SettingPath::analysis_common()),
        FileRole::Other => return None,
    })
}

/// 役割 → そのファイルが書いているものの対象（読み込みの診断に付ける）。規約の外は None。
pub fn file_target(role: &FileRole) -> Option<Target> {
    Some(match role {
        FileRole::Allocation => SettingPath::budget(&[]).into(),
        FileRole::Policy => SettingPath::budget(&["policy"]).into(),
        FileRole::Attribute(id) => Target::AttributeDef { id: id.clone() },
        FileRole::Kind(id) => Target::KindDef { id: id.clone() },
        FileRole::Catalog { source, id, .. } => Target::Catalog {
            id: fune_model::design::CatalogRef::new(source, id).to_string(),
            attr: None,
        },
        FileRole::Part { id, .. } => Target::Part { id: id.clone() },
        FileRole::Mode(id) => Target::mode(id, None),
        FileRole::Net(id) => Target::net(id, None),
        FileRole::Harness(id) => Target::harness(id, None),
        FileRole::Case(id) => Target::case(id, None),
        FileRole::Source { id, .. } => Target::Source { id: id.clone() },
        FileRole::Maneuver(id) => Target::maneuver(id, None),
        FileRole::Phase(id) => Target::phase(id, None),
        FileRole::Configuration(id) => Target::configuration(id, None),
        FileRole::Requirement(id) => Target::requirement(id, None),
        FileRole::View(id) => Target::view(id, None),
        FileRole::Conditions(id) => SettingPath::conditions(&[id]).into(),
        FileRole::Ground(id) => SettingPath::conditions(&["ground", id]).into(),
        FileRole::Analysis(system) => system.setting_path().into(),
        FileRole::CommonAnalysis => SettingPath::analysis_common().into(),
        FileRole::Project => Target::Project,
        // 表と追加の解析を指す対象は無い（診断はファイルと行で示す）
        FileRole::Table(_) | FileRole::Tool(_) | FileRole::Reserved | FileRole::Other => {
            return None;
        }
    })
}

/// 製品ツリーの親から、`parts/` の下のディレクトリの列を作る。
pub fn dirs_for_parent(design: &Design, parent: Option<&NodeRef>) -> Vec<String> {
    let Some(parent) = parent else {
        return Vec::new();
    };
    let mut dirs: Vec<String> = design
        .ancestors(parent)
        .iter()
        .map(|n| n.id().to_string())
        .collect();
    dirs.reverse();
    dirs.push(parent.id().to_string());
    dirs
}

/// `parts/<dirs…>/<id>.toml`。
pub fn part_path(dirs: &[String], id: &str) -> String {
    let mut path = String::from(PARTS_DIR);
    for d in dirs {
        path.push('/');
        path.push_str(d);
    }
    format!("{path}/{id}.toml")
}

/// 部品のファイル（親の連鎖から作る）。
pub fn part_file(design: &Design, id: &str) -> Option<String> {
    let part = design.parts.get(id)?;
    Some(part_path(
        &dirs_for_parent(design, part.parent.as_ref()),
        id,
    ))
}

/// 組立品の子を置くディレクトリ（`parts/…/<id>`）。
pub fn assembly_dir(design: &Design, id: &str) -> Option<String> {
    part_file(design, id).map(|f| f.trim_end_matches(".toml").to_string())
}

/// 軌道のファイル（`conditions/orbit.toml`）。
pub fn orbit_file() -> String {
    format!("{CONDITIONS_DIR}/orbit.toml")
}

/// 打ち上げ条件のファイル（`conditions/launch.toml`）。
pub fn launch_file() -> String {
    format!("{CONDITIONS_DIR}/launch.toml")
}

/// 地上局のファイル（`conditions/ground/<ID>.toml`）。
pub fn ground_file(id: &str) -> String {
    format!("{GROUND_DIR}/{id}.toml")
}
pub fn mode_file(id: &str) -> String {
    format!("{MODES_DIR}/{id}.toml")
}
pub fn net_file(id: &str) -> String {
    format!("{NETS_DIR}/{id}.toml")
}
pub fn harness_file(id: &str) -> String {
    format!("{HARNESS_DIR}/{id}.toml")
}
pub fn case_file(id: &str) -> String {
    format!("{CASES_DIR}/{id}.toml")
}
pub fn maneuver_file(id: &str) -> String {
    format!("{MANEUVERS_DIR}/{id}.toml")
}
/// 表のデータの宣言の相対パス（`tables/<ID>.toml`）。
pub fn table_file(id: &str) -> String {
    format!("{TABLES_DIR}/{id}.toml")
}
pub fn phase_file(id: &str) -> String {
    format!("{PHASES_DIR}/{id}.toml")
}
pub fn configuration_file(id: &str) -> String {
    format!("{CONFIGURATIONS_DIR}/{id}.toml")
}
pub fn requirement_file(id: &str) -> String {
    format!("{REQUIREMENTS_DIR}/{id}.toml")
}
pub fn attribute_file(id: &str) -> String {
    format!("{ATTRIBUTE_DIR}/{id}.toml")
}
pub fn kind_file(id: &str) -> String {
    format!("{KIND_DIR}/{id}.toml")
}
/// 系の解析の設定のファイル（`analysis/<系>.toml`）。
pub fn analysis_file(system: AnalysisSystem) -> String {
    format!("{ANALYSIS_DIR}/{system}.toml")
}
pub fn view_file(name: &str) -> String {
    format!("{VIEW_DIR}/{name}.toml")
}

/// 共有カタログの commit の中身を置くディレクトリ（ルートからの相対パス。`.fune/catalogs/<名前>/<commit>`）。
pub fn shared_catalog_dir(name: &str, commit: &str) -> String {
    format!("{SHARED_CATALOG_ROOT}/{name}/{commit}")
}

/// 共有カタログの取得元の写し（bare リポジトリ。`.fune/catalogs/<名前>/repo.git`）。
pub fn shared_catalog_mirror(name: &str) -> String {
    format!("{SHARED_CATALOG_ROOT}/{name}/repo.git")
}

/// キャッシュのパスに使える名前と commit か（名前は ID の規則、commit は 16 進数。`..` などでキャッシュの外を指さない）。
pub fn is_cache_key(name: &str, commit: &str) -> bool {
    fune_model::id::validate_entity_id(name).is_ok()
        && (7..=64).contains(&commit.len())
        && commit.bytes().all(|b| b.is_ascii_hexdigit())
}

/// 設定のパス → (ファイル, ファイル内のキーの列)。区切りが空のパス・ファイルに当たらないパス・キーが空になるパスは `StoreError::SettingPath`。
pub fn setting_location(path: &SettingPath) -> Result<(String, Vec<String>), StoreError> {
    let bad = || StoreError::SettingPath {
        path: path.to_string(),
    };
    let s = &path.segments;
    let (file, keys) = match path.scope {
        SettingScope::Conditions if s.first().map(String::as_str) == Some("ground") => {
            let id = s.get(1).ok_or_else(bad)?;
            (format!("{GROUND_DIR}/{id}.toml"), &s[2.min(s.len())..])
        }
        SettingScope::Conditions => match s.split_first() {
            Some((file, rest)) if CONDITIONS_FILES.contains(&file.as_str()) => {
                (format!("{CONDITIONS_DIR}/{file}.toml"), rest)
            }
            _ => return Err(bad()),
        },
        SettingScope::Analysis if s.first().map(String::as_str) == Some(ANALYSIS_COMMON) => {
            (COMMON_ANALYSIS_FILE.to_string(), &s[1..])
        }
        SettingScope::Analysis => match s.first().map(|f| f.parse::<AnalysisSystem>()) {
            Some(Ok(system)) => (analysis_file(system), &s[1..]),
            _ => return Err(bad()),
        },
        SettingScope::Budget => match s.split_first() {
            Some((head, rest)) if head == "policy" => (POLICY_FILE.to_string(), rest),
            Some(_) => (ALLOCATION_FILE.to_string(), &s[..]),
            None => return Err(bad()),
        },
    };
    if keys.is_empty() {
        return Err(bad());
    }
    Ok((file, keys.to_vec()))
}

/// 設定のパスが書かれている位置（ファイルと行。行はキーが書かれていれば）。パスがどのファイルにも当たらなければ None。
pub fn locate_setting(design: &Design, path: &SettingPath) -> Option<fune_model::design::Loc> {
    let (file, keys) = setting_location(path).ok()?;
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    Some(design.source_map.locate_in_file(&file, &keys))
}

mod catalog;
mod source;
mod subdir;
mod tool;
use catalog::catalog_role;
pub use catalog::{CatalogLocation, catalog_item_dir, catalog_location, parse_local_catalog_path};
pub use source::{source_dir, source_file, source_path};
pub use subdir::{
    dir_below, dirs_text, file_in_dir, is_cacheable, parse_subdir, shared_sub_dir, split_below,
};
use tool::tool_id;
pub use tool::{is_tool_content, tool_file};

#[cfg(test)]
mod tests;
