//! 解析の共通の型。**解析の trait・エラー・時系列・区間・判定の型はここだけで定義する。**
//!
//! 時系列の集計の部品（日照の判定・周回の切り出しと平均・時間の割合・最長の区間・期間不足の扱い）は子の `orbit` に置き、ここで再公開する。
//! **解析は表示名を持たない**: 時系列は種類（[`ChannelKind`]）と対象の ID、列挙は値の綴りだけを返し、日本語・英語の表示名は service が引く。

use sat_astro::timeline::CasterWindows;
use sat_units::typed::{Fraction, NamedKind};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

mod check;
pub use check::{Check, margin_order};

mod area;
pub use area::{AnalysisArea, ConditionTopic, System};

/// 定常か時系列か。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum AnalysisKind {
    Steady,
    TimeSeries,
}

/// 解析の説明（一覧の表示と `describe` に使う）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AnalysisInfo {
    /// 例: `"power.energy_balance"`
    pub id: String,
    pub title: String,
    /// 英語の題名（GUI の英語表示）
    pub title_en: String,
    pub area: AnalysisArea,
    pub kind: AnalysisKind,
    pub description: String,
    /// 英語の説明（GUI の英語表示）
    pub description_en: String,
}

/// 出力と、頼まれたときだけ付く重い任意の出力（`Analysis::run_detailed`）。
/// `detail` は JSON（型は `Analysis::DETAIL_TYPE`）。共通の置き場なので、メッシュ上の場など次の解析も同じ仕組みを使う。
#[derive(Debug, Clone)]
pub struct Detailed<O> {
    pub output: O,
    pub detail: Option<serde_json::Value>,
}

/// すべての解析が実装する trait。
pub trait Analysis {
    /// 例: `"power.energy_balance"`（`<区分のキー>.<名前>`）
    const ID: &'static str;
    const TITLE: &'static str;
    const AREA: AnalysisArea;
    const KIND: AnalysisKind;
    const DESCRIPTION: &'static str;
    /// 英語の題名と説明（GUI の英語表示）
    const TITLE_EN: &'static str;
    const DESCRIPTION_EN: &'static str;
    /// 計算の中で結果を使う（中で回す）ほかの解析の ID。中で `X::run` を呼ぶ解析・同じ計算を倍率を変えて回す解析は
    /// ここにその ID を書く（解析どうしのつながりの表示に使う。`catalog::uses`）
    const USES: &'static [&'static str] = &[];

    /// 重い任意の出力（`run_detailed` が返す `detail`）の TS の型名。持たない解析は `None`。
    /// 型名は `detail` の型の `TS::name` と一致する（service のテストが確かめる）
    const DETAIL_TYPE: Option<&'static str> = None;

    type Input: Serialize + DeserializeOwned;
    type Output: Serialize;

    /// 解析を実行する。純粋な関数として振る舞う（I/O しない、乱数を使わない）。
    fn run(input: &Self::Input) -> Result<Self::Output, AnalysisError>;

    /// 解析を実行し、頼まれれば重い任意の出力（`detail`。メッシュ上の場など、既定の出力に入れると大きくなるもの）も返す。
    /// `detail` が `false` なら `run` と同じ（出力は 1 バイトも変わらない）。`DETAIL_TYPE` を持つ解析だけが上書きする。
    fn run_detailed(
        input: &Self::Input,
        detail: bool,
    ) -> Result<Detailed<Self::Output>, AnalysisError> {
        let _ = detail;
        Ok(Detailed {
            output: Self::run(input)?,
            detail: None,
        })
    }

    fn info() -> AnalysisInfo {
        AnalysisInfo {
            id: Self::ID.to_owned(),
            title: Self::TITLE.to_owned(),
            title_en: Self::TITLE_EN.to_owned(),
            area: Self::AREA,
            kind: Self::KIND,
            description: Self::DESCRIPTION.to_owned(),
            description_en: Self::DESCRIPTION_EN.to_owned(),
        }
    }
}

