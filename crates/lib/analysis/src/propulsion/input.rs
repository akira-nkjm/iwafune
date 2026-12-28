//! 推進系の解析の共通の入力と列挙。モデル化の既定値もここに置く。

use crate::aocs::RwUnloadingInput;
use crate::aocs::thrusters::ensure_thrust_and_isp;
use crate::spec::{AnalysisError, ensure_fraction};
use sat_astro::ephem::CentralBody;
use sat_astro::force::thrust::ThrustSteering;
use sat_astro::orbit::OrbitSpec;
use sat_astro::time::Epoch;
use sat_units::typed::{
    Angle, Force, Fraction, Impulse, Length, Mass, MassDensity, Power, Qty, Time, Velocity, Volume,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// ΔV のマージンの既定値（合計 ΔV に対する割合）。概念設計の ΔV の内訳表に 5〜10 % の余裕を見込む
/// 概念設計の慣例の保守側。`analysis.propulsion.dv_margin` で変える。
pub const DEFAULT_DV_MARGIN: f64 = 0.10;

/// 使い切れずに残る推薬の既定の割合（使う推薬に対する割合。配管・タンクに残る分）。
/// 残留に 2〜3 % を見込む慣例の保守側。`analysis.propulsion.residual_fraction` で変える。
pub const DEFAULT_RESIDUAL_FRACTION: f64 = 0.03;

/// タンクの容積の余裕がこれ未満なら警告（容積の比の余裕 `ratio_margin`）。
pub const TANK_MARGIN_WARNING: f64 = 0.10;

/// 書いた搭載量の、必要な量（使う推薬 × (1 + 残る割合)）に対する余裕（搭載量 / 必要 − 1）がこれ未満なら警告
/// （負なら推薬が足りない違反）。`TANK_MARGIN_WARNING` はタンクの容積の余裕、これは推薬の残りの余裕。
pub const PROPELLANT_MARGIN_WARNING: f64 = 0.10;

/// 定格（総インパルス・累積噴射時間・噴射回数）に対する余裕がこれ未満なら警告。
pub const RATING_MARGIN_WARNING: f64 = 0.25;

/// 推力を入れた数値伝播（`propagated`）の制御の刻みの既定値 [s]。噴射の有無と面外の向きをこの刻みで決める
/// （LEO の 1 周 ~95 分の 1/100 程度。日照の境目の誤差は 1 回あたりこの刻み以内）。
pub const DEFAULT_CONTROL_STEP_S: f64 = 60.0;

/// 数値伝播の上限の時間を、Edelbaum の見積もり（噴き続けた時間）の何倍にするか（日照だけ・デューティの分を割ったうえで）。
pub const PROPAGATION_TIME_FACTOR: f64 = 3.0;

/// 日照中だけ噴くときに上限の時間に掛ける倍率（LEO で日照は 1 周の 6 割前後なので、その逆数より大きい 2）。
pub const SUNLIT_ONLY_TIME_FACTOR: f64 = 2.0;

/// ΔV の区分（内訳表の行）。綴りは設計データの `category` と同じ（projection の対応とテストで一致を確かめる）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DvCategory {
    /// 軌道投入・軌道上昇
    Insertion,
    /// 軌道維持
    StationKeeping,
    /// RW のアンロード
    Unloading,
    /// 廃棄（デオービット）
    Deorbit,
    /// その他
    Other,
}

impl DvCategory {
    /// 内訳表の並び。
    pub const ALL: [Self; 5] = [
        Self::Insertion,
        Self::StationKeeping,
        Self::Unloading,
        Self::Deorbit,
        Self::Other,
    ];
}

/// 遷移の計算の段階。綴りは設計データの `method` と同じ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TransferMethod {
    /// インパルスの噴射（ホーマン・平面変更・バイエリプティック・天体間のパッチドコニック）
    Impulsive,
    /// 化学推進の有限噴射（インパルスの ΔV に重力・向きの損失の近似を足す）
    FiniteBurn,
    /// 電気推進の連続噴射（Edelbaum の式）
    LowThrust,
    /// 推力を入れた数値伝播（日照だけ・デューティ・推力の向きが効く）
    Propagated,
}

