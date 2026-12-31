//! 軌道の図と地上軌跡の図（SVG）。画面の軌道ビューアと同じ表示（`query::orbit_view`）から、中心天体ごとに 1 枚ずつ作る。
//! 点・蝕の区間・天体と印の位置・海岸線はその表示の値のまま使い、ここは平面に投影して並べるだけ。
//!
//! | 中心天体 | 軌道の図 | 地上軌跡の図 |
//! |---|---|---|
//! | 太陽 | J2000 平均黄道面（惑星の軌道と遷移の印つき） | なし |
//! | 地球・月 | 決まった向きから見た J2000 平均赤道の座標 | あり（地球は海岸線と地上局つき） |
//! | そのほか | 決まった向きから見た J2000 平均赤道の座標 | なし |

mod draw;

use super::column::{label_of, pick_unit_largest};
use super::common::{footer, note_unavailable, pick_label};
use super::{Ctx, Out};
use crate::dto::{
    OrbitView, OrbitViewFrame, OrbitViewName, OrbitViewPath, OrbitViewPhase, ReportItem, ReportLang,
};
use crate::query::orbit_view::body_id;
use draw::{axis_label, bar, ecliptic_plot, map_plot, shaded, space_plot};
use fune_report::files::figure_path;
use fune_report::labels::{Text, t, tr};
use fune_report::model::{Figure, PanelSummary, SeriesSummary};
use fune_report::plot::{self, Plot, Ruler};
use sat_astro::ephem::CentralBody;
use sat_units::parse_unit;

/// 図にする区間 1 つ（表示の添字つき）。
struct Drawn<'a> {
    index: u32,
    phase: &'a OrbitViewPhase,
    path: &'a OrbitViewPath,
}

/// 地上軌跡の図を既定の項目に入れるか（地上軌跡があるとき。軌道が 1 つも作れない設計では、足りない入力を注記で示すために入れる）。
pub(super) fn has_ground_track(ctx: &Ctx) -> bool {
    let v = ctx.orbit_view();
    v.phases.iter().any(|p| p.ground_track.is_some()) || v.phases.iter().all(|p| p.path.is_none())
}

/// 軌道の図（中心天体ごとに 1 枚）。
pub(super) fn orbits(ctx: &Ctx, out: &mut Out) {
    let view = ctx.orbit_view();
    if view.frames.is_empty() {
        return unavailable(ctx, out, ReportItem::Orbit, &no_orbit(view));
    }
    for frame in &view.frames {
        let phases = drawn(view, frame);
        let ecliptic = frame.central == CentralBody::Sun;
        let mut plot = if ecliptic {
            ecliptic_plot(ctx, view, frame, &phases)
        } else {
            space_plot(ctx, view, frame, &phases)
        };
        let radii = |d: &Drawn| -> Vec<f64> {
            d.path
                .position_m
                .iter()
                .map(|p| p[0].hypot(p[1]).hypot(p[2]))
                .collect()
        };
        let unit = pick_unit_largest("Length", phases.iter().flat_map(&radii));
        let ruler = bar((plot.max[0] - plot.min[0]) / 4.0, &unit);
        let x_label = match &ruler {
            Ruler::Bar { label, .. } => label.clone(),
            Ruler::Axes { x_label, .. } => x_label.clone(),
        };
        plot.ruler = ruler;
        let from = |v: f64| parse_unit(&unit).map_or(v, |u| u.from_si(v));
        let panel = PanelSummary {
            y_label: format!(
                "{} [{}]",
                t(ctx.lang, Text::DistanceFromCentre),
                label_of(&unit)
            ),
            series: phases
                .iter()
                .filter_map(|d| distance_summary(ctx, d, from))
                .collect(),
        };
        let mut notes = vec![
            t(
                ctx.lang,
                if ecliptic {
                    Text::EclipticViewNote
                } else {
                    Text::OrbitViewNote
                },
            )
            .to_owned(),
        ];
        notes.extend(phase_notes(ctx, view, &phases));
        add(
            ctx,
            out,
            (ReportItem::Orbit, frame),
            &plot,
            Described {
                x_label,
                panel,
                notes,
                shaded: shaded(view, &phases),
            },
        );
    }
}