/// 解析のエラー。
#[derive(Debug, thiserror::Error)]
pub enum AnalysisError {
    #[error("Invalid input: {0}")]
    InvalidInput(String),
    #[error("Unknown analysis: {0}")]
    Unknown(String),
    #[error("Cannot parse the input JSON: {0}")]
    Json(String),
    #[error(transparent)]
    Astro(#[from] sat_astro::AstroError),
}

/// 時系列。値は SI で持ち、表示情報は service が付加する。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Series {
    /// 元期からの経過 [s]
    pub t: Vec<f64>,
    pub channels: Vec<Channel>,
    /// 影を落とした天体ごとの影の区間（軌道の時系列から作る解析だけ。影に入らなければ省く）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<CasterWindows>>"))]
    pub shadows: Vec<CasterWindows>,
}

/// 時系列の 1 系列。表示名は持たない（service が [`ChannelKind`] と `subject` から語彙で引く）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Channel {
    /// 機械向けの名前（系列の中で一意。例: `"generation"`、`"wheel:RW_X"`）
    pub key: String,
    /// 何の系列か（表示名の語彙のキー）
    pub kind: ChannelKind,
    /// 系列の対象の ID（部品・センサ・節点など。種類だけで決まる系列は `None`）
    pub subject: Option<String>,
    /// 次元の名前（`sat_units::named_dimensions` の名前。例: `"Power"`）。[`Channel::of`] が型から取る
    pub dimension: String,
    /// SI 値
    pub values: Vec<f64>,
}

/// 時系列の系列の種類。**表示名は持たない**（service の語彙が日本語と英語で引く）。解析ごとの系列もここに並べる。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    /// 季節の β 角。
    Beta,
    /// 1 周の本影の時間。
    UmbraDuration,
    /// 1 周の半影の時間（本影を含まない）。
    PenumbraDuration,
    /// 発電電力（パネルの合計）
    Generation,
    /// 日照率
    Sunlit,
    /// パネル 1 枚の発電（`subject` はパネル）
    PanelGeneration,
    /// 太陽電池の関節の角度（`subject` は関節を持つ部品）
    JointAngle,
    /// 消費電力
    Load,
    /// 電池の SOC
    Soc,
    /// 充電電力
    ChargePower,
    /// 放電電力
    DischargePower,
    /// 余剰電力（シャント）
    ShuntPower,
    /// 重力傾斜トルク
    GravityGradientTorque,
    /// 空力トルク
    AeroTorque,
    /// 太陽輻射圧トルク
    SrpTorque,
    /// 残留磁気トルク
    MagneticTorque,
    /// 推力誤差のトルク（推力の線と重心のずれ）
    ThrustTorque,
    /// 擾乱トルクの合計
    TotalDisturbanceTorque,
    /// 機体の角運動量の x 成分（機体座標系）
    MomentumX,
    /// 機体の角運動量の y 成分
    MomentumY,
    /// 機体の角運動量の z 成分
    MomentumZ,
    /// 機体の角運動量の大きさ
    MomentumNorm,
    /// ホイール 1 台の角運動量（`subject` はホイール）
    WheelMomentum,
    /// 関節の駆動で動く部品の、機体に対する角運動量の大きさ
    JointDriveMomentum,
    /// 関節の駆動の反トルクの大きさ（角運動量の変化）
    JointDriveTorque,
    /// センサの視線と太陽のなす角（`subject` はセンサ）
    SunAngle,
    /// センサの視線と地球の縁のなす角
    EarthLimbAngle,
    /// センサの視線と月のなす角
    MoonAngle,
    /// センサの視線と地球のなす角（月周回など、中心天体の親が地球のとき）
    EarthAngle,
    /// 節点の温度（`subject` は節点）
    NodeTemperature,
    /// 外部入熱の合計
    AbsorbedHeat,
    /// ヒータの発熱（`subject` はヒータの部品）
    HeaterPower,
    /// 未送信データ
    Backlog,
    /// 軌道の高度（高度低下の推移・マヌーバの順の軌道の推移）
    Altitude,
    /// 軌道の傾斜角（マヌーバの順の軌道の推移）
    Inclination,
    /// 機体の質量（推薬を使うと減る）
    Mass,
    /// 日心（黄道面）の位置の x（`subject` は対象: `spacecraft`・`departure`・`arrival`）
    HeliocentricX,
    /// 日心（黄道面）の位置の y（`subject` は対象）
    HeliocentricY,
    /// 到着天体までの距離（惑星間の遷移の確認）
    ArrivalRange,
    /// 太陽の中心までの距離
    SunDistance,
    /// 地球の中心までの距離
    EarthDistance,
    /// 太陽–地球–探査機の角（SEP。地球で太陽と探査機がなす角）
    SunEarthProbeAngle,
    /// 太陽–探査機–地球の角（SPE。探査機で太陽と地球がなす角）
    SunProbeEarthAngle,
}

