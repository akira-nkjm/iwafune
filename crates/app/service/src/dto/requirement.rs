//! 要求の表示（`GET /requirements`・`GET /design` の `requirements`・`fune requirement ls`）、`fune requirement add|set` の引数
//! （`CommandText::RequirementAdd`・`RequirementSet`。読み方は `edit::requirement`）、要求適合表
//! （`GET /requirements/compliance`・`fune requirement compliance`。作り方は `requirements`）。

use super::QuantityView;
use fune_model::design::{ConstraintKind, Quantification, RequirementInput, Verification};
use sat_analysis::spec::Verdict;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// `fune requirement add|set <ID> --statement … --quantity Mass --kind at_most --value "12 kg" …` の引数（文字列のまま）。
/// 書かなかった旗（省略・null・空の文字列）は書かない。量（`"12 kg"`）・真偽・ケースの列を読むのは service。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(optional_fields = nullable)]
pub struct RequirementText {
    pub id: String,
    /// 要求の文
    pub statement: String,
    /// 英語の文
    pub statement_en: Option<String>,
    /// 短い名前
    pub label: Option<String>,
    /// 制約する量の次元名（`Mass`・`Power`・`Temperature`）
    pub quantity: String,
    /// 出典の ID
    pub source: Option<String>,
    /// 上位の要求の ID（カンマ区切り。`"R_MISSION,R_ORBIT"`）
    pub derives_from: Option<String>,
    /// `at_most` / `at_least` / `equal` / `range`
    pub kind: String,
    /// 境界の値（`"12 kg"`。`at_most`・`at_least`・`equal`）
    pub value: Option<String>,
    /// `value` の出典（JSON。`{"source":"S1","at":"p.12"}`。書かれたキーだけ）
    pub value_from: Option<String>,
    /// 許容の幅（`"0.5 K"`。`equal` だけ）
    pub tolerance: Option<String>,
    /// `tolerance` の出典（JSON）
    pub tolerance_from: Option<String>,
    /// 範囲の下限（`range` だけ）
    pub min: Option<String>,
    /// `min` の出典（JSON）
    pub min_from: Option<String>,
    /// 範囲の上限（`range` だけ）
    pub max: Option<String>,
    /// `max` の出典（JSON）
    pub max_from: Option<String>,
    /// すべてのケースで成り立つ（`"true"` / `"false"`）
    pub all_cases: Option<String>,
    /// 成り立つケース（カンマ区切り。`"hot_imaging,cold_safe"`）
    pub cases: Option<String>,
    /// 確かめる解析の ID
    pub analysis: Option<String>,
    /// その解析の判定のキー
    pub check: Option<String>,
    /// 確かめるバジェット（`mass` / `power` / `data`）
    pub budget: Option<String>,
    /// 解析の入力として与える値（`mission_duration`。制約の値が入力になる）
    pub input: Option<String>,
}

/// 制約の表示（向きと、値を整形した文）。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct ConstraintView {
    pub kind: ConstraintKind,
    /// 例: `"≤ 12.0 kg"`・`"= 20.0 degC ± 2.0 K"`・`"0.0 degC … 40.0 degC"`（書かれた単位のまま）
    pub text: String,
}

/// 要求 1 つ。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct RequirementView {
    pub id: String,
    /// 表示名（無ければ ID）
    pub label: String,
    pub statement: String,
    pub statement_en: Option<String>,
    /// 制約する量の次元名
    pub quantity: String,
    pub source: Option<String>,
    /// 上位の要求の ID（子が親を指す）
    pub derives_from: Vec<String>,
    pub constraint: ConstraintView,
    pub quantify: Quantification,
    pub verify: Verification,
    /// 解析の入力として与える値（`mission_duration`。無ければ null）
    pub input: Option<RequirementInput>,
    /// 編集の欄の初期値（`fune requirement set` に打つのと同じ文字列）
    pub text: RequirementText,
    /// 欄の名前（`RequirementText` の欄）→ 対象のパス（`requirements.R_MASS.verify.check`。診断の `DiagnosticView.path` と同じ）
    pub field_paths: BTreeMap<String, String>,
    pub file: String,
}

