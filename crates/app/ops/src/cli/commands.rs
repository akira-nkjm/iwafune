//! Op ごとのコマンド。値の文字列は `fune_model::value` の書き方（`value_to_text`・`setting_to_text` など）で作る。

use super::text::Cmd;
use crate::op::{ModeCell, ModePosition, Op, ViewNodePos};
use fune_model::design::{ModeWhen, Net, NetField, NetFieldName, PartField};
use fune_model::value::{
    Provenance, Scalar, Value, list_to_text, number_to_text, number_unit_to_text, quantity_to_text,
    quaternion_to_text, setting_to_text, value_to_text, vector_to_text,
};

/// 部品の Op のコマンド。部品の Op でなければ None。
pub(super) fn part_op(op: &Op) -> Option<Vec<String>> {
    Some(match op {
        Op::CreatePart { .. } => vec![create_part(op)],
        Op::RemovePart { id } => vec![Cmd::new(&["fune", "part", "rm", id]).done()],
        Op::RenamePart { id, to } => vec![Cmd::new(&["fune", "part", "rename", id, to]).done()],
        Op::RenameGroup { id, to } => {
            vec![Cmd::new(&["fune", "part", "rename-group", id, to]).done()]
        }
        Op::MovePart { id, to, under } => vec![match to {
            Some(to) => Cmd::new(&["fune", "part", "mv", id, &group_text(to, under)]).done(),
            None => Cmd::new(&["fune", "part", "mv", id, "--root"]).done(),
        }],
        Op::SetValue {
            part,
            attr,
            state,
            value,
            from,
        } => {
            let base = format!("{part}.{attr}");
            value_cmds(
                &["fune", "set"],
                &base,
                state.as_deref(),
                value,
                from.as_ref(),
            )
        }
        Op::UnsetValue { part, attr, state } => {
            let path = [Some(part.as_str()), Some(attr.as_str()), state.as_deref()];
            let path: Vec<&str> = path.into_iter().flatten().collect();
            vec![Cmd::new(&["fune", "unset", &path.join(".")]).done()]
        }
        Op::SetField { part, field } => vec![set_field(part, field)],
        Op::Place {
            part,
            on,
            point,
            position,
            orientation,
            configuration,
        } => vec![place(
            part,
            (on.as_deref(), point.as_deref()),
            (position.as_ref(), orientation.as_ref()),
            configuration.as_deref(),
        )],
        Op::SetPort { part, port, net } => vec![set_port(part, port, net.as_deref())],
        _ => return None,
    })
}

/// 置き先 `to` と祖先の列 `under` → CLI で打つ綴り（`aocs/RW`。祖先が無ければ `to` だけ）。
fn group_text(to: &str, under: &[String]) -> String {
    under
        .iter()
        .map(String::as_str)
        .chain(std::iter::once(to))
        .collect::<Vec<_>>()
        .join("/")
}

fn create_part(op: &Op) -> String {
    let Op::CreatePart {
        id,
        group,
        group_under,
        catalog,
        kind,
        count,
        label,
        mode_state,
    } = op
    else {
        return String::new();
    };
    Cmd::new(&["fune", "part", "add", id])
        .flag("catalog", catalog.as_deref())
        .flag("kind", kind.as_deref())
        .flag(
            "group",
            group
                .as_deref()
                .map(|g| group_text(g, group_under))
                .as_deref(),
        )
        .flag("count", count.map(|c| c.to_string()).as_deref())
        .flag("label", label.as_deref())
        .flag("mode-state", mode_state.as_deref())
        .done()
}

fn set_port(part: &str, port: &str, net: Option<&str>) -> String {
    let target = format!("{part}.{port}");
    match net {
        Some(net) => Cmd::new(&["fune", "net", "connect", &target, net]).done(),
        None => Cmd::new(&["fune", "net", "disconnect", &target]).done(),
    }
}

