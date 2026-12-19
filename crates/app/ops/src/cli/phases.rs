//! フェーズの Op のコマンド（`fune phase add|set|rm|rename|set-field|unset-field|copy-orbit|unset-orbit|unset-law`・`fune case set-phase|unset-phase`）。

use super::text::Cmd;
use crate::op::Op;
use fune_model::design::Phase;
use fune_model::design::settings_view::entries_under;
use fune_model::path::SettingPath;
use fune_model::value::{list_to_text, quantity_to_text, setting_to_text};

/// フェーズの Op のコマンド（1 行以上）。該当しなければ None。
pub(super) fn phase_op(op: &Op) -> Option<Vec<String>> {
    Some(match op {
        Op::CreatePhase { phase } => with_fields("add", phase),
        Op::SetPhase { phase } => with_fields("set", phase),
        Op::RemovePhase { id } => vec![Cmd::new(&["fune", "phase", "rm", id]).done()],
        Op::RenamePhase { id, to } => vec![Cmd::new(&["fune", "phase", "rename", id, to]).done()],
        Op::SetPhaseField { phase, path, value } => vec![match value {
            Some(v) => Cmd::new(&["fune", "phase", "set-field", phase, path])
                .arg(&setting_to_text(v))
                .done(),
            None => Cmd::new(&["fune", "phase", "unset-field", phase, path]).done(),
        }],
        Op::CopyPhaseOrbit { phase } => {
            vec![Cmd::new(&["fune", "phase", "copy-orbit", phase]).done()]
        }
        Op::UnsetPhaseOrbit { phase } => {
            vec![Cmd::new(&["fune", "phase", "unset-orbit", phase]).done()]
        }
        Op::UnsetPhaseLaw { phase, mode } => {
            let mut cmd = Cmd::new(&["fune", "phase", "unset-law", phase]);
            if let Some(mode) = mode {
                cmd = cmd.arg(mode);
            }
            vec![cmd.done()]
        }
        Op::SetCasePhase { case, phase } => vec![match phase {
            Some(p) => Cmd::new(&["fune", "case", "set-phase", case, p]).done(),
            None => Cmd::new(&["fune", "case", "unset-phase", case]).done(),
        }],
        Op::SetCaseEpoch { case, epoch } => vec![match epoch {
            Some(e) => Cmd::new(&["fune", "case", "set-epoch", case, e]).done(),
            None => Cmd::new(&["fune", "case", "unset-epoch", case]).done(),
        }],
        _ => return None,
    })
}

/// `phase add|set` の 1 行。見出しの欄に加えて、軌道の上書き（`--orbit` と `--field orbit.<キー>=<値>`）と姿勢則の上書き
/// （`--field law.<モード>.<キー>=<値>`）も同じ行に書く。コマンドは 1 行 = 1 回の編集なので、途中で止まっても
/// 古い上書きと新しい上書きの中間は残らず、`SetPhase` を 1 回適用したのと同じ結果になる。姿勢則の `law` の欄は、モードごとに先に書く。
fn with_fields(verb: &str, p: &Phase) -> Vec<String> {
    let leaves = |root: &str, json: serde_json::Value| {
        let root = SettingPath::conditions(&[root]);
        entries_under(&root, &json)
            .into_iter()
            .filter_map(|e| Some((e.path.segments.join("."), e.value?)))
            .collect::<Vec<_>>()
    };
    let orbit = serde_json::to_value(&p.orbit).unwrap_or_default();
    let law = serde_json::to_value(&p.law).unwrap_or_default();
    let mut law = leaves("law", law);
    law.sort_by_key(|(path, _)| !path.ends_with(".law"));
    let fields: Vec<String> = leaves("orbit", orbit)
        .into_iter()
        .chain(law)
        .map(|(path, value)| format!("{path}={}", setting_to_text(&value)))
        .collect();
    // 空の軌道の上書き（欄が無い）は `--orbit` だけで置き換えを表す
    let cmd = phase_cmd(verb, p).switch("orbit", p.orbit.is_some());
    vec![cmd.flags("field", fields.iter().map(String::as_str)).done()]
}

/// `fune phase add|set <ID> --label … --order 1 --start … --end … --duration "30 d" --modes SAFE,NOMINAL`
/// （旗は `fune_service` の `PhaseText` と 1 対 1）。
fn phase_cmd(verb: &str, p: &Phase) -> Cmd {
    let order = (p.order != 0).then(|| p.order.to_string());
    let duration = p.duration.as_ref().map(quantity_to_text);
    let modes = (!p.modes.is_empty()).then(|| list_to_text(p.modes.iter().map(|m| m.as_str())));
    Cmd::new(&["fune", "phase", verb, p.id.as_str()])
        .flag("label", p.label.as_deref())
        .flag("order", order.as_deref())
        .flag("start", p.start.as_deref())
        .flag("end", p.end.as_deref())
        .flag("duration", duration.as_deref())
        .flag("modes", modes.as_deref())
        .flag(
            "configuration",
            p.configuration.as_ref().map(|id| id.as_str()),
        )
}
