//! 部品を読むコマンド: `fune part ls`・`fune part show`（`--ops` で下書きを当てる。と、値の出所の表示）。

use super::common::{Handled, UNSET, provenance};
use crate::args::PartCmd;
use crate::diag;
use crate::output::{C, Out};
use fune_service::dto::{
    JointOverrideSite, Origin, PartRow, PartViewRequest, PartsQuery, ValueData, ValueView,
};
use fune_service::{Workspace, query};

/// `fune part ls|show`
pub fn part(ws: &Workspace, cmd: &PartCmd, out: &Out) -> Handled {
    match cmd {
        PartCmd::Ls {
            group,
            kind,
            configuration,
        } => {
            let q = PartsQuery {
                group: group.clone(),
                kind: kind.clone(),
                configuration: configuration.clone(),
            };
            part_ls(ws, &q, out).map(Some)
        }
        PartCmd::Show {
            id,
            ops,
            configuration,
        } => {
            let req = PartViewRequest {
                ops: match ops {
                    Some(path) => super::ops::ops_from_file(path)?,
                    None => Vec::new(),
                },
                configuration: configuration.clone(),
            };
            part_show(ws, id, &req, out).map(Some)
        }
        _ => Ok(None),
    }
}

const PART_COLUMNS: [&str; 3] = ["mass", "power", "temp_op"];

fn part_ls(ws: &Workspace, q: &PartsQuery, out: &Out) -> anyhow::Result<u8> {
    let rows = query::list_parts(ws, q)?;
    if out.json {
        out.json(&rows)?;
        return Ok(0);
    }
    let mut t = out.table(&[
        "ID",
        "Subsystem",
        "Kind",
        "Definition",
        "Count",
        "Mass",
        "Power",
        "Operating temp",
    ]);
    t = t.numeric(&[4, 5, 6]);
    for r in &rows {
        let mut cells = vec![
            C::Strong(r.id.clone()),
            C::Text(
                r.system
                    .map(|s| query::system_id(s).to_owned())
                    .unwrap_or_default(),
            ),
            C::Text(r.kind.clone().unwrap_or_default()),
            C::Dim(r.catalog.clone().unwrap_or_else(|| "—".into())),
            C::Num(r.count.to_string()),
        ];
        for attr in PART_COLUMNS {
            cells.push(compact_cell(r.values.get(attr)));
        }
        t.row(cells);
    }
    t.print();
    println!("{}", out.dim(format!("{} parts", rows.len())));
    Ok(0)
}

fn value_cell(v: Option<&ValueView>) -> C {
    match v.map(|v| (v.origin, v.display.as_deref())) {
        None => C::Dim("—".into()),
        Some((Origin::Unset, _) | (_, None)) => C::Dim(UNSET.into()),
        Some((_, Some(text))) => C::Num(text.to_owned()),
    }
}

/// 一覧の表では、状態ごとの値は service が選んだ代表の状態だけを出す。
fn compact_cell(v: Option<&ValueView>) -> C {
    let Some(ValueView {
        value:
            ValueData::ByState {
                states,
                representative: Some(s),
                ..
            },
        ..
    }) = v
    else {
        return value_cell(v);
    };
    match states.get(s) {
        Some(q) => C::Num(format!("{} ({s})", q.display)),
        None => value_cell(v),
    }
}

fn part_show(ws: &Workspace, id: &str, req: &PartViewRequest, out: &Out) -> anyhow::Result<u8> {
    let p = query::part_view(ws, id, req)?;
    if out.json {
        out.json(&p)?;
        return Ok(0);
    }
    let r = &p.part;
    out.heading(&r.id);
    let def = r
        .catalog
        .clone()
        .unwrap_or_else(|| format!("kind {}", r.kind.as_deref().unwrap_or_default()));
    println!("{}", out.dim(format!("{def}  ×{}  {}", r.count, r.file)));
    for section in &p.sections {
        let mut t = out.table(&[
            query::english(&section.label, section.label_en.as_deref()),
            "Value",
            "Source",
        ]);
        t = t.numeric(&[1]);
        for attr in &section.attrs {
            if let Some(v) = r.values.get(attr) {
                t.row(vec![
                    C::Text(attr.clone()),
                    value_cell(Some(v)),
                    C::Dim(provenance(v)),
                ]);
            }
        }
        t.print();
    }
    print_placement(r, req.configuration.as_deref(), out);
    print_mount_load(r, out);
    print_joint(r, out);
    if !r.ports.is_empty() {
        let mut t = out.table(&["Port", "Net"]);
        for port in &r.ports {
            t.row(vec![
                C::Text(port.id.clone()),
                C::Text(port.net.clone().unwrap_or_else(|| "—".into())),
            ]);
        }
        t.print();
    }
    if !p.diagnostics.is_empty() {
        eprint!("{}", diag::render(&p.diagnostics, out.color));
    }
    Ok(0)
}