fn place(
    part: &str,
    (on, point): (Option<&str>, Option<&str>),
    (position, orientation): (
        Option<&fune_model::value::Vector3>,
        Option<&fune_model::value::Quaternion>,
    ),
    configuration: Option<&str>,
) -> String {
    let cmd = Cmd::new(&["fune", "part", "place", part]).flag("configuration", configuration);
    // 形態の中の配置は取付を変えないので、取付先が無いことは「機体の根にする」ではない（`--root` を書かない）
    let cmd = match (on, configuration) {
        (Some(on), _) => cmd.flag("on", Some(on)).flag("point", point),
        (None, None) => cmd.switch("root", true),
        (None, Some(_)) => cmd.flag("point", point),
    };
    let pos = position.map(vector_to_text);
    let ori = orientation.map(quaternion_to_text);
    cmd.flag("position", pos.as_deref())
        .flag("orientation", ori.as_deref())
        .done()
}

/// 定義・モード・ネット・図・設定の Op のコマンド。
pub(super) fn other_op(op: &Op) -> Vec<String> {
    match op {
        Op::CreateAttribute { def } => vec![super::defs::attr_cmd("add", def)],
        Op::ReplaceAttribute { def } => vec![super::defs::attr_cmd("replace", def)],
        Op::RemoveAttribute { id } => vec![Cmd::new(&["fune", "attr", "rm", id]).done()],
        Op::CreateKind { def } => vec![super::defs::kind_cmd("add", def)],
        Op::ReplaceKind { def } => vec![super::defs::kind_cmd("replace", def)],
        Op::RemoveKind { id } => vec![Cmd::new(&["fune", "kind", "rm", id]).done()],
        Op::CreateMode {
            id,
            label,
            description,
            copy_from,
            fill,
        } => vec![
            Cmd::new(&["fune", "mode", "add", id])
                .flag("label", label.as_deref())
                .flag("description", description.as_deref())
                .flag("from", copy_from.as_deref())
                .flag("fill", fill.as_deref())
                .done(),
        ],
        Op::RemoveMode { id } => vec![Cmd::new(&["fune", "mode", "rm", id]).done()],
        Op::RenameMode { id, to } => vec![Cmd::new(&["fune", "mode", "rename", id, to]).done()],
        Op::MoveMode { id, position } => vec![match position {
            ModePosition::Before(anchor) => {
                Cmd::new(&["fune", "mode", "move", id, "--before", anchor]).done()
            }
            ModePosition::After(anchor) => {
                Cmd::new(&["fune", "mode", "move", id, "--after", anchor]).done()
            }
            ModePosition::First => Cmd::new(&["fune", "mode", "move", id, "--first"]).done(),
            ModePosition::Last => Cmd::new(&["fune", "mode", "move", id, "--last"]).done(),
        }],
        Op::SetModeDuration { mode, duration } => vec![
            Cmd::new(&["fune", "mode", "duration", mode])
                .flag(
                    "max-duration",
                    duration.as_ref().map(quantity_to_text).as_deref(),
                )
                .done(),
        ],
        Op::SetModeTiming { mode, when, start } => vec![
            Cmd::new(&["fune", "mode", "timing", mode])
                .flag("when", when.map(ModeWhen::as_str))
                .flag("start", start.as_ref().map(|s| s.from.as_str()))
                .flag(
                    "offset",
                    start
                        .as_ref()
                        .and_then(|s| s.offset.as_ref())
                        .map(quantity_to_text)
                        .as_deref(),
                )
                .done(),
        ],
        Op::SetSequence {
            name,
            anchor,
            segments,
        } => {
            let text = segments
                .iter()
                .map(|s| format!("{}={}", s.mode, quantity_to_text(&s.duration)))
                .collect::<Vec<_>>()
                .join(",");
            vec![
                Cmd::new(&["fune", "sequence", "set", name])
                    .flag("segments", Some(&text))
                    .flag("anchor", anchor.as_ref().map(|a| a.from.as_str()))
                    .flag(
                        "offset",
                        anchor
                            .as_ref()
                            .and_then(|a| a.offset.as_ref())
                            .map(quantity_to_text)
                            .as_deref(),
                    )
                    .done(),
            ]
        }
        Op::RemoveSequence { name } => vec![Cmd::new(&["fune", "sequence", "rm", name]).done()],
        Op::Acknowledge {
            finding,
            first,
            second,
            configuration,
            reason,
        } => vec![
            Cmd::new(&[
                "fune",
                "acknowledged",
                "add",
                finding.as_str(),
                first,
                second,
            ])
            .flag("reason", Some(reason))
            .flag("configuration", configuration.as_deref())
            .done(),
        ],
        Op::Unacknowledge {
            finding,
            first,
            second,
            configuration,
        } => vec![
            Cmd::new(&[
                "fune",
                "acknowledged",
                "rm",
                finding.as_str(),
                first,
                second,
            ])
            .flag("configuration", configuration.as_deref())
            .done(),
        ],
        Op::SetModeStates { cells } => cells.iter().map(mode_cell).collect(),
        Op::CreateNet { net } => vec![net_cmd("add", net)],
        Op::ReplaceNet { net } => vec![net_cmd("replace", net)],
        Op::SetNetField { net, field } => vec![net_field_cmd(net, field)],
        Op::RemoveNet { id } => vec![Cmd::new(&["fune", "net", "rm", id]).done()],
        Op::SetViewEdge { view, key, edge } => {
            let points = edge
                .points
                .iter()
                .map(|[x, y]| format!("{x},{y}"))
                .collect::<Vec<_>>()
                .join(" ");
            let mut cmd =
                Cmd::new(&["fune", "view", "edge-set", view, key]).flag("points", Some(&points));
            for (flag, side) in [
                ("source-side", edge.source_side),
                ("target-side", edge.target_side),
            ] {
                if let Some(side) = side {
                    cmd = cmd.flag(flag, Some(side.as_str()));
                }
            }
            for (flag, offset) in [
                ("source-offset", edge.source_offset),
                ("target-offset", edge.target_offset),
            ] {
                if let Some(offset) = offset {
                    cmd = cmd.flag(flag, Some(&offset.to_string()));
                }
            }
            vec![cmd.done()]
        }
        Op::UnsetViewEdge { view, key } => {
            vec![Cmd::new(&["fune", "view", "edge-reset", view, key]).done()]
        }
        Op::ResetView { view } => vec![Cmd::new(&["fune", "view", "reset", view]).done()],
        Op::SetViewLayout {
            view,
            nodes,
            remove,
        } => view_cmds(view, nodes, remove),
        Op::SetSetting { path, value } => vec![match value {
            Some(v) => Cmd::new(&["fune", "setting", "set", path])
                .arg(&setting_to_text(v))
                .done(),
            None => Cmd::new(&["fune", "setting", "unset", path]).done(),
        }],
        _ => Vec::new(),
    }
}

