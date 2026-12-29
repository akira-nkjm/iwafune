//! 軌道の図と地上軌跡の図の組み立て: 表示（`OrbitView`）の点・蝕・天体・印を平面に投影し、図の範囲と目盛りを決める。

use super::{Drawn, name, phase_name};
use crate::dto::{
    OrbitView, OrbitViewBodyRole, OrbitViewEvent, OrbitViewEventKind, OrbitViewFrame,
};
use crate::report::Ctx;
use crate::report::column::label_of;
use fune_report::globe::{self, P3};
use fune_report::labels::{Text, t, tr};
use fune_report::plot::{Body, Layer, Mark, Plot, Pt, Ruler};
use sat_astro::ephem::CentralBody;
use sat_units::parse_unit;

/// 図の範囲の余白（範囲の大きさに対する比）と、横に対する縦の下限（真横から見た軌道が細い帯にならないように）。
const PAD: f64 = 0.06;
const MIN_ASPECT: f64 = 0.45;
/// 天体の格子線を描く、図の幅に対する半径の比の下限（小さい円の中では線がつぶれる）。
const GRATICULE_MIN_RATIO: f64 = 0.05;
/// 2 つの軌道を同じ線とみなす、軌道の大きさに対する離れの比（図の幅 640 で 0.1 に届かず、線の太さに隠れる）。
const SAME_LINE: f64 = 1e-4;
/// 地図の目盛りの間隔 [deg]。
const MAP_STEP_DEG: f64 = 30.0;

/// 図の層 1 つにする区間（線はどれも同じ）。
struct Group<'a, 'v> {
    /// 区間の名前を並べたもの
    label: String,
    /// 線を描く区間（まとめた区間の先頭）
    line: &'a Drawn<'v>,
    /// まとめた区間の蝕（始めと終わりの秒。同じ区間は 1 回だけ）
    eclipses: Vec<(f64, f64)>,
}

/// 区間を図の層にまとめる。`same` の区間（設計の軌道を使う複数のフェーズなど）は線が重なって見分けられないので、
/// 1 つの層にして名前を並べる。蝕は元期で変わるので、まとめた区間のものをすべて残す。
fn grouped<'a, 'v>(
    ctx: &Ctx,
    view: &OrbitView,
    phases: &'a [Drawn<'v>],
    same: impl Fn(&Drawn, &Drawn) -> bool,
) -> Vec<Group<'a, 'v>> {
    let mut out: Vec<Group> = Vec::new();
    for d in phases {
        let name = phase_name(ctx, d.phase);
        let spans = eclipse_spans(view, d);
        if let Some(g) = out.iter_mut().find(|g| same(g.line, d)) {
            g.label = format!("{}, {name}", g.label);
            for s in spans {
                if !g.eclipses.contains(&s) {
                    g.eclipses.push(s);
                }
            }
        } else {
            out.push(Group {
                label: name,
                line: d,
                eclipses: spans.collect(),
            });
        }
    }
    out
}

/// 軌道の図で同じ線になる区間（元期が違っても、中心天体から見た軌道が同じなら同じ線）。同じ番号の点どうしの離れが、軌道の
/// 大きさの [`SAME_LINE`] 倍まで（月のまわりの軌道は、元期が違うと月の軸の動きで数 m ずれる）。
fn same_orbit(a: &Drawn, b: &Drawn) -> bool {
    let (a, b) = (a.path, b.path);
    let size = |p: P3| p[0].hypot(p[1]).hypot(p[2]);
    let limit = SAME_LINE * a.position_m.iter().map(|&p| size(p)).fold(0.0, f64::max);
    a.repeats == b.repeats
        && a.position_m.len() == b.position_m.len()
        && (a.span_s - b.span_s).abs() <= SAME_LINE * a.span_s
        && a.position_m
            .iter()
            .zip(&b.position_m)
            .all(|(p, q)| size(std::array::from_fn(|i| p[i] - q[i])) <= limit)
}