/// 目標の軌道（変えたい要素だけ。書かない要素は前の軌道のまま）。`body` を書くと、その天体を回る軌道への
/// パッチドコニックの遷移（`sat_astro::transfer::patched_conic`）になり、高度はその天体の半径から数える。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OrbitTarget {
    /// 目標の中心天体（前の軌道の中心天体と違えば天体間の遷移。書かなければ同じ天体）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub body: Option<CentralBody>,
    /// 円軌道の高度（近地点と遠地点の両方）
    #[serde(default)]
    pub altitude: Option<Qty<Length>>,
    /// 近地点の高度
    #[serde(default)]
    pub perigee_altitude: Option<Qty<Length>>,
    /// 遠地点の高度
    #[serde(default)]
    pub apogee_altitude: Option<Qty<Length>>,
    /// 傾斜角
    #[serde(default)]
    pub inclination: Option<Qty<Angle>>,
}

/// 日付つきの遷移の出発の噴射を行うもの。綴りは設計データの `departure_by` と同じ（projection の対応とテストで一致を確かめる）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DepartureProvider {
    /// 衛星が駐車軌道から出発する
    #[default]
    Spacecraft,
    /// 打ち上げ機が出発の漸近線まで送る（衛星は出発の噴射を数えない）
    Launcher,
}

/// 日付つきの遷移の途中の惑星のスイングバイ 1 回（`DatedTransferInput::flybys`。`sat_astro::transfer::flyby`）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FlybyInput {
    /// 通過する天体（出発・到着の天体と同じ親を回る惑星）
    pub body: CentralBody,
    /// 通過の日
    pub date: Epoch,
    /// 近点の高度の下限（天体の赤道半径から。省略は天体の種類ごとの慣例の既定。慣例の無い天体は不足入力）
    #[serde(default)]
    pub min_altitude: Option<Qty<Length>>,
    /// 近点の噴射（入りと出の超過速度の大きさの差）をこのマヌーバのスラスタが行う（ΔV・推薬に数える）。`false` なら数えず警告
    pub powered: bool,
}

/// 日付つきの惑星間遷移の日付（`target.body` があるときだけ。日付があれば天体間の ΔV は両端の天体の
/// その日の位置からの Lambert で求め、無ければホーマンのパッチドコニック）。UTC/TT/TDB は区別しない。
/// 途中の通過（`flybys`）があれば、前後の天体の組ごとの Lambert の弧をつなぐ。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DatedTransferInput {
    /// 出発の日
    pub departure: Epoch,
    /// 到着の日（出発より後）
    pub arrival: Epoch,
    /// 出発の噴射を行うもの（省略は衛星）
    #[serde(default)]
    pub departure_by: DepartureProvider,
    /// 途中のスイングバイ（日付の順。省略は 1 本の弧）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<FlybyInput>>"))]
    pub flybys: Vec<FlybyInput>,
}

/// マヌーバ 1 つ（実行の順に並べる）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ManeuverInput {
    pub id: String,
    pub category: DvCategory,
    pub method: TransferMethod,
    /// 使うスラスタ（[`PropulsionThruster::id`]）。無ければ ΔV だけを出し、推薬は求めない
    #[serde(default)]
    pub thruster: Option<String>,
    #[serde(default)]
    pub target: OrbitTarget,
    /// バイエリプティック遷移の中間の遠地点の高度（インパルス・有限噴射のときだけ使う）
    #[serde(default)]
    pub via_altitude: Option<Qty<Length>>,
    /// 直接書いた ΔV（軌道修正・軌道維持・マージンなどの余裕。軌道は変えず、`target` などから ΔV を計算しない。
    /// 計算の段階はインパルスか低推力）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub delta_v: Option<Qty<Velocity>>,
    /// 書かれているが粗い段階では効かない制約のキー（`sunlit_only`・`mode` など。結果に無視したことを書く）
    #[serde(default)]
    pub ignored_constraints: Vec<String>,
    /// 数値伝播（`propagated`）で効く制約
    #[serde(default, skip_serializing_if = "ThrustConstraints::is_default")]
    pub thrust: ThrustConstraints,
    /// 日付つきの惑星間遷移（`target.body` が兄弟の天体か、親子の天体（地球 ⇄ 月）のときだけ）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub transfer: Option<DatedTransferInput>,
}