fn scalar_cmd(head: &[&str], path: &str, s: &Scalar, from: Option<&Provenance>) -> String {
    let min = s.min.map(|m| number_unit_to_text(m, &s.unit));
    let max = s.max.map(|m| number_unit_to_text(m, &s.unit));
    Cmd::new(head)
        .arg(path)
        .arg(&number_unit_to_text(s.value, &s.unit))
        .flag("min", min.as_deref())
        .flag("max", max.as_deref())
        .from(from)
        .done()
}

/// 値を書くコマンド。`head` はコマンドの頭（`["fune", "set"]`）、`base` は状態を除いたパス（`RW_X.power`）。
/// 状態ごとの値を丸ごと書くときは、古い状態のセルを残さず置き換える 1 行（値の JSON）にする。
pub(super) fn value_cmds(
    head: &[&str],
    base: &str,
    state: Option<&str>,
    value: &Value,
    from: Option<&Provenance>,
) -> Vec<String> {
    let path = match state {
        Some(s) => format!("{base}.{s}"),
        None => base.to_string(),
    };
    // 値の JSON で渡す（`{` で始まる文字列は、サービスが JSON と読むのでこの形にする）。出典の旗は別に付ける
    let json = || {
        let json = serde_json::to_string(value).unwrap_or_default();
        vec![
            Cmd::new(head)
                .arg(&path)
                .flag("json", Some(&json))
                .from(from)
                .done(),
        ]
    };
    let text = match value {
        Value::Scalar(s) => return vec![scalar_cmd(head, &path, s, from)],
        Value::ByState(_) => return json(),
        Value::Text(t) if t.trim_start().starts_with('{') => return json(),
        other => match value_to_text(other) {
            Some(text) => text,
            // 1 つの文字列にならない値（テンソル）は値の JSON で渡す
            None => return json(),
        },
    };
    vec![Cmd::new(head).arg(&path).arg(&text).from(from).done()]
}

