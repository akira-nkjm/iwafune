//! 準静的荷重（`structure.static_load`）。打上げの準静的加速度（荷重倍数）による、部品と取付部の荷重と安全余裕。
//!
//! - 部品の慣性荷重 = 質量 × g₀ × 荷重倍数（機軸方向と横方向を別に、合成は二乗和の平方根）。
//! - 取付は木（部品 → `mount` の部品）。取付部 M が受ける荷重は、M に付く部品とその先に付く部品すべての質量による。
//! - 横荷重による取付部のモーメントは、M に直接付く部品ごとに「その部品より先の質量 × 横加速度 × `cg_height`」の和
//!   （先に付く部品の重心も `cg_height` にあるとみなす）。
//!   モーメント許容値がある接点では、横荷重に寄与する部品ごとに `cg_height` が必要。
//! - 安全余裕 MS = 許容荷重 / (安全率 × 荷重) − 1。0 以上なら可。

use crate::budget::UncountedUnloading;
use crate::spec::{Analysis, AnalysisArea, AnalysisError, AnalysisKind, Check, System, Verdict};
use sat_astro::constants::G0;
use sat_units::typed::{Force, Fraction, Length, Mass, Qty, Torque};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 質量を持つ部品と取付先。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StaticLoadItem {
    pub id: String,
    /// 1 台あたりの質量
    pub mass: Qty<Mass>,
    /// 員数（省略で 1、0 なら数えない）
    #[serde(default = "crate::spec::default_count")]
    pub count: u32,
    /// 取付先の部品の ID。`None` は打ち上げ機（ロケット）への取付で、部品の ID とは別の扱い（`"LV"` という ID の部品と取り違えない）
    #[serde(default)]
    pub mount: Option<String>,
    /// 取付面から部品の重心までの高さ（与えると取付部のモーメントを求める）
    #[serde(default)]
    pub cg_height: Option<Qty<Length>>,
}

/// 荷重のケース（荷重倍数は g₀ の倍数。符号は問わない）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StaticLoadCase {
    pub id: String,
    pub label: String,
    /// 機軸方向の荷重倍数 [g₀]
    pub axial: f64,
    /// 横方向の荷重倍数 [g₀]
    pub lateral: f64,
}

impl StaticLoadCase {
    /// 打ち上げのケース（ID は [`LAUNCH_CASE_ID`]）。`label` が書かれていなければ既定のラベル。
    pub fn launch(label: Option<String>, axial: f64, lateral: f64) -> Self {
        Self {
            id: LAUNCH_CASE_ID.to_owned(),
            label: label.unwrap_or_else(|| LAUNCH_CASE_LABEL.to_owned()),
            axial,
            lateral,
        }
    }
}

/// 取付部の許容荷重。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StaticLoadInterface {
    /// 取付先の ID（[`StaticLoadItem::mount`] と同じ。`None` は打ち上げ機）
    #[serde(default)]
    pub mount: Option<String>,
    #[serde(default)]
    pub allowable_axial: Option<Qty<Force>>,
    #[serde(default)]
    pub allowable_lateral: Option<Qty<Force>>,
    #[serde(default)]
    pub allowable_moment: Option<Qty<Torque>>,
    /// 取付先全体ではなく、この部品の接続だけを判定する場合の部品 ID。
    #[serde(default)]
    pub part: Option<String>,
    /// 締結の本数。省略は 1 本。
    #[serde(default)]
    pub fastener_count: Option<u32>,
    #[serde(default)]
    pub ultimate_axial: Option<Qty<Force>>,
    #[serde(default)]
    pub ultimate_lateral: Option<Qty<Force>>,
    #[serde(default)]
    pub ultimate_moment: Option<Qty<Torque>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<String>,
}

/// 準静的荷重の入力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StaticLoadInput {
    pub items: Vec<StaticLoadItem>,
    pub cases: Vec<StaticLoadCase>,
    #[serde(default)]
    pub interfaces: Vec<StaticLoadInterface>,
    /// 安全率（既定 [`DEFAULT_SAFETY_FACTOR`]）
    #[serde(default)]
    pub safety_factor: Option<f64>,
    #[serde(default)]
    pub safety_factor_ultimate: Option<f64>,
    /// 積む推薬に数えられなかった RCS でのアンロードの推薬（無ければ書かない）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub uncounted_unloading: Option<UncountedUnloading>,
}

