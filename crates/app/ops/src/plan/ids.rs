//! 新しい ID の検査と、既存の ID の確認。**ID を検査して「使える」「ある」と答えるのはここだけ**（Op の解釈は
//! [`Record`]（レコードの種類）を渡して呼ぶ）。誤りの文は「<種類の名前> `<ID>`」で、種類ごとの名前は [`Record::what`] が持つ。
//!
//! | 問い | 関数 | 誤り |
//! |---|---|---|
//! | 新しい ID として使えるか（ID の規則と、大文字小文字を無視した一意性 `id::clash`） | [`new_id`]・[`new_among`] | 不正 / 既にある |
//! | 書く（無ければ作る）ID として使えるか（同じ綴りの既存は書き換え。大文字小文字だけが違う既存とは重ねない） | [`writable_id`] | 不正 / 既にある（綴りの違いを添える） |
//! | 既にあるときの誤り（組み込みの定義のように、集まりの外にもあるものを呼び出し側が確かめるとき） | [`already_exists`] | 既にある |
//! | 同じ綴りのものがまだ無いか（足す Op が、書き換えにならないよう先に確かめる） | [`absent`] | 既にある |
//! | 書くファイルがまだ無いか（読めなかった既存のファイルを上書きしない） | [`file_absent`] | 既にある |
//! | あるか | [`require`]・[`found`]・[`not_found`] | 無い |
//! | 部品とグループの ID（`parts/` の下のノードは同じ名前の空間） | [`new_node_id`] | 不正 / 既にある |

use crate::error::OpError;
use fune_model::Design;
use fune_model::id::{clash, validate_entity_id, validate_node_id};
use fune_store::Edits;

/// 名前のついたレコードの種類（誤りの文に出る名前と、既存の ID の集まりを決める）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Record {
    Mode,
    Net,
    Link,
    Station,
    Harness,
    Case,
    Maneuver,
    Source,
    Phase,
    Configuration,
    Requirement,
    Table,
    Part,
    Group,
    Attribute,
    Kind,
    Sequence,
    /// カタログ品（ID は `<カタログ>/<ID>` の参照）
    CatalogItem,
    /// カタログの出所（`fune.toml` の `[[catalog]]`）
    Catalog,
}

impl Record {
    /// 誤りの文に出る種類の名前（「Mode `x` not found」の `Mode`）。
    pub(super) const fn what(self) -> &'static str {
        match self {
            Record::Mode => "Mode",
            Record::Net => "Net",
            Record::Link => "Link",
            Record::Station => "Ground station",
            Record::Harness => "Harness",
            Record::Case => "Analysis case",
            Record::Maneuver => "Maneuver",
            Record::Source => "Source",
            Record::Phase => "Phase",
            Record::Configuration => "Configuration",
            Record::Requirement => "Requirement",
            Record::Table => "Table",
            Record::Part => "Part",
            Record::Group => "Group",
            Record::Attribute => "Attribute",
            Record::Kind => "Kind",
            Record::Sequence => "Sequence",
            Record::CatalogItem => "Catalog item",
            Record::Catalog => "Catalog",
        }
    }

    /// 設計にある ID の一覧。
    fn ids(self, design: &Design) -> Vec<&str> {
        fn of<'a, K: 'a, V>(
            map: &'a std::collections::BTreeMap<K, V>,
            as_str: impl Fn(&'a K) -> &'a str,
        ) -> Vec<&'a str> {
            map.keys().map(as_str).collect()
        }
        match self {
            Record::Mode => of(&design.modes, |k| k.as_str()),
            Record::Net => of(&design.nets, |k| k.as_str()),
            Record::Link => design
                .analysis
                .comm
                .iter()
                .flat_map(|c| c.links.keys().map(String::as_str))
                .collect(),
            Record::Station => of(&design.conditions.ground, |k| k.as_str()),
            Record::Harness => of(&design.harnesses, |k| k.as_str()),
            Record::Case => of(&design.cases, |k| k.as_str()),
            Record::Maneuver => of(&design.maneuvers, |k| k.as_str()),
            Record::Source => of(&design.sources, |k| k.as_str()),
            Record::Phase => of(&design.phases, |k| k.as_str()),
            Record::Configuration => of(&design.configurations, |k| k.as_str()),
            Record::Requirement => of(&design.requirements, |k| k.as_str()),
            Record::Table => of(&design.tables, |k| k.as_str()),
            Record::Part => of(&design.parts, |k| k.as_str()),
            Record::Group => of(&design.groups, |k| k.as_str()),
            Record::Attribute => of(&design.attributes, |k| k.as_str()),
            Record::Kind => of(&design.kinds, |k| k.as_str()),
            Record::CatalogItem => design.catalog.keys().map(|id| id.as_str()).collect(),
            Record::Catalog => design
                .project
                .catalogs
                .iter()
                .map(|c| c.name.as_str())
                .collect(),
            Record::Sequence => design
                .analysis
                .power
                .iter()
                .flat_map(|p| p.sequence_names())
                .collect(),
        }
    }
}

