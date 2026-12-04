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