/// 取付に書かれた締結本数と許容荷重。
fn print_mount_load(r: &PartRow, out: &Out) {
    let Some(load) = r.mount.as_ref().and_then(|mount| mount.load.as_ref()) else {
        return;
    };
    let mut t = out.table(&["Mount load", "Value"]);
    if let Some(count) = load.fastener_count {
        t.row(vec![
            C::Text("fastener_count".into()),
            C::Num(count.to_string()),
        ]);
    }
    for (key, _, quantity) in load.allowables() {
        if let Some(q) = quantity {
            t.row(vec![
                C::Text(key.into()),
                C::Num(query::quantity_to_text(q)),
            ]);
        }
    }
    t.print();
}

/// 関節の表（`[joint]`。書かれたまま。形態とモードの則の上書きは効く順）。関節が無ければ出さない。
fn print_joint(r: &PartRow, out: &Out) {
    let Some(j) = &r.joint else {
        return;
    };
    let mut t = out.table(&["Joint", "Value"]);
    t.row(vec![C::Text("law".into()), C::Text(j.law.to_string())]);
    t.row(vec![C::Text("axis".into()), C::Text(j.axis.clone())]);
    for (name, value) in [
        ("track", &j.track),
        ("angle", &j.angle),
        ("range", &j.range),
        ("max_rate", &j.max_rate),
    ] {
        if let Some(v) = value {
            t.row(vec![C::Text(name.into()), C::Text(v.clone())]);
        }
    }
    for o in &j.overrides {
        let site = match &o.site {
            JointOverrideSite::Configuration(c) => format!("in configuration {c}"),
            JointOverrideSite::Mode(m) => format!("in mode {m}"),
        };
        let law = std::iter::once(o.law.to_string())
            .chain(o.track.iter().map(|v| format!("track {v}")))
            .chain(o.angle.iter().map(|v| format!("angle {v}")))
            .collect::<Vec<_>>()
            .join(", ");
        t.row(vec![C::Text(site), C::Text(law)]);
    }
    t.print();
}

/// 配置の表（取付・取付点に対する位置・機体座標の位置と姿勢。`--configuration` があればその形態のもの）。取付も機体座標の姿勢も無ければ出さない。
fn print_placement(r: &PartRow, configuration: Option<&str>, out: &Out) {
    if r.mount.is_none() && r.body.is_none() {
        return;
    }
    let shown = |q: &fune_service::dto::PoseQuantities| {
        let position: Vec<&str> = q.position.iter().map(|v| v.display.as_str()).collect();
        let rotation: Vec<&str> = q.rotation.iter().map(|v| v.display.as_str()).collect();
        format!("({}) rot ({})", position.join(", "), rotation.join(", "))
    };
    let title = match configuration {
        Some(c) => format!("Placement in configuration {c}"),
        None => "Placement".to_owned(),
    };
    let mut t = out.table(&[title.as_str(), "Value"]);
    if let Some(m) = &r.mount {
        let on = match &m.point {
            Some(p) => format!("{}.{p}", m.on),
            None => m.on.clone(),
        };
        t.row(vec![C::Text("mount".into()), C::Text(on)]);
        t.row(vec![
            C::Text("in mount".into()),
            C::Text(shown(&m.relative)),
        ]);
        if configuration.is_some() {
            let note = if m.overridden { "overridden" } else { "base" };
            t.row(vec![C::Text("pose from".into()), C::Dim(note.into())]);
        }
    }
    if let Some(b) = &r.body {
        t.row(vec![
            C::Text("in vehicle".into()),
            C::Text(shown(&b.quantities)),
        ]);
    }
    t.print();
}