/// 地上軌跡の図（地球・月のまわりの軌道があるとき、中心天体ごとに 1 枚）。
pub(super) fn ground_tracks(ctx: &Ctx, out: &mut Out) {
    let view = ctx.orbit_view();
    let mut any = false;
    for frame in &view.frames {
        let mut phases = drawn(view, frame);
        phases.retain(|d| d.phase.ground_track.is_some());
        if phases.is_empty() {
            continue;
        }
        any = true;
        let earth = frame.central == CentralBody::Earth;
        let plot = map_plot(ctx, view, earth, &phases);
        let panel = PanelSummary {
            y_label: axis_label(ctx, Text::Latitude),
            series: phases
                .iter()
                .filter_map(|d| {
                    let track = d.phase.ground_track.as_ref()?;
                    summary(ctx, d.phase, track.segments.iter().flatten().map(|p| p[1]))
                })
                .collect(),
        };
        let mut notes = phase_notes(ctx, view, &phases);
        if earth {
            notes.push(t(ctx.lang, Text::CoastlineNote).to_owned());
        }
        add(
            ctx,
            out,
            (ReportItem::GroundTrack, frame),
            &plot,
            Described {
                x_label: axis_label(ctx, Text::Longitude),
                panel,
                notes,
                shaded: shaded(view, &phases),
            },
        );
    }
    if !any {
        let reason = if view.frames.is_empty() {
            no_orbit(view)
        } else {
            "no orbit goes around the Earth or the Moon".to_owned()
        };
        unavailable(ctx, out, ReportItem::GroundTrack, &reason);
    }
}

/// フレームの区間のうち、位置の列があるもの。
fn drawn<'a>(view: &'a OrbitView, frame: &OrbitViewFrame) -> Vec<Drawn<'a>> {
    frame
        .phases
        .iter()
        .filter_map(|&index| {
            let phase = view.phases.get(index as usize)?;
            let path = phase.path.as_ref()?;
            Some(Drawn { index, phase, path })
        })
        .collect()
}

/// 区間の名前（フェーズ → 軌道の表示名 → 「設計の軌道」）。
fn phase_name(ctx: &Ctx, p: &OrbitViewPhase) -> String {
    let own = p.name.as_ref().or(p.orbit_label.as_ref());
    own.cloned()
        .unwrap_or_else(|| t(ctx.lang, Text::DesignOrbit).to_owned())
}

fn name(lang: ReportLang, n: &OrbitViewName) -> String {
    pick_label(lang, &n.label, n.label_en.as_deref())
}