/// ID の規則（`validate_entity_id`）。
pub(super) fn valid_id(id: &str) -> Result<(), OpError> {
    validate_entity_id(id).map_err(|e| OpError::invalid(e.to_string()))
}

/// `existing` の中に大文字小文字を無視して重なるものが無い新しい ID か（ID の規則 + `id::clash`）。
/// 誤りの文は「`named` already exists」（`named` は「Catalog item `local/rw`」のような名指し）。カタログ品のように、
/// 集まりが ID だけでは決まらないものが使う。
pub(super) fn new_among<'a>(
    existing: impl Iterator<Item = &'a str>,
    id: &str,
    named: &str,
) -> Result<(), OpError> {
    valid_id(id)?;
    if clash(existing, id).is_some() {
        return Err(OpError::exists(named));
    }
    Ok(())
}

/// 新しい `record` の ID として使えるか（ID の規則と、大文字小文字を無視した一意性）。
pub(super) fn new_id(design: &Design, record: Record, id: &str) -> Result<(), OpError> {
    new_among(
        record.ids(design).into_iter(),
        id,
        &format!("{} `{id}`", record.what()),
    )
}

/// 新しいノード（部品・グループ）の ID として使えるか（ノードの規則と、部品とグループを通した一意性 `id::clash`）。
pub(super) fn new_node_id(design: &Design, id: &str) -> Result<(), OpError> {
    validate_node_id(id).map_err(|e| OpError::invalid(e.to_string()))?;
    let nodes = design
        .parts
        .keys()
        .map(|k| k.as_str())
        .chain(design.groups.keys().map(|k| k.as_str()));
    if clash(nodes, id).is_some() {
        return Err(OpError::exists(format!("ID `{id}`")));
    }
    Ok(())
}

/// 書く（無ければ作る）`record` の ID として使えるか。同じ綴りの既存のものは書き換え、大文字小文字だけが違う既存の ID とは
/// 重ねない（一意性の規則は `id::clash`）。
pub(super) fn writable_id(design: &Design, record: Record, id: &str) -> Result<(), OpError> {
    valid_id(id)?;
    let existing = record.ids(design);
    if existing.contains(&id) {
        return Ok(());
    }
    match clash(existing, id) {
        Some(other) => Err(OpError::exists(format!(
            "{} `{id}` (differs from `{other}` only in letter case)",
            record.what()
        ))),
        None => Ok(()),
    }
}

/// `record` の `id` が既にあるときの誤り。
pub(super) fn already_exists(record: Record, id: &str) -> OpError {
    OpError::exists(format!("{} `{id}`", record.what()))
}

/// 同じ綴りの `record` がまだ無いこと（足す Op が、書き換えにならないよう先に確かめる。大文字小文字の違いは [`writable_id`] が見る）。
pub(super) fn absent(design: &Design, record: Record, id: &str) -> Result<(), OpError> {
    if record.ids(design).contains(&id) {
        return Err(already_exists(record, id));
    }
    Ok(())
}

/// 足す Op が書くファイル `file` がまだ無いこと。設計に載らなかった（読めなかった）既存のファイルを、
/// 「足す」が黙って上書きしないための検査（[`absent`] は読めた ID だけを見る）。
pub(super) fn file_absent(
    edits: &Edits,
    record: Record,
    id: &str,
    file: &str,
) -> Result<(), OpError> {
    if edits.exists(file) {
        return Err(OpError::exists(format!(
            "{} `{id}` (file `{file}` exists but could not be read; fix or delete it first)",
            record.what()
        )));
    }
    Ok(())
}

/// `record` の `id` が無いときの誤り。
pub(super) fn not_found(record: Record, id: &str) -> OpError {
    OpError::not_found(format!("{} `{id}`", record.what()))
}

/// `record` の `id` があること。
pub(super) fn require(design: &Design, record: Record, id: &str) -> Result<(), OpError> {
    if record.ids(design).contains(&id) {
        Ok(())
    } else {
        Err(not_found(record, id))
    }
}

/// 引いた結果（`design.cases.get(id)` など）が無ければ、`record` の `id` が無い誤りにする。
pub(super) fn found<T>(value: Option<T>, record: Record, id: &str) -> Result<T, OpError> {
    value.ok_or_else(|| not_found(record, id))
}
