//! 軌道の高度低下（`orbit.decay`）・ミッション幾何（`orbit.geometry`）と宇宙天気の列挙の表示名、
//! 軌道の伝播の注意（`propagator = "numerical"`。key `orbit_propagation`）の項目名と文。

use super::label;
use crate::dto::AnalysisLabel;
use fune_projection::PropagationReport;
use sat_analysis::orbit::decay::{DecayCondition, DragAreaSource};
use sat_analysis::orbit::{
    DesignMarginSource, DoseGeometry, DoseInterpolation, DoseLegStatus, DoseNotEvaluated,
    DoseSettingSource, EnvironmentSource, GeometrySpanBasis, NuclearAttenuation, ShieldingSource,
};
use sat_analysis::spec::Verdict;
use sat_astro::atmosphere::space_weather::{SolarActivity, WeatherSource};
use sat_astro::force::{ForceTerm, LeftOutForce, LeftOutReason};
use sat_astro::radiation::{SolarCondition, Species};

pub(super) fn solar_activity(a: SolarActivity) -> AnalysisLabel {
    match a {
        SolarActivity::Low => label("低い太陽活動", "Low solar activity"),
        SolarActivity::Moderate => label("中程度の太陽活動", "Moderate solar activity"),
        SolarActivity::High => label("高い太陽活動", "High solar activity"),
    }
}

pub(super) fn geometry_span_basis(b: GeometrySpanBasis) -> AnalysisLabel {
    match b {
        GeometrySpanBasis::OneOff => label("軌道の 1 回限りの期間", "The orbit's one-off span"),
        GeometrySpanBasis::PhaseDuration => label("フェーズの期間", "The phase duration"),
        GeometrySpanBasis::OneCycle => label("軌道の 1 周", "One orbit"),
    }
}

pub(super) fn species(s: Species) -> AnalysisLabel {
    match s {
        Species::Proton => label("陽子（AP-8）", "Protons (AP-8)"),
        Species::Electron => label("電子（AE-8）", "Electrons (AE-8)"),
    }
}

pub(super) fn solar_condition(c: SolarCondition) -> AnalysisLabel {
    match c {
        SolarCondition::Minimum => label("太陽活動極小（1964）", "Solar minimum (1964)"),
        SolarCondition::Maximum => label("太陽活動極大（1970）", "Solar maximum (1970)"),
    }
}

pub(super) fn weather_source(w: WeatherSource) -> AnalysisLabel {
    match w {
        WeatherSource::Observed => label("観測値", "Observed"),
        WeatherSource::Interpolated => label("補間値", "Interpolated"),
        WeatherSource::DailyPredicted => label("日ごとの予測", "Daily prediction"),
        WeatherSource::MonthlyPredicted => label("月ごとの予測", "Monthly prediction"),
        WeatherSource::Preset => label("太陽活動のプリセット", "Solar-activity preset"),
        WeatherSource::Manual => label("手で与えた値", "Manual value"),
    }
}

pub(super) fn drag_area_source(s: DragAreaSource) -> AnalysisLabel {
    match s {
        DragAreaSource::Given => label("与えた面積", "Given area"),
        DragAreaSource::BodyBoxes => label(
            "部品の箱の和集合の、全方向の平均の投影面積",
            "Mean projected area over all directions of the union of the part boxes",
        ),
    }
}

pub(super) fn decay_condition(kind: &str) -> Option<AnalysisLabel> {
    // 内部タグの列挙はタグの値だけを見る（中身の太陽活動は別の欄の値として引く）
    let probe = match kind {
        "preset" => DecayCondition::Preset {
            activity: SolarActivity::Moderate,
        },
        "dated" => DecayCondition::Dated {
            fallback: SolarActivity::Moderate,
        },
        _ => return None,
    };
    Some(match probe {
        DecayCondition::Preset { .. } => label(
            "太陽活動のプリセットで一定",
            "Constant solar-activity preset",
        ),
        DecayCondition::Dated { .. } => label(
            "宇宙天気の表から日付で引いた値",
            "Dated values from the space-weather table",
        ),
    })
}