/// 1 周だけ描いた区間と、描けなかった区間の注記。
fn phase_notes(ctx: &Ctx, view: &OrbitView, phases: &[Drawn]) -> Vec<String> {
    let list = |text: Text, names: Vec<String>| {
        (!names.is_empty()).then(|| tr(ctx.lang, text, &[&names.join(", ")]))
    };
    let periodic = phases.iter().filter(|d| d.path.repeats);
    let coarse = phases.iter().filter_map(|d| {
        let turn = d.path.coarse_turn.as_ref()?;
        Some(format!("{} ({})", phase_name(ctx, d.phase), turn.display))
    });
    let missing = view.phases.iter().filter(|p| p.path.is_none());
    [
        list(
            Text::OnePeriodNote,
            periodic.map(|d| phase_name(ctx, d.phase)).collect(),
        ),
        list(Text::CoarsePathNote, coarse.collect()),
        list(
            Text::NotDrawnNote,
            missing.map(|p| phase_name(ctx, p)).collect(),
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// 軌道が 1 つも作れない理由（足りない入力、無ければ最初の失敗の理由）。
fn no_orbit(view: &OrbitView) -> String {
    let mut paths: Vec<&str> = Vec::new();
    for m in view.phases.iter().flat_map(|p| &p.missing) {
        if !paths.contains(&m.path.as_str()) {
            paths.push(&m.path);
        }
    }
    if !paths.is_empty() {
        return format!("missing inputs ({})", paths.join(", "));
    }
    let error = view.phases.iter().find_map(|p| p.error.clone());
    error.unwrap_or_else(|| "the design has no orbit".to_owned())
}

/// 中心からの距離の要約。範囲は、描いた点の間の近点・遠点も入る期間の全体の値（一覧の高度の範囲と同じ）。
fn distance_summary(ctx: &Ctx, d: &Drawn, from: impl Fn(f64) -> f64) -> Option<SeriesSummary> {
    let (range, base) = match (&d.phase.altitude, &d.phase.sun_distance) {
        (Some(altitude), _) => (altitude, d.phase.central.radius_m()),
        (None, distance) => (distance.as_ref()?, 0.0),
    };
    Some(SeriesSummary {
        label: phase_name(ctx, d.phase),
        points: d.path.t_s.len(),
        min: from(range.min.si + base),
        max: from(range.max.si + base),
    })
}

fn summary(
    ctx: &Ctx,
    phase: &OrbitViewPhase,
    values: impl Iterator<Item = f64>,
) -> Option<SeriesSummary> {
    let (mut points, mut min, mut max) = (0, f64::INFINITY, f64::NEG_INFINITY);
    for v in values.filter(|v| v.is_finite()) {
        points += 1;
        min = min.min(v);
        max = max.max(v);
    }
    let label = phase_name(ctx, phase);
    (points > 0).then_some(SeriesSummary {
        label,
        points,
        min,
        max,
    })
}

/// 図の説明の部分（`data.json` に入る）。
struct Described {
    x_label: String,
    panel: PanelSummary,
    notes: Vec<String>,
    shaded: usize,
}

fn add(
    ctx: &Ctx,
    out: &mut Out,
    (item, frame): (ReportItem, &OrbitViewFrame),
    plot: &Plot,
    d: Described,
) {
    let subject = body_id(frame.central);
    let file = figure_path(item.as_str(), Some(&subject));
    out.svgs.push((file.clone(), plot::render(plot)));
    let mut notes = d.notes;
    notes.extend(footer(ctx));
    out.figures.push(Figure {
        item,
        case: None,
        subject: Some(subject),
        caption: tr(ctx.lang, caption(item), &[&name(ctx.lang, &frame.name)]),
        file: Some(file),
        x_label: d.x_label,
        panels: vec![d.panel],
        shaded: d.shaded,
        notes,
        unavailable: None,
    });
}

fn caption(item: ReportItem) -> Text {
    match item {
        ReportItem::GroundTrack => Text::GroundTrackCaption,
        _ => Text::OrbitCaption,
    }
}

/// 作れなかった図（理由つきの空の図。中心天体は決まらないので題は項目の名前だけ）。軌道を作れないフェーズの名前は、作れた図と
/// 同じように注記に書く。
fn unavailable(ctx: &Ctx, out: &mut Out, item: ReportItem, reason: &str) {
    let mut notes = phase_notes(ctx, ctx.orbit_view(), &[]);
    notes.extend(footer(ctx));
    note_unavailable(out, item, None, reason);
    let caption = match item {
        ReportItem::GroundTrack => Text::ExampleGroundTrack,
        _ => Text::ExampleOrbit,
    };
    out.figures.push(Figure {
        item,
        case: None,
        subject: None,
        caption: t(ctx.lang, caption).to_owned(),
        file: None,
        x_label: String::new(),
        panels: Vec::new(),
        shaded: 0,
        notes,
        unavailable: Some(tr(ctx.lang, Text::NotAvailable, &[reason])),
    });
}
