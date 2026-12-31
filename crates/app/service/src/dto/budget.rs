//! バジェットの API の型（`GET`・`POST /budgets/{kind}`、`fune budget`）。

use super::{FillRatio, QuantityView};
use fune_model::design::BudgetKind;
use fune_ops::Op;
use fune_projection::MissingInput;
use sat_analysis::spec::Verdict;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// バジェットの依頼（`POST /budgets/{kind}`、`fune budget <kind> --case <ID> --ops <file>`）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct BudgetRequest {
    /// 解析ケースの ID（`cases/<ID>.toml`）。電力はケースのモードで、データ量はケースのモードだけで数える。
    /// 省略すると既定（電力は合計が最大のモード、データ量は `analysis.power.mode_share` の割合）。`GET` は省略と同じ
    pub case: Option<String>,
    /// 保存していない編集。書き込まずに当てた設計で数える（空なら保存済みの設計。`GET` と同じ）
    pub ops: Vec<Op>,
}

/// 1 種類のバジェット（配分 `budget/allocation.toml` と現状の比較）。
/// 入力が足りなければ `missing` に並べ、数えられなかった欄（`total`・`margin`・`verdict`・`rows`・`modes`・`propellant`）は空にする（解析と同じくエラーにしない）。
/// 質量の `total`・`margin`・`verdict`・`fill` は乾燥（部品とハーネスの暫定見積もり。推薬を含まない）の値で、推薬込みは `propellant`。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct BudgetView {
    pub kind: BudgetKind,
    /// このバジェットを見せる系（質量 → 構造・電力 → 電源・データ量 → C&DH。`query::settings::budget_system`）
    pub system: sat_analysis::spec::System,
    /// 例: `"質量"`
    pub label: String,
    /// 英語の見出し（例: `"Mass"`）
    pub label_en: Option<String>,
    /// 依頼で指定した解析ケース
    pub case: Option<String>,
    /// 上限（未設定なら null）
    pub limit: Option<QuantityView>,
    /// 上限を決めた要求の ID（`verify.budget` がこの種類で、最も厳しいもの。上限は要求だけが持つ）
    pub limit_requirement: Option<String>,
    /// システムマージン（比。`si` が 0〜1 の値、`display` が `"10.0 %"`。配分が無ければ 0）
    pub system_margin: QuantityView,
    /// 成長余裕込みの合計（入力が足りなければ null。質量は乾燥の合計）
    pub total: Option<QuantityView>,
    /// 上限 ×（1 − システムマージン）− 合計
    pub margin: Option<QuantityView>,
    /// 判定（入力か上限が無ければ null）
    pub verdict: Option<Verdict>,
    /// 塗りの比（合計 / 上限。上限か合計が無ければ null）
    pub fill: Option<FillRatio>,
    /// 見出しに出す合計（質量で推薬を数えたときは推薬込み、それ以外は上の `total`・`margin`・`verdict`・`fill` と同じ値）。
    /// 合計を数えられなかったときは null。どちらを見出しにするかはここで決め、画面は並べるだけ
    pub headline: Option<BudgetHeadline>,
    /// 行（系や配分された部品）
    pub rows: Vec<BudgetRow>,
    /// 電力のモードごとの行（電力のときだけ。ほかは空）。`node` はモード ID、`allocated` はシステム余裕を
    /// 引いた使用可能量、`margin` と `verdict` は全体と同じ集計・判定。
    pub modes: Vec<BudgetRow>,
    /// 質量の推薬（質量のときだけ。ほかの種類と、部品を数えられなかったときは null）
    pub propellant: Option<BudgetPropellant>,
    /// データ量の計算で使った保持期間。データ量以外と、数えられなかったときは null。
    pub retention: Option<QuantityView>,
    /// ハーネスの質量の暫定見積もり（質量のときだけ）。記録から数えた質量より大きいときに使い、乾燥と推薬込みの合計に含む。
    /// 使わなかったときは null。
    pub harness_allowance: Option<QuantityView>,
    /// 記録したハーネス（`harness/`）から数えた質量（質量のときだけ。記録が無ければ null）
    pub harness_records: Option<BudgetHarnessRecords>,
    /// 値を計算した解析（例: `"structure.mass_properties"`）
    pub analysis: String,
    /// 計算に使ったモード（電力・データのとき）
    pub mode: Option<String>,
    /// 足りない入力（解析の `missing` と同じ形）。空でなければ合計と行は無い
    pub missing: Vec<MissingInput>,
    /// 値が無くて合計に数えなかった部品（質量なら `mass` が無い部品、電力ならモードの割り当てが無いか電力の値が無い部品）。
    /// 合計・判定は数えた部品だけの値で、これらを 0 とみなしてはいない。`missing`（解析の入力が足りず合計が無い）とは別
    pub uncounted: Vec<BudgetUncounted>,
    pub notes: Vec<String>,
}

/// バジェットに数えなかった部品 1 件（`BudgetView.uncounted`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BudgetUncounted {
    /// 部品 ID
    pub part: String,
    /// 表示名（無ければ ID）
    pub label: String,
    /// 数えなかったモードの ID（電力のとき。質量・データ量は空）
    pub modes: Vec<String>,
}

/// 記録したハーネスから数えた質量（`BudgetView.harness_records`）。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct BudgetHarnessRecords {
    /// 数えられた線の質量の合計（長さ × 線密度 × 芯数。成長余裕は掛けない）
    pub mass: QuantityView,
    /// 合計にこの質量を使ったか（false なら `harness_allowance` のほうが大きいか、数えられた線が無い）
    pub used: bool,
    /// 値が書かれていなくて数えられなかった線（0 とはみなしていない）
    pub uncounted: Vec<BudgetHarnessUncounted>,
}

