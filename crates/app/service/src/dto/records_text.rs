//! 通信の回線・解析ケース・ローカルのカタログ・プロジェクトの編集に打った引数（文字列のまま。`CommandText::{LinkAdd, CaseSet, CatalogLocalAdd, ProjectSet, SourceSet, HarnessSet}`）。
//! 読み方は `edit::{link, case, catalog, project, source, harness}`（CLI の引数も GUI の欄もそこを通る）。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `fune link add <ID> --direction down --part STX --band s_band` の引数（`analysis/comm.toml` の `[link.<ID>]`。読み込める最小の 3 つ）。
/// 前後の空白は除く。向きは `down` / `up`。部品・帯域の実在は適用のときの検査が見る。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(optional_fields = nullable)]
pub struct LinkAddText {
    pub id: String,
    /// `down`（下り）か `up`（上り）
    pub direction: String,
    /// 衛星側の送受信機の部品 ID
    pub part: String,
    /// 地上局側の帯域（`conditions/ground/<ID>.toml` の `[link.<帯域>]`）
    pub band: String,
    /// 回線のデータレート（単位付きの文字列）
    pub data_rate: Option<String>,
}

/// `fune catalog source add-local <名前> --path <ディレクトリ>` の引数（fune.toml にこのプロジェクトの中のカタログを足す）。
/// 前後の空白は除く。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct CatalogLocalAddText {
    /// カタログの名前（品は `<名前>/<ID>` で入る）
    pub name: String,
    /// プロジェクトの中のディレクトリ（`catalog`・`vendor/parts`）
    pub path: String,
}

/// `fune project set <フィールド> <値>`・`fune project unset <フィールド>` の引数（`fune.toml` の `[project]`）。
/// `field` は `name` か `label`。`value` が無い（省略・null・空）と消す（`label` だけ。`name` は消せない）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(optional_fields = nullable)]
pub struct ProjectSetText {
    pub field: String,
    pub value: Option<String>,
}

/// `fune case set <ID> --label … --mode … --beta "60 deg" --orbits 5 …` の引数（`cases/<ID>.toml`。文字列のまま）。
/// 書かなかった旗（省略・null・空の文字列）は書かない（ケースを丸ごと置き換えるので、書かない欄は無くなる）。
/// 量・周回数・時刻・`side` の綴りを読むのは service（`edit::case`）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(optional_fields = nullable)]
pub struct CaseSetText {
    pub id: String,
    pub label: Option<String>,
    pub description: Option<String>,
    /// 解析するモードの ID
    pub mode: Option<String>,
    /// フェーズの ID（`phases/<ID>.toml`）
    pub phase: Option<String>,
    /// 不確かさのどちら側を読むか（`nominal` / `min` / `max`）
    pub side: Option<String>,
    /// 熱の環境条件の名前（`analysis/thermal.toml` の `[case.<名前>]`）
    pub thermal_case: Option<String>,
    /// β 角（`"60 deg"`）
    pub beta: Option<String>,
    /// 時系列で回す周回数（正の整数）
    pub orbits: Option<String>,
    /// 太陽からの距離（`"0.7 AU"`）
    pub sun_distance: Option<String>,
    /// 解析を始める時刻（ISO 8601）
    pub epoch: Option<String>,
}

/// `fune source set <ID> --kind datasheet --ref … --distribution public …` の引数（`sources/<ID>.toml`。文字列のまま）。
/// 前後の空白は除く。`kind` と `distribution` の綴りを読むのは service（`edit::source`）。書かなかった欄（省略・null・空）は書かない。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(optional_fields = nullable)]
pub struct SourceSetText {
    pub id: String,
    /// `placeholder` / `judgement` / `analysis` / `datasheet` / `measured`
    pub kind: String,
    pub label: Option<String>,
    /// 参照（URL・リポジトリ内のパス・文書番号）
    pub reference: Option<String>,
    pub revision: Option<String>,
    pub retrieved: Option<String>,
    pub sha256: Option<String>,
    /// `public` / `on_request` / `restricted`
    pub distribution: Option<String>,
    pub date: Option<String>,
    pub by: Option<String>,
    pub note: Option<String>,
    /// 新しい出典を置く `sources/` の下のディレクトリ
    pub subdir: Option<String>,
}

/// `fune harness set <ID> --from PCDU.OUT3 --to RW_X.PWR --nets 5V,GND …` の引数（`harness/<ID>.toml`。文字列のまま）。
/// 前後の空白は除く。ポート・長さの綴りと、ネットのカンマ区切りを読むのは service（`edit::harness`）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(optional_fields = nullable)]
pub struct HarnessSetText {
    pub id: String,
    pub label: Option<String>,
    /// 片端のポート（`PCDU.OUT3`）
    pub from: String,
    /// もう片端のポート（`RW_X.PWR`）
    pub to: String,
    /// 運ぶネット（カンマ区切り）
    pub nets: Option<String>,
    /// 線材（カタログ品）
    pub wire: Option<String>,
    pub cores: Option<u32>,
    /// 長さ（`"0.35 m"`）
    pub length: Option<String>,
}

/// `fune catalog add <品> --kind … --maturity …` の引数（品の ID はカタログ名を省いてよい）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(optional_fields = nullable)]
pub struct CatalogAddText {
    pub id: String,
    pub kind: String,
    pub label: Option<String>,
    pub label_en: Option<String>,
    /// `off_the_shelf` / `modified` / `new`
    pub maturity: Option<String>,
    /// 部品の ID（その部品の値を写して作る）
    pub from_part: Option<String>,
    /// 置き先のディレクトリ
    pub subdir: Option<String>,
}