/// 安全率の既定値。
pub const DEFAULT_SAFETY_FACTOR: f64 = 1.25;
/// 終局許容値の安全率の既定値。
pub const DEFAULT_ULTIMATE_SAFETY_FACTOR: f64 = 1.4;
/// 締結本数の記載がない場合に注意を出す機体質量の割合。
const SINGLE_FASTENER_MASS_SHARE: f64 = 0.25;

/// 安全余裕 MS の警告の幅。0 なので、MS ≥ 0 なら ok、負なら違反の二段階（[`crate::spec::ratio_margin_verdict`]）。
pub const MS_WARNING_BAND: Fraction = Fraction::new(0.0);

/// 打ち上げ機（ロケット）への取付を結果に出すときの表示名。入力では取付先 `None` が打ち上げ機で、この文字列は部品の ID と区別して扱う。
pub const LAUNCH_VEHICLE_MOUNT: &str = "LV";

/// 打ち上げの荷重のケースの ID と、ラベルが書かれていないときのラベル。
pub const LAUNCH_CASE_ID: &str = "launch";
const LAUNCH_CASE_LABEL: &str = "Launch";

impl StaticLoadItem {
    /// 部品の荷重の入力。`mount` が書かれていなければ打ち上げ機（`None`）に取り付くとみなす。
    pub fn new(
        id: String,
        mass: Qty<Mass>,
        count: u32,
        mount: Option<String>,
        cg_height: Option<Qty<Length>>,
    ) -> Self {
        Self {
            id,
            mass,
            count,
            mount,
            cg_height,
        }
    }

    /// 質量 × 員数 [kg]。
    pub fn total_mass(&self) -> f64 {
        self.mass.value() * f64::from(self.count)
    }
}

/// 部品の慣性荷重（全ケースの包絡）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StaticLoadItemResult {
    pub id: String,
    pub mount: String,
    pub axial: Qty<Force>,
    pub lateral: Qty<Force>,
    pub resultant: Qty<Force>,
}

/// 取付部の荷重（全ケースの包絡）と安全余裕。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StaticLoadMountResult {
    pub mount: String,
    /// この取付部より先の質量の合計
    pub carried_mass: Qty<Mass>,
    pub axial: Qty<Force>,
    pub lateral: Qty<Force>,
    #[serde(serialize_with = "sat_units::typed::TorqueKind::serialize")]
    pub moment: Qty<Torque>,
    /// 安全余裕 MS = 許容荷重 / (安全率 × 荷重) − 1（[`crate::spec::ratio_margin`]。許容値が無いか荷重が 0 なら `None`）
    pub margin_axial: Option<Fraction>,
    pub margin_lateral: Option<Fraction>,
    pub margin_moment: Option<Fraction>,
    /// 3 つの安全余裕のうち最小（許容値が 1 つも無ければ `None`）
    pub min_margin: Option<Fraction>,
    pub verdict: Option<Verdict>,
    /// 個別の取付を判定する場合の部品。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// 締結 1 本の軸方向・横方向の荷重。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tension_per_fastener: Option<Qty<Force>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shear_per_fastener: Option<Qty<Force>>,
}

/// 準静的荷重の出力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StaticLoadOutput {
    pub items: Vec<StaticLoadItemResult>,
    /// 取付先の ID の順
    pub mounts: Vec<StaticLoadMountResult>,
    /// 余裕の計算に使った安全率（入力が無ければ既定値）
    pub safety_factor: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_factor_ultimate: Option<f64>,
    /// 許容値のある取付部ごとの判定（key は `interface:<mount>`）
    pub checks: Vec<Check>,
}

/// 準静的荷重。
pub struct StaticLoad;

impl Analysis for StaticLoad {
    const ID: &'static str = "structure.static_load";
    const TITLE: &'static str = "準静的荷重";
    const AREA: AnalysisArea = AnalysisArea::System(System::Structure);
    const KIND: AnalysisKind = AnalysisKind::Steady;
    const DESCRIPTION: &'static str = "打上げの準静的加速度による取付部の荷重と余裕";
    const TITLE_EN: &'static str = "Quasi-static loads";
    const DESCRIPTION_EN: &'static str =
        "Interface loads and margins under launch quasi-static accelerations";
    type Input = StaticLoadInput;
    type Output = StaticLoadOutput;

