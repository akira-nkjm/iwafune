//! `fune orbit view`（読み取り。HTTP の `GET /orbit/view` と同じ関数）。

use super::common::Handled;
use crate::args::OrbitCmd;
use crate::output::{C, Out};
use fune_service::dto::{OrbitView, OrbitViewPhase, OrbitViewRange};
use fune_service::{Workspace, query};

/// `fune orbit view`
pub fn read(ws: &Workspace, cmd: &OrbitCmd, out: &Out) -> Handled {
    match cmd {
        OrbitCmd::View => view(ws, out),
    }
}

fn view(ws: &Workspace, out: &Out) -> Handled {
    let v = query::orbit_view(ws)?;
    if out.json {
        out.json(&v)?;
        return Ok(Some(0));
    }
    print_phases(&v, out);
    print_rotating(&v, out);
    print_earth_range(&v, out);
    print_marks(&v, out);
    print_undated(&v, out);
    print_visibility(&v, out);
    Ok(Some(0))
}

fn print_phases(v: &OrbitView, out: &Out) {
    let mut t = out.table(&[
        "#", "Phase", "Kind", "Central", "Start", "Duration", "Period", "Altitude", "Samples",
        "Eclipses", "Views",
    ]);
    for (i, p) in v.phases.iter().enumerate() {
        let eclipses = v.eclipses.iter().filter(|e| e.phase as usize == i).count();
        t.row(vec![
            C::Num((i + 1).to_string()),
            C::Strong(phase_name(p)),
            C::Text(word(&p.kind)),
            C::Text(body(v, p)),
            C::Text(p.start.clone().unwrap_or_default()),
            C::Num(
                p.duration
                    .as_ref()
                    .map(|d| d.display.clone())
                    .unwrap_or_default(),
            ),
            C::Num(
                p.period
                    .as_ref()
                    .map(|d| d.display.clone())
                    .unwrap_or_default(),
            ),
            C::Num(altitude(p)),
            C::Num(
                p.path
                    .as_ref()
                    .map_or(String::new(), |x| x.t_s.len().to_string()),
            ),
            C::Num(eclipses.to_string()),
            C::Dim(views(v, p)),
        ]);
    }
    t.print();
    for line in phase_notes(v) {
        println!("  {} {}", out.dim(line.0), line.1);
    }
}

/// 表の下に出す区間ごとの注記（見出しと本文）。点の数の上限のために線が粗い区間はその角。軌道がない区間はその理由、軌道があっても不足入力が残る区間（Web は描くが診断を出す）は不足入力。
fn phase_notes(v: &OrbitView) -> Vec<(String, String)> {
    let missing = |p: &OrbitViewPhase| {
        p.missing
            .iter()
            .map(|m| format!("{} ({})", m.path, m.reason))
            .collect::<Vec<_>>()
            .join("; ")
    };
    let coarse = v.phases.iter().filter_map(|p| {
        let turn = p.path.as_ref()?.coarse_turn.as_ref()?;
        Some((
            format!("{}: coarse samples:", phase_name(p)),
            format!(
                "many revolutions; neighbouring samples are about {} apart around the central body",
                turn.display
            ),
        ))
    });
    v.phases
        .iter()
        .filter_map(|p| {
            if p.path.is_none() {
                let why = p.error.clone().unwrap_or_else(|| missing(p));
                Some((format!("{}: no orbit:", phase_name(p)), why))
            } else if !p.missing.is_empty() {
                Some((format!("{}: missing inputs:", phase_name(p)), missing(p)))
            } else {
                None
            }
        })
        .chain(coarse)
        .collect()
}

/// 回転座標系（2 天体が共に回る座標系）。原点は区間の中心天体、x 軸は主天体から副天体へ。
fn print_rotating(v: &OrbitView, out: &Out) {
    if v.rotating_frames.is_empty() {
        return;
    }
    out.heading("Rotating frames");
    let mut t = out.table(&["Frame", "Origin", "+x points", "Phases"]);
    for f in &v.rotating_frames {
        let phases: Vec<String> = f
            .phases
            .iter()
            .map(|r| {
                let name = phase_name(&v.phases[r.phase as usize]);
                if r.one_period_only {
                    format!("{name} (one period only)")
                } else {
                    name
                }
            })
            .collect();
        t.row(vec![
            C::Strong(query::english(&f.name.label, f.name.label_en.as_deref()).to_owned()),
            C::Text(word(&f.origin)),
            C::Text(format!(
                "from {} to {}",
                word(&f.primary),
                word(&f.secondary)
            )),
            C::Dim(phases.join(", ")),
        ]);
    }
    t.print();
}

/// 地球が太陽に隠れる区間（始めの日と長さ。無ければ `never`、見通しを出さない区間は空）。
fn hidden(p: &OrbitViewPhase) -> String {
    let Some(sight) = &p.earth_sight else {
        return String::new();
    };
    if sight.hidden.is_empty() {
        return "never".to_owned();
    }
    let spans: Vec<String> = sight
        .hidden
        .iter()
        .map(|h| format!("{} for {}", h.start, h.duration.display))
        .collect();
    spans.join(", ")
}