fn set_field(part: &str, field: &PartField) -> String {
    let path = format!("{part}.{}", field.name());
    let text: Option<String> = match field {
        PartField::Label(v) | PartField::Description(v) | PartField::Kind(v) => v.clone(),
        PartField::Catalog(v) => v.as_ref().map(ToString::to_string),
        PartField::Count(n) => Some(n.to_string()),
        PartField::Redundancy(r) => Some(r.as_str().to_string()),
        PartField::Maturity(m) => m.map(|m| m.as_str().to_string()),
        PartField::Candidates(c) => (!c.is_empty()).then(|| list_to_text(c)),
    };
    match text {
        Some(t) => Cmd::new(&["fune", "set", &path]).arg(&t).done(),
        None => Cmd::new(&["fune", "unset", &path]).done(),
    }
}

fn mode_cell(cell: &ModeCell) -> String {
    match &cell.state {
        Some(state) => {
            let duty = (!cell.duty.is_empty()).then(|| {
                list_to_text(
                    cell.duty
                        .iter()
                        .map(|(s, d)| format!("{s}={}", number_to_text(*d))),
                )
            });
            Cmd::new(&["fune", "mode", "set", &cell.mode, &cell.part, state])
                .flag("duty", duty.as_deref())
                .flag("active", cell.active.map(|n| n.to_string()).as_deref())
                .flag("spare-state", cell.spare_state.as_deref())
                .flag("eclipse", cell.eclipse.then_some("true"))
                .done()
        }
        None => Cmd::new(&["fune", "mode", "unset", &cell.mode, &cell.part])
            .flag("eclipse", cell.eclipse.then_some("true"))
            .done(),
    }
}

/// ネットのフィールドの値の文字列（`--<フィールド>` の値。None は消す）。1 フィールドの旗と丸ごとの旗で共通。
fn net_field_text(field: &NetField) -> Option<String> {
    match field {
        NetField::Kind(k) => Some(k.as_str().to_owned()),
        NetField::Label(v) | NetField::Protocol(v) | NetField::Note(v) => v.clone(),
        NetField::Regulated(b) => b.map(|b| b.to_string()),
        NetField::Source(p) | NetField::Master(p) => p.as_ref().map(ToString::to_string),
        NetField::Rail(q) | NetField::Limit(q) | NetField::Bitrate(q) => {
            q.as_ref().map(quantity_to_text)
        }
    }
}

/// `fune net set <ID> --<フィールド> <値>` / `fune net unset <ID> <フィールド>`（1 フィールド 1 行）。
fn net_field_cmd(net: &str, field: &NetField) -> String {
    match net_field_text(field) {
        Some(t) => Cmd::new(&["fune", "net", "set", net])
            .flag(field.name(), Some(&t))
            .done(),
        None => Cmd::new(&["fune", "net", "unset", net, field.name()]).done(),
    }
}

/// `fune net add|replace <ID> --kind … --<フィールド> …`（旗の順は `NetFieldName` の順）。
fn net_cmd(verb: &str, net: &Net) -> String {
    NetFieldName::ALL
        .iter()
        .fold(
            Cmd::new(&["fune", "net", verb, net.id.as_str()]),
            |cmd, &key| {
                let text = net_field_text(&NetField::of(net, key));
                cmd.flag(key.as_str(), text.as_deref())
            },
        )
        .done()
}

fn view_cmds(view: &str, nodes: &[ViewNodePos], remove: &[String]) -> Vec<String> {
    let set = nodes.iter().map(|n| {
        // 両方あれば `--size W,H`、片方だけなら `--width`・`--height`（片方を黙って落とさない）
        let size = n.w.zip(n.h).map(|(w, h)| format!("{w},{h}"));
        let (w, h) = match size {
            Some(_) => (None, None),
            None => (n.w.map(|w| w.to_string()), n.h.map(|h| h.to_string())),
        };
        Cmd::new(&["fune", "view", "set", view, &n.id])
            .flag("pos", Some(&format!("{},{}", n.x, n.y)))
            .flag("size", size.as_deref())
            .flag("width", w.as_deref())
            .flag("height", h.as_deref())
            .done()
    });
    let rm = remove
        .iter()
        .map(|id| Cmd::new(&["fune", "view", "rm", view, id]).done());
    set.chain(rm).collect()
}
