//! `propagator = "numerical"` を書いた要素の軌道を、その解析がどう伝播したかの注意（key `orbit_propagation`）を結果の判定の一覧に足す。
//! 射影が記録した [`PropagationReport`] から作る（項目名と文は `labels::orbit_propagation`）。結果の数値を変えない（戻したときだけ警告）。

use super::labels::orbit_propagation;
use crate::dto::CheckView;
use fune_projection::PropagationReport;

/// 結果の判定の一覧に足す注意（記録が無ければ空）。
pub fn orbit_propagation_checks(report: Option<&PropagationReport>) -> Vec<CheckView> {
    let Some(report) = report else {
        return Vec::new();
    };
    let (verdict, title, message) = orbit_propagation(report);
    vec![CheckView {
        key: "orbit_propagation".to_owned(),
        label: title.label,
        label_en: Some(title.label_en),
        verdict,
        message: message.label,
        message_en: Some(message.label_en),
        at: "/input".to_owned(),
        scope: None,
        margin: None,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use sat_analysis::spec::Verdict;
    use sat_astro::ephem::CentralBody;
    use sat_astro::force::ForceConfig;

    fn numerical(fell_back: Vec<String>) -> PropagationReport {
        PropagationReport::Numerical {
            central: CentralBody::Earth,
            forces: ForceConfig::element_orbit_defaults(CentralBody::Earth, 2).expect("forces"),
            left_out: Vec::new(),
            fell_back,
        }
    }

    /// 一部の区間が J2 に戻ったときは警告にして理由を書く。すべて数値伝播なら今までどおり説明（ok）のまま。
    #[test]
    fn a_fall_back_in_one_leg_turns_the_numerical_note_into_a_warning() {
        let plain = orbit_propagation_checks(Some(&numerical(Vec::new())));
        assert_eq!(plain[0].verdict, Verdict::Ok);
        let mixed = orbit_propagation_checks(Some(&numerical(vec!["no conversion".to_owned()])));
        assert_eq!(mixed[0].verdict, Verdict::Warning);
        assert!(
            mixed[0].message.contains("no conversion"),
            "{}",
            mixed[0].message
        );
        assert!(
            mixed[0]
                .message_en
                .as_deref()
                .is_some_and(|m| m.contains("some legs are propagated with the J2 secular terms")),
        );
    }
}