impl Channel {
    /// 系列を作る。次元の名前は型 `K` から取る（`Channel::of::<Power>(…)`。力のモーメントは `TorqueKind`）。
    pub fn of<K: NamedKind>(key: impl Into<String>, kind: ChannelKind, values: Vec<f64>) -> Self {
        Self {
            key: key.into(),
            kind,
            subject: None,
            dimension: K::name().to_owned(),
            values,
        }
    }

    /// 系列の対象の ID を添える。
    #[must_use]
    pub fn about(mut self, subject: &str) -> Self {
        self.subject = Some(subject.to_owned());
        self
    }
}

/// 判定文の量を文字列にする。名前は型 `K` から取り（`quantity_text::<Power>(x)`）、換算と桁の整形は sat-units に委譲する。
/// 整形できない名前なら単位を付けず、sat-units の有効数字で数だけを返す。
pub fn quantity_text<K: NamedKind>(si: f64) -> String {
    use sat_units::format::{SIGNIFICANT_DIGITS, format_number, format_quantity};
    format_quantity(si, K::name())
        .map(|q| q.text)
        .unwrap_or_else(|_| format_number(si, SIGNIFICANT_DIGITS))
}

/// 判定の結果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Ok,
    Warning,
    Violation,
}

impl Verdict {
    /// 最も悪い判定。判定が無ければ None。
    pub fn worst(verdicts: impl IntoIterator<Item = Self>) -> Option<Self> {
        verdicts.into_iter().max_by_key(|v| match v {
            Self::Ok => 0,
            Self::Warning => 1,
            Self::Violation => 2,
        })
    }
}

impl Verdict {
    /// 満たしていれば `Ok`、満たしていなければ `Violation`（二段階の判定）。
    pub fn from_ok(ok: bool) -> Self {
        if ok { Self::Ok } else { Self::Violation }
    }
}

/// 余裕の三段階の判定。`margin < 0` なら `Violation`、`0 ≤ margin < warn_threshold` なら `Warning`、それ以上は `Ok`。
/// `margin` と `warn_threshold`（警告の幅）は同じ尺度（比の余裕 [`ratio_margin`] でも、温度差などの SI の量でもよい）。
/// **余裕の判定はこれを使う**（二段階にしたいときは警告の幅を 0 にする）。
pub fn margin_verdict(margin: f64, warn_threshold: f64) -> Verdict {
    if margin.is_nan() || margin < 0.0 {
        Verdict::Violation
    } else if margin < warn_threshold {
        Verdict::Warning
    } else {
        Verdict::Ok
    }
}