/// 地上軌跡の図で同じ線になる区間。
fn same_track(a: &Drawn, b: &Drawn) -> bool {
    a.phase.ground_track == b.phase.ground_track
}

/// 太陽のまわりの線の、最初の 1 周（内側の惑星は期間の中で何周もするので、破線が重なって実線に見えないように）。
fn first_turn(line: &[Pt]) -> &[Pt] {
    let mut angle = 0.0;
    for (i, w) in line.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        angle += (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]);
        if angle.abs() >= std::f64::consts::TAU {
            return &line[..i + 2];
        }
    }
    line
}

/// 日心の軌道: 黄道面への射影（太陽が原点）。惑星の軌道を破線の輪に、遷移の印を名前つきで描く。
pub(super) fn ecliptic_plot(
    ctx: &Ctx,
    view: &OrbitView,
    frame: &OrbitViewFrame,
    phases: &[Drawn],
) -> Plot {
    let flat = |line: &[P3]| -> Vec<Pt> { line.iter().map(|p| [p[0], p[1]]).collect() };
    let layers = grouped(ctx, view, phases, same_orbit)
        .into_iter()
        .map(|g| {
            let path = g.line.path;
            let points = path.ecliptic_m.as_deref().unwrap_or_default();
            Layer {
                label: g.label,
                lines: vec![flat(points)],
                hidden: Vec::new(),
                shade: g
                    .eclipses
                    .iter()
                    .map(|&w| flat(&slice(&path.t_s, points, w)))
                    .collect(),
            }
        })
        .collect();
    let rings = view
        .bodies
        .iter()
        .filter(|b| b.central == frame.central)
        .flat_map(|b| &b.bodies)
        .filter(|b| b.role == OrbitViewBodyRole::Other)
        .filter_map(|b| b.path.as_ref()?.ecliptic_m.as_ref())
        .map(|line| first_turn(&flat(line)).to_vec())
        .collect();
    let marks = marks(ctx, view, frame, |e| e.ecliptic_m.map(|p| [p[0], p[1]]));
    fit(
        ctx,
        frame,
        central_body(ctx, view, frame),
        Drawing {
            layers,
            rings,
            marks,
        },
    )
}

/// 天体のまわりの軌道: 決まった向きから見た平行投影。天体に隠れる部分を分ける。
pub(super) fn space_plot(
    ctx: &Ctx,
    view: &OrbitView,
    frame: &OrbitViewFrame,
    phases: &[Drawn],
) -> Plot {
    let body = central_body(ctx, view, frame);
    let radius = body.radius;
    let layers = grouped(ctx, view, phases, same_orbit)
        .into_iter()
        .map(|g| {
            let path = g.line.path;
            let line = globe::project(&path.position_m, radius);
            Layer {
                label: g.label,
                lines: line.visible,
                hidden: line.hidden,
                shade: g
                    .eclipses
                    .iter()
                    .flat_map(|&w| {
                        globe::project(&slice(&path.t_s, &path.position_m, w), radius).visible
                    })
                    .collect(),
            }
        })
        .collect();
    // 中心天体そのものの印（遷移の出発）は原点に重なるので描かない
    let marks = marks(ctx, view, frame, |e| {
        (e.body != frame.central)
            .then(|| globe::point(e.position_m?))
            .flatten()
    });
    fit(
        ctx,
        frame,
        body,
        Drawing {
            layers,
            rings: Vec::new(),
            marks,
        },
    )
}

/// 描く線と印（範囲を決める前）。
struct Drawing {
    layers: Vec<Layer>,
    rings: Vec<Vec<Pt>>,
    marks: Vec<Mark>,
}