/// 数値伝播（`propagated`）で効く制約。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ThrustConstraints {
    /// 日照中だけ噴射する（日照の判定は `spec::SUNLIT_THRESHOLD`）。省略は噴射を日照に限らない
    #[serde(default)]
    pub sunlit_only: Option<bool>,
    /// 噴射するモード（電力収支 `power.thrust_balance` が使う）
    #[serde(default)]
    pub mode: Option<String>,
    /// デューティ（省略で 1）
    #[serde(default)]
    pub duty: Option<Fraction>,
    /// 推力の向き（既定は接線方向）
    #[serde(default)]
    pub steering: ThrustSteering,
}

impl ThrustConstraints {
    /// 何も書かれていないか（入力の JSON に書かない）。
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }

    /// 日照中だけ噴射するか（省略は `false` = 日照に限らない）。出力の `sunlit_only` に載る。
    pub fn sunlit_only(&self) -> bool {
        self.sunlit_only.unwrap_or(false)
    }

    /// デューティ（既定値込み。0 より大きく 1 以下でなければ誤り）。
    pub fn duty(&self) -> Result<f64, AnalysisError> {
        let d = self.duty.map_or(1.0, Fraction::value);
        if d > 0.0 && d <= 1.0 {
            Ok(d)
        } else {
            Err(AnalysisError::InvalidInput(format!(
                "Duty must be greater than 0 and at most 1 ({d})"
            )))
        }
    }
}

/// 推進系のスラスタ 1 本。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PropulsionThruster {
    pub id: String,
    pub thrust: Qty<Force>,
    pub isp: Qty<Time>,
    /// 推薬の名前（タンクの `propellant` と突き合わせる）
    #[serde(default)]
    pub propellant: Option<String>,
    /// 最小インパルスビット（表示だけ）
    #[serde(default)]
    pub min_impulse_bit: Option<Qty<Impulse>>,
    /// 定格の総インパルス
    #[serde(default)]
    pub rated_total_impulse: Option<Qty<Impulse>>,
    /// 定格の累積噴射時間
    #[serde(default)]
    pub rated_firing_time: Option<Qty<Time>>,
    /// 定格の噴射回数
    #[serde(default)]
    pub rated_firings: Option<u32>,
    /// 噴射中の消費電力（表示だけ。電力の収支はモードで数える）
    #[serde(default)]
    pub firing_power: Option<Qty<Power>>,
}

impl PropulsionThruster {
    /// 推力と比推力が正か調べ、有効排気速度 [m/s] を返す。
    pub(super) fn exhaust_velocity(&self) -> Result<f64, AnalysisError> {
        ensure_thrust_and_isp(&self.id, self.thrust.value(), self.isp.value())?;
        Ok(sat_astro::rocket::exhaust_velocity(self.isp.value()))
    }
}

/// 推薬のタンク 1 つ。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PropellantTank {
    pub id: String,
    /// タンクの容積（推薬を入れられる容積）
    pub volume: Qty<Volume>,
    /// 推薬の名前
    #[serde(default)]
    pub propellant: Option<String>,
    /// 推薬の密度（無ければ容積の判定をしない）
    #[serde(default)]
    pub density: Option<Qty<MassDensity>>,
    /// 書いた搭載量（推薬の質量）。書いたタンクがあれば、マヌーバの列はその合計から始まる（[`super::load`]）。書かなければ
    /// 必要な量を積む
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub loaded: Option<Qty<Mass>>,
}

/// RCS でのアンロードの 1 区間（フェーズ 1 つ。フェーズが無い設計や、どのフェーズにも期間が無い設計はミッション期間の 1 区間）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct UnloadingLeg {
    /// フェーズの ID（ミッション期間の区間は `None`）
    pub phase: Option<String>,
    /// そのフェーズの軌道・姿勢則・形態での `aocs.rw_unloading` の入力
    pub rw_unloading: RwUnloadingInput,
    /// 区間の長さ（フェーズの `duration`、またはミッション期間。無ければ足さずに区間だけ並べる）
    pub duration: Option<Qty<Time>>,
}

/// RCS でのアンロードの ΔV・推薬を足すための入力（区間ごとの `aocs.rw_unloading` の入力と長さ）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct UnloadingInput {
    /// 区間（フェーズの並びの順）
    pub legs: Vec<UnloadingLeg>,
}