pub(super) fn design_margin_source(s: DesignMarginSource) -> AnalysisLabel {
    match s {
        DesignMarginSource::Given => label("設定の値", "Set in the design"),
        DesignMarginSource::Default => label("解析の既定", "Analysis default"),
    }
}

pub(super) fn shielding_source(s: ShieldingSource) -> AnalysisLabel {
    match s {
        ShieldingSource::Part => label("部品の値", "Part value"),
        ShieldingSource::Default => label("設計の既定", "Design default"),
    }
}

pub(super) fn dose_leg_status(s: DoseLegStatus) -> AnalysisLabel {
    match s {
        DoseLegStatus::Evaluated => label("評価した", "Evaluated"),
        DoseLegStatus::NoDuration => label("期間が無いので除いた", "Left out: no duration"),
        DoseLegStatus::NoEnvironment => {
            label("環境の表が無いので除いた", "Left out: no environment table")
        }
    }
}

pub(super) fn dose_not_evaluated(r: DoseNotEvaluated) -> AnalysisLabel {
    match r {
        DoseNotEvaluated::NoShielding => label("遮蔽厚さが無い", "No shielding thickness"),
        DoseNotEvaluated::OutsideTable => {
            label("環境の表の範囲の外", "Outside the environment table")
        }
    }
}

pub(super) fn dose_interpolation(i: DoseInterpolation) -> AnalysisLabel {
    match i {
        DoseInterpolation::LogLinear => label(
            "厚さについて線形、線量率は対数",
            "Linear in thickness, logarithmic in dose rate",
        ),
    }
}

pub(super) fn dose_geometry(g: DoseGeometry) -> AnalysisLabel {
    match g {
        DoseGeometry::SphereCentre => label(
            "アルミの中実の球の中心",
            "Centre of a solid aluminium sphere",
        ),
        DoseGeometry::SemiInfiniteSlab => {
            label("半無限のアルミの媒質", "Semi-infinite aluminium medium")
        }
        DoseGeometry::FiniteSlab => label(
            "有限のアルミの板の透過面",
            "Transmission surface of a finite aluminium slab",
        ),
    }
}

pub(super) fn nuclear_attenuation(n: NuclearAttenuation) -> AnalysisLabel {
    match n {
        NuclearAttenuation::None => label("核相互作用を見ない", "No nuclear attenuation"),
        NuclearAttenuation::Local => label(
            "核相互作用あり（二次粒子はその場に付与）",
            "Nuclear attenuation, secondary energy deposited locally",
        ),
        NuclearAttenuation::LocalWithNeutrons => label(
            "核相互作用あり（中性子の寄与を含む）",
            "Nuclear attenuation with neutron dose",
        ),
    }
}

pub(super) fn dose_setting_source(s: DoseSettingSource) -> AnalysisLabel {
    match s {
        DoseSettingSource::Given => label("指定した値", "Given"),
        DoseSettingSource::Default => label("解析の既定", "Analysis default"),
    }
}

pub(super) fn environment_source(s: EnvironmentSource) -> AnalysisLabel {
    match s {
        EnvironmentSource::UserTable => label("利用者の環境の表", "User-supplied table"),
        EnvironmentSource::ComputedTrapped => label(
            "捕捉粒子のモデルで計算（太陽陽子・宇宙線を含まない）",
            "Computed trapped-particle model (no solar protons or cosmic rays)",
        ),
    }
}