/// すべてが入る範囲を決めて図にする（目盛りは呼び出し側が範囲から決める）。
fn fit(ctx: &Ctx, frame: &OrbitViewFrame, body: Body, d: Drawing) -> Plot {
    let r = body.radius;
    let mut min = [-r, -r];
    let mut max = [r, r];
    let lines = d
        .layers
        .iter()
        .flat_map(|l| l.lines.iter().chain(&l.hidden));
    let points = lines
        .chain(&d.rings)
        .flatten()
        .chain(d.marks.iter().map(|m| &m.at));
    for p in points.filter(|p| p[0].is_finite() && p[1].is_finite()) {
        for k in 0..2 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    let width = max[0] - min[0];
    let short = (MIN_ASPECT * width - (max[1] - min[1])).max(0.0) / 2.0;
    let pad = PAD * width.max(max[1] - min[1]);
    let min = [min[0] - pad, min[1] - short - pad];
    let max = [max[0] + pad, max[1] + short + pad];
    // 格子線は地球だけ（J2000 の赤道と極が、ほかの天体の自転の軸とは合わない）
    let grid = frame.central == CentralBody::Earth && r > GRATICULE_MIN_RATIO * (max[0] - min[0]);
    Plot {
        min,
        max,
        outline: if grid {
            globe::graticule(r)
        } else {
            Vec::new()
        },
        rings: d.rings,
        body: Some(body),
        layers: d.layers,
        marks: d.marks,
        ruler: Ruler::Bar {
            length: 0.0,
            label: String::new(),
        },
        shade_label: t(ctx.lang, Text::Eclipse).to_owned(),
    }
}

/// 地上軌跡の地図（経度 ±180°、緯度 ±90°）。
pub(super) fn map_plot(ctx: &Ctx, view: &OrbitView, earth: bool, phases: &[Drawn]) -> Plot {
    let layers = grouped(ctx, view, phases, same_track)
        .into_iter()
        .filter_map(|g| Some((g.line.phase.ground_track.as_ref()?, g)))
        .map(|(track, g)| Layer {
            label: g.label,
            lines: track.segments.clone(),
            hidden: Vec::new(),
            shade: g
                .eclipses
                .iter()
                .flat_map(|&w| {
                    let parts = track.segments.iter().zip(&track.t_s);
                    parts.map(move |(points, t_s)| slice(t_s, points, w))
                })
                .collect(),
        })
        .collect();
    let stations = view.stations.iter().filter(|_| earth).map(|s| Mark {
        name: s.name.clone(),
        at: [s.longitude_deg, s.latitude_deg],
    });
    Plot {
        min: [-180.0, -90.0],
        max: [180.0, 90.0],
        outline: if earth {
            view.coastline.clone()
        } else {
            Vec::new()
        },
        rings: Vec::new(),
        body: None,
        layers,
        marks: stations.collect(),
        ruler: Ruler::Axes {
            x_label: axis_label(ctx, Text::Longitude),
            y_label: axis_label(ctx, Text::Latitude),
            step: MAP_STEP_DEG,
        },
        shade_label: t(ctx.lang, Text::Eclipse).to_owned(),
    }
}

pub(super) fn axis_label(ctx: &Ctx, text: Text) -> String {
    format!("{} [{}]", t(ctx.lang, text), label_of("deg"))
}

fn central_body(ctx: &Ctx, view: &OrbitView, frame: &OrbitViewFrame) -> Body {
    let bodies = view.bodies.iter().filter(|b| b.central == frame.central);
    let radius = bodies
        .flat_map(|b| &b.bodies)
        .find(|b| b.role == OrbitViewBodyRole::Central)
        .map_or(0.0, |b| b.radius.si);
    Body {
        name: name(ctx.lang, &frame.name),
        radius,
    }
}

/// フレームの遷移の印（`at` が位置を返すもの）。
fn marks(
    ctx: &Ctx,
    view: &OrbitView,
    frame: &OrbitViewFrame,
    at: impl Fn(&OrbitViewEvent) -> Option<Pt>,
) -> Vec<Mark> {
    let events = view
        .events
        .iter()
        .filter(|e| e.central == Some(frame.central));
    events
        .filter_map(|e| {
            let text = match e.kind {
                OrbitViewEventKind::Maneuver => Text::MarkDeparture,
                OrbitViewEventKind::Flyby => Text::MarkFlyby,
                OrbitViewEventKind::Arrival => Text::MarkArrival,
            };
            Some(Mark {
                name: tr(ctx.lang, text, &[&e.name, &name(ctx.lang, &e.body_name)]),
                at: at(e)?,
            })
        })
        .collect()
}

/// 区間の蝕（始めと終わりの秒。本影と半影）。
fn eclipse_spans<'a>(view: &'a OrbitView, d: &Drawn) -> impl Iterator<Item = (f64, f64)> + 'a {
    let index = d.index;
    let own = view.eclipses.iter().filter(move |e| e.phase == index);
    own.map(|e| (e.start_s, e.end_s))
}