/// 印にならないマヌーバ（日付が無いので時刻が決まらない）。
fn print_undated(v: &OrbitView, out: &Out) {
    if v.undated_maneuvers.is_empty() {
        return;
    }
    out.heading("Maneuvers without a date (not in the drawing)");
    let mut t = out.table(&["Maneuver", "Name", "Delta-v"]);
    for m in &v.undated_maneuvers {
        t.row(vec![
            C::Strong(m.id.clone()),
            C::Text(m.name.clone()),
            C::Num(
                m.delta_v
                    .as_ref()
                    .map(|d| d.display.clone())
                    .unwrap_or_default(),
            ),
        ]);
    }
    t.print();
}

/// 地球からの距離と片道の光の伝搬時間の、サンプルした期間での範囲（距離の読み出しを持つ遠方の区間だけ）。
fn print_earth_range(v: &OrbitView, out: &Out) {
    let far: Vec<_> = v
        .phases
        .iter()
        .filter_map(|p| Some((p, p.readouts.as_ref()?.distances.as_ref()?)))
        .collect();
    if far.is_empty() {
        return;
    }
    out.heading("Distance from Earth and light time over sampled spans");
    let mut table = out.table(&[
        "Phase",
        "Distance",
        "One-way light time",
        "Hidden by the Sun",
    ]);
    for (p, d) in far {
        table.row(vec![
            C::Strong(phase_name(p)),
            C::Num(range(&d.earth_range)),
            C::Num(range(&d.light_time_range)),
            C::Text(hidden(p)),
        ]);
    }
    table.print();
}

fn print_marks(v: &OrbitView, out: &Out) {
    if !v.events.is_empty() {
        out.heading("Marks");
        let mut t = out.table(&["Maneuver", "Name", "Kind", "Date", "Body", "Phase"]);
        for e in &v.events {
            t.row(vec![
                C::Strong(e.id.clone()),
                C::Text(e.name.clone()),
                C::Text(word(&e.kind)),
                C::Text(e.epoch.clone()),
                C::Text(
                    query::english(&e.body_name.label, e.body_name.label_en.as_deref()).to_owned(),
                ),
                C::Dim(
                    e.phase
                        .map_or(String::new(), |i| phase_name(&v.phases[i as usize])),
                ),
            ]);
        }
        t.print();
    }
    if !v.stations.is_empty() {
        out.heading("Ground stations");
        let mut t = out.table(&["ID", "Name", "Latitude", "Longitude", "Min elevation"]);
        for s in &v.stations {
            t.row(vec![
                C::Strong(s.id.clone()),
                C::Text(s.name.clone()),
                C::Num(s.latitude.display.clone()),
                C::Num(s.longitude.display.clone()),
                C::Num(s.min_elevation.display.clone()),
            ]);
        }
        t.print();
    }
}

/// 表示した期間での局ごとの可視。
fn print_visibility(v: &OrbitView, out: &Out) {
    if v.stations.is_empty() {
        return;
    }
    out.heading("Ground station visibility over sampled spans");
    let mut table = out.table(&["Phase", "Station", "Intervals", "Total visible"]);
    for phase in &v.phases {
        let Some(overlay) = &phase.earth_overlay else {
            continue;
        };
        for station in &overlay.visibility {
            table.row(vec![
                C::Text(phase_name(phase)),
                C::Text(station.station_id.clone()),
                C::Num(station.intervals.len().to_string()),
                C::Num(station.total_visible.display.clone()),
            ]);
        }
    }
    table.print();
    for phase in &v.phases {
        if let Some(reason) = phase
            .earth_overlay
            .as_ref()
            .and_then(|o| o.visibility_error.as_deref())
        {
            println!("  {}: {reason}", phase_name(phase));
        }
    }
}

/// 区間の見出し（フェーズの名前。設計の軌道は `design orbit`）。
fn phase_name(p: &OrbitViewPhase) -> String {
    match (&p.id, &p.name) {
        (Some(id), Some(name)) => query::name_with_id(Some(name), id),
        _ => "design orbit".to_owned(),
    }
}

fn altitude(p: &OrbitViewPhase) -> String {
    p.altitude
        .as_ref()
        .or(p.sun_distance.as_ref())
        .map(range)
        .unwrap_or_default()
}

/// 範囲の表示（最小と最大の表示が同じなら 1 つだけ）。
fn range(r: &OrbitViewRange) -> String {
    if r.min.display == r.max.display {
        r.min.display.clone()
    } else {
        format!("{} to {}", r.min.display, r.max.display)
    }
}

fn body(v: &OrbitView, p: &OrbitViewPhase) -> String {
    v.frames
        .iter()
        .find(|f| f.central == p.central)
        .map_or_else(
            || word(&p.central),
            |f| query::english(&f.name.label, f.name.label_en.as_deref()).to_owned(),
        )
}

/// 語彙の値の綴り（JSON と同じ `snake_case`）。
fn word(value: &impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// この区間の中心天体のフレームで意味のある見方。
fn views(v: &OrbitView, p: &OrbitViewPhase) -> String {
    v.frames
        .iter()
        .find(|f| f.central == p.central && p.path.is_some())
        .map(|f| f.views.iter().map(word).collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}
