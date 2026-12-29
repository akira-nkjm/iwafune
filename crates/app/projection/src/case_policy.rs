//! 解析ごとの既定ケースの対象宣言と解決。共通設定の既定ケースを読むのはここだけ。

use fune_model::design::{Case, Design, Phase};
use sat_analysis::aocs::rw_unloading::RwUnloading;
use sat_analysis::aocs::sensor_fov::SensorFov;
use sat_analysis::power::energy_balance::EnergyBalance;
use sat_analysis::power::orbit_generation::OrbitGeneration;
use sat_analysis::power::sizing::Sizing;
use sat_analysis::spec::Analysis;
use sat_analysis::thermal::transient::ThermalTransient;

/// ケースが指すフェーズ。指定が無い・参照が解決しない場合は None。
pub(crate) fn case_phase<'a>(design: &'a Design, case: Option<&Case>) -> Option<&'a Phase> {
    design.phases.get(case?.phase.as_ref()?)
}

/// ケースを選んだ理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseSource {
    /// 依頼で明示したケース。
    Explicit,
    /// 解析全体に適用する既定ケース。
    Default,
    /// 電力収支・逆算サイジングの上段の姿勢則だけに使う既定ケース。
    DefaultAttitude,
}

/// 既定ケースが必要な解析の宣言（姿勢則または熱条件を一つに選ぶ解析だけ）。
const DEFAULT_CASE_ANALYSES: &[&str] = &[
    OrbitGeneration::ID,
    RwUnloading::ID,
    SensorFov::ID,
    ThermalTransient::ID,
];

/// ケースを選ばなければ既定ケースを使う解析か。
pub(crate) fn uses_default_case(id: &str) -> bool {
    default_source(id).is_some()
}

/// 既定ケースの使い方（使わない解析なら None）。
fn default_source(id: &str) -> Option<CaseSource> {
    if DEFAULT_CASE_ANALYSES.contains(&id) {
        Some(CaseSource::Default)
    } else if id == EnergyBalance::ID || id == Sizing::ID {
        Some(CaseSource::DefaultAttitude)
    } else {
        None
    }
}

/// 明示 → 対象解析の既定 → なし。設計が無い given には既定を当てない。
/// `DefaultAttitude` の ID は姿勢則の参照専用で、解析全体のケースにしてはいけない。
pub fn effective_case<'a>(
    design: Option<&'a Design>,
    id: &str,
    explicit: Option<&'a str>,
) -> (Option<&'a str>, Option<CaseSource>) {
    if let Some(case) = explicit {
        return (Some(case), Some(CaseSource::Explicit));
    }
    let Some(source) = default_source(id) else {
        return (None, None);
    };
    let case = design
        .and_then(|d| d.analysis.common.as_ref())
        .and_then(|c| c.default_case.as_deref());
    (case, case.map(|_| source))
}