    fn run(input: &Self::Input) -> Result<Self::Output, AnalysisError> {
        validate(input)?;
        let carried = carried_masses(&input.items)?;
        let n_ax = input
            .cases
            .iter()
            .fold(0.0_f64, |m, c| m.max(c.axial.abs()));
        let n_lat = input
            .cases
            .iter()
            .fold(0.0_f64, |m, c| m.max(c.lateral.abs()));
        let n_res = input
            .cases
            .iter()
            .fold(0.0_f64, |m, c| m.max(c.axial.hypot(c.lateral)));
        let items = input
            .items
            .iter()
            .map(|it| {
                let w = it.total_mass() * G0;
                StaticLoadItemResult {
                    id: it.id.clone(),
                    mount: mount_label(it.mount.as_deref()),
                    axial: Qty::from_raw(w * n_ax),
                    lateral: Qty::from_raw(w * n_lat),
                    resultant: Qty::from_raw(w * n_res),
                }
            })
            .collect();
        let mut rows = mount_results(input, &carried, n_ax, n_lat)?;
        let total_mass = input.items.iter().map(StaticLoadItem::total_mass).sum();
        let checks = checks_of(input, &mut rows, total_mass);
        let mounts = rows.into_iter().map(|(_, row)| row).collect();
        Ok(StaticLoadOutput {
            items,
            mounts,
            safety_factor: input.safety_factor(),
            safety_factor_ultimate: input
                .interfaces
                .iter()
                .any(StaticLoadInterface::has_ultimate)
                .then(|| input.ultimate_factor()),
            checks,
        })
    }
}

impl StaticLoadInput {
    /// 安全率（省略時 [`DEFAULT_SAFETY_FACTOR`]）。
    pub fn safety_factor(&self) -> f64 {
        self.safety_factor.unwrap_or(DEFAULT_SAFETY_FACTOR)
    }

    fn ultimate_factor(&self) -> f64 {
        self.safety_factor_ultimate
            .unwrap_or(DEFAULT_ULTIMATE_SAFETY_FACTOR)
    }

    fn interface(&self, mount: Option<&str>, part: Option<&str>) -> Option<&StaticLoadInterface> {
        self.interfaces
            .iter()
            .find(|i| i.mount.as_deref() == mount && i.part.as_deref() == part)
    }
}

impl StaticLoadInterface {
    fn yield_limits(&self) -> [Option<f64>; 3] {
        [
            self.allowable_axial.map(Qty::value),
            self.allowable_lateral.map(Qty::value),
            self.allowable_moment.map(Qty::value),
        ]
    }

    fn ultimate_limits(&self) -> [Option<f64>; 3] {
        [
            self.ultimate_axial.map(Qty::value),
            self.ultimate_lateral.map(Qty::value),
            self.ultimate_moment.map(Qty::value),
        ]
    }

    fn has_ultimate(&self) -> bool {
        self.ultimate_limits().iter().any(Option::is_some)
    }

    fn has_limits(&self) -> bool {
        self.has_ultimate() || self.yield_limits().iter().any(Option::is_some)
    }
}

/// 部品ごとの「自分とその先に付くすべての部品」の質量 [kg]。取付が輪になっていたらエラー。
fn carried_masses(items: &[StaticLoadItem]) -> Result<BTreeMap<&str, f64>, AnalysisError> {
    let mut carried: BTreeMap<&str, f64> = BTreeMap::new();
    for it in items {
        // 自分から根に向かって、通る部品すべてに自分の質量を足す。
        let mut node = it.id.as_str();
        let mut hops = 0;
        loop {
            *carried.entry(node).or_insert(0.0) += it.total_mass();
            let Some(parent) = items
                .iter()
                .find(|p| p.id == node)
                .and_then(|p| p.mount.as_deref())
            else {
                break;
            };
            if !items.iter().any(|p| p.id == parent) {
                break;
            }
            node = parent;
            hops += 1;
            if hops > items.len() {
                return Err(AnalysisError::InvalidInput(format!(
                    "The mounting of part {} forms a loop",
                    it.id
                )));
            }
        }
    }
    Ok(carried)
}

mod results;

/// 取付先の表示名（打ち上げ機は [`LAUNCH_VEHICLE_MOUNT`]）。
fn mount_label(mount: Option<&str>) -> String {
    mount.unwrap_or(LAUNCH_VEHICLE_MOUNT).to_owned()
}
mod validate;
use results::{checks_of, mount_results};
use validate::validate;

#[cfg(test)]
mod tests;