/// アンロードの ΔV を足さなかった理由。**文は持たない**（service の語彙が引く）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum UnloadingNote {
    /// AOCS に RCS のスラスタが無い
    NoRcs,
    /// `aocs.rw_unloading` の入力が足りない
    UnloadingInputsMissing,
    /// 区間の長さが無い（どのフェーズにも期間が無く、ミッション期間も無い）
    NoMissionDuration,
    /// RCS では捨てられない（期間のあるどの区間でも、捨てる向きのスラスタが無いなど）
    NotUnloadable,
}

/// 推進系の解析の入力（4 つの解析で共通）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PropulsionInput {
    /// 最初のマヌーバの前の軌道
    pub initial_orbit: OrbitSpec,
    /// 推薬を除いた機体の質量（ドライ）
    pub dry_mass: Qty<Mass>,
    pub thrusters: Vec<PropulsionThruster>,
    pub tanks: Vec<PropellantTank>,
    /// スラスタが推薬を取るタンク（スラスタの部品の ID → タンクの部品の ID。マヌーバのスラスタも、RCS でのアンロードで噴射する
    /// スラスタも同じ表を引く）。載っていないスラスタは、同じ推薬のタンクから取る（書かなければこれまでと同じ結果）
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<BTreeMap<String, String>>"))]
    pub thruster_tanks: BTreeMap<String, String>,
    /// 実行の順に並べたマヌーバ
    pub maneuvers: Vec<ManeuverInput>,
    /// ΔV のマージン（既定 [`DEFAULT_DV_MARGIN`]）
    #[serde(default)]
    pub dv_margin: Option<Fraction>,
    /// 残る推薬の割合（既定 [`DEFAULT_RESIDUAL_FRACTION`]）
    #[serde(default)]
    pub residual_fraction: Option<Fraction>,
    /// RCS でのアンロード（`propulsion.dv_budget` だけが使う）
    #[serde(default)]
    pub unloading: Option<UnloadingInput>,
    /// アンロードを足さない理由（`unloading` が無いとき）
    #[serde(default)]
    pub unloading_note: Option<UnloadingNote>,
    /// タンクを名指す RCS のスラスタの部品の ID（役割 `thruster`。マヌーバにも使うものを含む）。空なら、`thruster_tanks` のスラスタのうち
    /// `thrusters` に無いものとみなす
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<String>>"))]
    pub rcs_with_tank: Vec<String>,
}

impl PropulsionInput {
    /// ΔV のマージン（既定値込み）。
    pub fn dv_margin(&self) -> Result<f64, AnalysisError> {
        let m = self.dv_margin.map_or(DEFAULT_DV_MARGIN, Fraction::value);
        crate::spec::ensure_non_negative("ΔV margin", m)?;
        Ok(m)
    }

    /// 残る推薬の割合（既定値込み）。
    pub fn residual_fraction(&self) -> Result<f64, AnalysisError> {
        let r = self
            .residual_fraction
            .map_or(DEFAULT_RESIDUAL_FRACTION, Fraction::value);
        ensure_fraction("Remaining propellant fraction", r)?;
        Ok(r)
    }

    /// タンクを名指す RCS のスラスタ（[`Self::rcs_with_tank`]。空のときの決め方もここ）。
    pub(super) fn rcs_tank_users(&self) -> Vec<&str> {
        if !self.rcs_with_tank.is_empty() {
            return self.rcs_with_tank.iter().map(String::as_str).collect();
        }
        self.thruster_tanks
            .keys()
            .filter(|id| !self.thrusters.iter().any(|t| &t.id == *id))
            .map(String::as_str)
            .collect()
    }

    /// マヌーバのスラスタ（無ければ `None`。ID が一覧に無ければ `InvalidInput`）。
    pub(super) fn thruster_of(
        &self,
        m: &ManeuverInput,
    ) -> Result<Option<&PropulsionThruster>, AnalysisError> {
        let Some(id) = &m.thruster else {
            return Ok(None);
        };
        self.thrusters
            .iter()
            .find(|t| &t.id == id)
            .map(Some)
            .ok_or_else(|| {
                AnalysisError::InvalidInput(format!("Maneuver {} has no thruster {id}", m.id))
            })
    }
}