/// 比の余裕 `能力 / 要求 − 1`（0 以上で足りる。例: 0.25 = 要求の 1.25 倍）。**余裕の定義はこれだけ**
/// （構造の MS・固有振動数・RW のトルク・ストレージ・送信量で共有する）。
/// 要求が 0 のとき（余裕が無限大）や値が数でないときは `None`（JSON で非有限の数を出さない）。
/// 判定に使う場合は、呼び出し側で能力と要求を検査してから渡す。
pub fn ratio_margin(capability: f64, demand: f64) -> Option<Fraction> {
    let m = capability / demand - 1.0;
    m.is_finite().then_some(Fraction::new(m))
}

/// 比の余裕 [`ratio_margin`] の判定（[`margin_verdict`]、警告の幅 `warning_band`）。余裕が無限大（`None`）なら `Ok`。
pub fn ratio_margin_verdict(margin: Option<Fraction>, warning_band: Fraction) -> Verdict {
    margin.map_or(Verdict::Ok, |m| {
        margin_verdict(m.value(), warning_band.value())
    })
}

/// 員数（入力の `count`）の既定値 1。**`count` の serde の既定はこれだけを使う**（`#[serde(default = "crate::spec::default_count")]`）。
pub fn default_count() -> u32 {
    1
}

/// `v` が 0〜1 の有限値か（割合・効率・比の範囲の定義。**ここだけ**。メッセージを自分で作る検査は [`ensure_fraction`] でなくこれを使う）。
pub fn is_fraction(v: f64) -> bool {
    v.is_finite() && (0.0..=1.0).contains(&v)
}

/// `v` が 0 以上の有限値か（[`ensure_non_negative`] の範囲の定義）。
pub fn is_non_negative(v: f64) -> bool {
    v.is_finite() && v >= 0.0
}

/// `v` が 0〜1 の有限値か調べる（割合・効率・比）。違えば `name` を含む `InvalidInput`。
pub fn ensure_fraction(name: &str, v: f64) -> Result<(), AnalysisError> {
    if is_fraction(v) {
        Ok(())
    } else {
        Err(AnalysisError::InvalidInput(format!(
            "{name} must be within 0 to 1 ({v})"
        )))
    }
}

/// `v` が正の有限値か調べる（容量・電圧・推力など）。違えば `name` を含む `InvalidInput`。
pub fn ensure_positive(name: &str, v: f64) -> Result<(), AnalysisError> {
    if v.is_finite() && v > 0.0 {
        Ok(())
    } else {
        Err(AnalysisError::InvalidInput(format!(
            "{name} must be positive ({v})"
        )))
    }
}

/// `v` が 0 以上の有限値か調べる（面積・成長余裕・倍率など）。違えば `name` を含む `InvalidInput`。
pub fn ensure_non_negative(name: &str, v: f64) -> Result<(), AnalysisError> {
    if is_non_negative(v) {
        Ok(())
    } else {
        Err(AnalysisError::InvalidInput(format!(
            "{name} must be 0 or more ({v})"
        )))
    }
}

mod sampling;
pub use sampling::{
    DEFAULT_ORBITS, MAX_DAILY_STEP_S, MAX_STEPS_PER_ORBIT, ORBIT_AVERAGE_ORBITS, SamplingSpan,
    daily_sampling, orbit_count, orbit_step_s, orbits_sampling, requested_step_s, sampling,
    step_for_period,
};

mod sequence;
pub use sequence::segment_at;

mod orbit;
pub use orbit::{
    SUNLIT_THRESHOLD, SpanFallback, is_sunlit, longest_window, masked_time_mean, orbit_mean,
    orbit_ranges, orbit_segment, orbit_segments, span_fallback, span_note, time_fraction,
};

/// 時系列の中の区間と、その抽出。実体は sat-astro（下の層）にあり、ここでは再公開するだけ。
pub use sat_astro::timeline::{Window, windows};

/// サンプルの間を線形補間して状態を積分する 1 刻み。実体は `sat_astro::ode`（積分器はそこだけ）にあり、ここでは再公開する。
pub use sat_astro::ode::rk4_linear_step;

#[cfg(test)]
mod tests;