/// 質量を数えられなかったハーネス 1 本。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BudgetHarnessUncounted {
    /// ハーネスの ID
    pub harness: String,
    /// 表示名（無ければ ID）
    pub label: String,
    /// 書かれていない入力（`length`・`wire`・`linear_density`）
    pub needs: Vec<String>,
}

/// バジェットの 1 行。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct BudgetRow {
    /// 系か部品の ID（電力のモードの行はモード ID）。どの配分の行にも系にも属さない部品を
    /// まとめた「その他」の行は null（文言は CLI と Web が作る）
    pub node: Option<String>,
    /// 表示名（無ければ ID。「その他」の行は null）
    pub label: Option<String>,
    /// 英語の系の表示名
    pub label_en: Option<String>,
    /// 行の系（モードと「その他」は None）
    pub system: Option<sat_analysis::spec::System>,
    /// 成長余裕を含まない現状の値
    pub current: QuantityView,
    /// 成長余裕込み
    pub with_growth: QuantityView,
    pub allocated: Option<QuantityView>,
    /// 配分 − 成長余裕込み
    pub margin: Option<QuantityView>,
    /// 判定（配分が無い行は判定しないので null。合計の `BudgetView.verdict` と同じ扱い）
    pub verdict: Option<Verdict>,
    /// 塗りの比（成長余裕込み / 配分。配分が無ければ null）
    pub fill: Option<FillRatio>,
}

/// 質量のバジェットの推薬（`BudgetView.propellant`）。値は推進系の解析 `propulsion.propellant` の積む推薬
/// （マージン込みで使う分 + 残る分）だけから取る。推薬は成長余裕を掛けず、乾燥の部品に足して上限と比べる
/// （集計と判定は乾燥と同じ `sat_analysis::budget::budget_rollup`）。数えなかったときは理由を構造で返す（文言は CLI と Web）。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum BudgetPropellant {
    /// 推薬を数えた
    Counted {
        /// 値を計算した解析（`"propulsion.propellant"`）
        analysis: String,
        /// 積む推薬
        loaded: QuantityView,
        /// 推薬込み（wet）の合計・余裕・判定・塗りの比
        wet: Box<BudgetTotal>,
        /// タンクごとの積む推薬と容積の余裕（`propulsion.propellant` の `tanks`。入力のタンクの順。タンクが無ければ省略。合計は `loaded`）
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(optional, as = "Option<Vec<BudgetPropellantTank>>")]
        tanks: Vec<BudgetPropellantTank>,
        /// `loaded` に入っていない、RCS でのアンロードの推薬（`propulsion.propellant` の `uncounted_load`。無ければ省略）。
        /// あれば、推薬込みの合計は上限に収まっていても適合（`ok`）にせず警告にし、要求は未確認にする
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        uncounted_unloading: Option<sat_analysis::budget::UncountedUnloading>,
    },
    /// 推進系が無い（マヌーバも推進系の部品も無い）ので数えない
    NoPropulsion,
    /// 推進系の入力が足りないので数えない（解析の `missing` と同じ形）
    Missing { missing: Vec<MissingInput> },
    /// 推進系の解析が通らなかったので数えない
    Failed {
        /// 解析の誤りの文
        message: String,
    },
}

/// 質量のバジェットの推薬のうちタンク 1 つの分（`BudgetPropellant::Counted.tanks`）。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct BudgetPropellantTank {
    /// タンクの部品の ID
    pub id: String,
    /// 推薬の名前
    pub propellant: Option<String>,
    /// このタンクに積む推薬（マヌーバとアンロードの分）
    pub loaded: QuantityView,
    /// タンクに入れられる推薬の質量（容積 × 密度。密度が無ければ null）
    pub capacity: Option<QuantityView>,
    /// 容積の余裕（比。`display` は `"10.0 %"`。判定できなければ null）
    pub margin: Option<QuantityView>,
}

/// 見出しの合計がどちらの合計か（`BudgetHeadline.basis`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum BudgetBasis {
    /// 乾燥（推薬を含まない。質量以外のバジェットも）
    Dry,
    /// 推薬込み（質量で推薬を数えたとき）
    Wet,
}

/// バジェットの見出しの合計（`BudgetView.headline`）。質量で推薬を数えたときは推薬込み（打ち上げの質量）、それ以外は乾燥。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct BudgetHeadline {
    /// どちらの合計か
    pub basis: BudgetBasis,
    /// 合計・余裕・判定・塗りの比
    pub total: BudgetTotal,
}

/// 合計と上限の比較（推薬込みの合計など）。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct BudgetTotal {
    /// 成長余裕込みの合計（推薬には成長余裕を掛けない）
    pub total: QuantityView,
    /// 上限 ×（1 − システムマージン）− 合計（上限が無ければ null）
    pub margin: Option<QuantityView>,
    /// 判定（上限が無ければ null）
    pub verdict: Option<Verdict>,
    /// 塗りの比（合計 / 上限。上限が無ければ null）
    pub fill: Option<FillRatio>,
}

impl BudgetView {
    /// 合計に足した、記録したハーネスの質量（暫定見積もりを使ったか、数えられた線が無ければ None）。
    pub fn recorded_harness(&self) -> Option<&QuantityView> {
        let records = self.harness_records.as_ref()?;
        records.used.then_some(&records.mass)
    }

    /// 質量が分からず、暫定見積もりにも含まれていないハーネス（合計が小さく出ている）。
    pub fn harness_gap(&self) -> &[BudgetHarnessUncounted] {
        match &self.harness_records {
            Some(r) if self.harness_allowance.is_none() => &r.uncounted,
            _ => &[],
        }
    }
}