/// 軌道の伝播の注意（key `orbit_propagation`）の判定と、項目名・文。数値伝播にした・解析的なままは説明（ok）、J2 に戻したときは警告。
/// 文は「何を使ったか」と「要素から読む量はどうなるか」を言い、数値伝播を黙って使わない・黙って使わないでおかないための注意。
pub(in crate::analysis) fn orbit_propagation(
    report: &PropagationReport,
) -> (Verdict, AnalysisLabel, AnalysisLabel) {
    let title = label("軌道の伝播", "Orbit propagation");
    let (verdict, message) = match report {
        PropagationReport::Numerical {
            central,
            forces,
            left_out,
            fell_back,
        } => {
            let (left, left_ja) = if left_out.is_empty() {
                (String::new(), String::new())
            } else {
                let en: Vec<String> = left_out.iter().map(LeftOutForce::describe).collect();
                let ja: Vec<String> = left_out.iter().map(left_out_ja).collect();
                (
                    format!(" Note: {}.", en.join("; ")),
                    format!(" 外した力: {}。", ja.join("、")),
                )
            };
            // 一部の区間は J2 に戻した（理由）。数値伝播だけの結果と見分けられるよう警告にする
            let (back, back_ja) = if fell_back.is_empty() {
                (String::new(), String::new())
            } else {
                (
                    format!(
                        " Warning: some legs are propagated with the J2 secular terms (j2) instead: {}.",
                        fell_back.join("; ")
                    ),
                    format!(
                        " 警告: 一部の区間は J2 の永年項（j2）で伝播しています: {}。",
                        fell_back.join("; ")
                    ),
                )
            };
            (
                if fell_back.is_empty() {
                    Verdict::Ok
                } else {
                    Verdict::Warning
                },
                label(
                    format!(
                        "軌道の時系列は数値伝播です（propagator = \"numerical\"。力: {}）。書かれた要素は J2 の平均要素として読み、元期の接触の状態に換算してから積分します。抗力と太陽輻射圧は、高度低下の解析と同じ質量・抗力の面積・Cd（太陽輻射圧は Cr と面積。書かれていなければ既定値）で加え、値が足りない力だけを外します。要素から読む量（β・周期・高度・季節）は書かれた平均要素のままで、ケースの元期へ進めるときの要素は J2 の永年項だけで進め、抗力による高度の低下は含みません。{left_ja}{back_ja}",
                        forces.describe_about(*central)
                    ),
                    format!(
                        "The orbit time series is propagated numerically (propagator = \"numerical\"; forces: {}). The written elements are read as J2 mean elements and converted to the osculating state at the epoch before integration. Drag and solar radiation pressure use the mass, drag area and Cd of the orbit.decay analysis (solar pressure: Cr and its area; defaults when not written), and only a force whose values are missing is left out. Quantities read from the elements (beta, period, altitude, season) use the written mean elements, and moving the elements to a case epoch uses the J2 secular terms only, without the altitude lost to drag.{left}{back}",
                        forces.describe_about(*central)
                    ),
                ),
            )
        }
        PropagationReport::FellBack { reasons } => {
            let reason = reasons.join("; ");
            (
                Verdict::Warning,
                label(
                    format!(
                        "propagator = \"numerical\" はこの軌道には使えないため、J2 の永年項（j2）で伝播しています: {reason}"
                    ),
                    format!(
                        "propagator = \"numerical\" is not applied to this orbit, so it is propagated with the J2 secular terms (j2): {reason}"
                    ),
                ),
            )
        }
        PropagationReport::Analytic => (
            Verdict::Ok,
            label(
                "この解析は軌道を要素から読み、書かれた平均要素を J2 の永年項で解析的に伝播します（propagator = \"numerical\" は時系列の解析だけに効きます）",
                "This analysis reads the orbit from its elements and propagates the written mean elements analytically with the J2 secular terms (propagator = \"numerical\" applies only to the time-series analyses)",
            ),
        ),
    };
    (verdict, title, message)
}

/// 外した力の日本語の句（英語は `LeftOutForce::describe`）。
fn left_out_ja(l: &LeftOutForce) -> String {
    let name = match l.term {
        ForceTerm::Drag => "大気抵抗",
        _ => "太陽輻射圧",
    };
    let reason = match l.reason {
        LeftOutReason::NoMass => "機体の質量がない",
        LeftOutReason::NoDragArea => "抗力の面積がない",
        LeftOutReason::NoSrpArea => "太陽輻射圧の面積がない",
        LeftOutReason::NotEarth => "大気のモデルは地球の軌道だけ",
        LeftOutReason::AboutTheSun => "太陽まわりの軌道",
    };
    format!("{name}（{reason}）")
}