pub(super) fn shaded(view: &OrbitView, phases: &[Drawn]) -> usize {
    phases.iter().map(|d| eclipse_spans(view, d).count()).sum()
}

/// 折れ線のうち、時刻が `from`〜`to` の部分（端は前後の点の線形補間）。`t` は昇順。
fn slice<const N: usize>(t: &[f64], points: &[[f64; N]], (from, to): (f64, f64)) -> Vec<[f64; N]> {
    let mut out = Vec::new();
    for (ts, ps) in t.windows(2).zip(points.windows(2)) {
        let (a, b) = (from.max(ts[0]), to.min(ts[1]));
        if a >= b {
            continue;
        }
        let at = |x: f64| {
            let k = (x - ts[0]) / (ts[1] - ts[0]);
            std::array::from_fn(|i| ps[0][i] + k * (ps[1][i] - ps[0][i]))
        };
        if out.is_empty() {
            out.push(at(a));
        }
        out.push(at(b));
    }
    out
}

/// `target`（SI）以下で、`unit` で 1・2・5 × 10ⁿ になる長さの棒。
pub(super) fn bar(target: f64, unit: &str) -> Ruler {
    let scale = parse_unit(unit).map_or(1.0, |u| u.to_si(1.0));
    let x = target / scale;
    let round = (-6..=15).flat_map(|n| [1.0, 2.0, 5.0].map(|k| k * 10f64.powi(n)));
    let value = round.take_while(|v| *v <= x).last().unwrap_or(x);
    Ruler::Bar {
        length: value * scale,
        label: format!("{value} {}", label_of(unit)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 端は前後の点の線形補間、中の点はそのまま。範囲の外なら空。
    #[test]
    fn a_slice_interpolates_its_ends() {
        let t = [0.0, 10.0, 20.0];
        let p = [[0.0, 0.0], [10.0, 0.0], [10.0, 20.0]];
        assert_eq!(
            slice(&t, &p, (5.0, 15.0)),
            [[5.0, 0.0], [10.0, 0.0], [10.0, 10.0]]
        );
        assert_eq!(slice(&t, &p, (-5.0, 99.0)), p);
        assert!(slice(&t, &p, (30.0, 40.0)).is_empty());
    }

    /// 2 周半の円は、始めの点に戻る所まで（1 周を等分した 36 区間なら 37 点）。1 周に満たない線はそのまま。
    #[test]
    fn a_ring_is_cut_after_one_turn() {
        let arc = |n: i32| -> Vec<Pt> {
            let angle = |i: i32| (f64::from(i) * 10.0 + 0.001 * f64::from(i)).to_radians();
            (0..=n).map(|i| [angle(i).cos(), angle(i).sin()]).collect()
        };
        assert_eq!(first_turn(&arc(90)).len(), 37);
        assert_eq!(first_turn(&arc(20)).len(), 21);
    }

    #[test]
    fn the_scale_bar_is_a_round_length_in_the_display_unit() {
        let of = |si: f64, unit: &str| match bar(si, unit) {
            Ruler::Bar { length, label } => (length, label),
            Ruler::Axes { .. } => unreachable!(),
        };
        let (length, label) = of(4.2e6, "km");
        assert!(
            (length - 2e6).abs() < 1e-3 && label == "2000 km",
            "{length} {label}"
        );
        let (length, label) = of(0.7 * 149_597_870_700.0, "AU");
        assert!((length - 0.5 * 149_597_870_700.0).abs() < 1.0, "{length}");
        assert!(label == "0.5 AU", "{label}");
    }
}