/// 確かめられなかった理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum NotVerifiedReason {
    /// 確かめる先が書かれていない
    NoLink,
    /// 解析・バジェットの入力が足りない（`detail` に不足の入力のパス。バジェットの上限が無いときはその旨）
    MissingInputs,
    /// 解析が失敗した（`detail` に理由）
    Failed,
    /// 解析は動いたが、その判定のキーの判定が出なかった（`detail` に出た判定のキー）
    KeyNotProduced,
    /// 確かめる先の解析かバジェットが無い、またはケースが無い（`detail` に名前）
    UnknownTarget,
    /// 要求が基準を取る判定（`design::criteria`）を確かめるのに、その要求が基準にならなかった（制約の向きか次元が宣言と合わない、
    /// 値が有限でないなど）。ほかの要求の基準や解析の既定で出た判定を、この要求の根拠にしない（`detail` に基準にならなかった理由）
    CriterionNotApplied,
    /// 自作の解析のコードを動かしていない（適合表は、頼まれなければコードを動かさない。`detail` に、使える結果が無い理由と動かし方）
    NotRun,
    /// 要求のファイル自身が読めない（`detail` にファイル名と行。制約も確かめる先も分からない）
    UnreadableFile,
    /// 解析の入力を与える要求で、確かめる先を持たない（`detail` に入力の名前。判定の対象ではない）
    DesignInput,
}

/// 値を決めた解析の判定（適合表の行・ケースが、どの判定の文かを示す。バジェットの行は判定を持たないので付かない）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DecisiveCheck {
    /// 判定の種類（`CheckView.key`。例: `"margin:s_down@TOKYO_GS"`）
    pub key: String,
    pub label: String,
    /// 英語の項目名（語彙から引いた判定だけ。null なら `label` を使う）
    pub label_en: Option<String>,
    /// 判定の持ち主の名前（`CheckView.scope`。例: モードの名前。出力の最上位なら null）
    pub scope: Option<String>,
}

/// 1 つのケースでの確かめの結果。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct ComplianceCase {
    /// 評価したケースの ID（ケースを指定せず解析の既定で評価したときは、解析が選んだケース。無ければ null）
    pub case: Option<String>,
    /// 判定（確かめられなければ null）
    pub verdict: Option<Verdict>,
    /// 確かめられなかった理由（判定があれば null）
    pub reason: Option<NotVerifiedReason>,
    /// 理由の補足。判定したときは、判定を止めなかった入力の誤り（読めなかった配分の行など。英語）
    pub detail: Option<String>,
    /// 最も悪い判定の文（解析の判定の `message`）
    pub message: Option<String>,
    /// 英語の文（語彙から引いた判定だけ）
    pub message_en: Option<String>,
    /// 評価した値（バジェットの合計。解析の判定は値を持たないので null）
    pub value: Option<QuantityView>,
    /// 文を決めた判定（解析の判定のとき。最も悪い判定の中で余裕が最も小さいもの）
    pub check: Option<DecisiveCheck>,
    /// 文を決めた判定（バジェットなら上限までの量）の余裕（小さいほど厳しい。持たなければ null）。ケースの間で比べる
    pub margin: Option<f64>,
    /// 行の値を決めたケースか（ケースが 1 つだけでも true）
    pub decisive: bool,
}

/// 適合表の 1 行（要求 1 つ）。判定は確かめたケースのうち、違反 > 確かめられない > 警告 > 良の順に最も悪いもの。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct ComplianceRow {
    pub id: String,
    pub label: String,
    pub statement: String,
    pub statement_en: Option<String>,
    pub quantity: String,
    /// 制約（要求のファイルが読めなければ null）
    pub constraint: Option<ConstraintView>,
    pub source: Option<String>,
    /// 上位の要求の ID
    pub derives_from: Vec<String>,
    pub verify: Verification,
    /// 解析の入力として与える値（`mission_duration`。無ければ null）
    pub input: Option<RequirementInput>,
    /// 判定（確かめられなければ null）
    pub verdict: Option<Verdict>,
    /// 確かめられなかった理由（`verdict` があれば null）
    pub reason: Option<NotVerifiedReason>,
    pub detail: Option<String>,
    /// 行の判定を決めたケースの文
    pub message: Option<String>,
    pub message_en: Option<String>,
    /// 行の判定を決めたケースの評価した値
    pub value: Option<QuantityView>,
    /// 行の文を決めた判定（解析の判定のとき）
    pub check: Option<DecisiveCheck>,
    /// 行の文を決めたケースの ID（`cases` の `decisive` のもの。ケースを指定していなければ解析が選んだケースか null）
    pub decisive_case: Option<String>,
    /// 行の文を決めた判定の余裕（`ComplianceCase.margin`）
    pub margin: Option<f64>,
    /// ケースごとの結果（量化の順）
    pub cases: Vec<ComplianceCase>,
}

/// 適合表の件数（判定の数え方は service だけが持つ）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ComplianceSummary {
    pub total: u32,
    pub ok: u32,
    pub warning: u32,
    pub violation: u32,
    pub not_verified: u32,
}

/// 要求適合表（`GET /requirements/compliance`）。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct ComplianceReport {
    pub rows: Vec<ComplianceRow>,
    pub summary: ComplianceSummary,
}
