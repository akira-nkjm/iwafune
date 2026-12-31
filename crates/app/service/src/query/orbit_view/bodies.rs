//! 軌道ビューアの、区間のほかの部分: 日付つきの遷移の印（出発・通過・到着）、フレーム（中心天体ごとの見方）と描く天体、地上局。
//! 天体の位置は `sat_astro::ephem`（`CentralBody::position_eci_m`）、位置の列の取り方は `sat_analysis::orbit::view` が持つ。

use super::{Built, body_name, metres};
use crate::dto::{
    OrbitViewBodies, OrbitViewBody, OrbitViewBodyPath, OrbitViewBodyRole, OrbitViewEvent,
    OrbitViewEventKind, OrbitViewFrame, OrbitViewKind, OrbitViewStation,
};
use crate::units::quantity_auto;
use fune_model::design::{CentralBodyKind, Design};
use fune_projection::{Context, context::central_body, orbit_view::TransferMarks};
use sat_analysis::orbit::view::{body_path, body_path_points, heliocentric_period_s};
use sat_astro::ephem::{CentralBody, eci_to_ecliptic_j2000};
use sat_astro::time::Epoch;
use sat_units::typed::{Angle, Length, NamedKind};

/// 日付つきの遷移の印 1 つ（日付・天体・どの区間の軌道か）。
pub(super) struct Event {
    id: String,
    name: String,
    kind: OrbitViewEventKind,
    pub epoch: Epoch,
    body: CentralBody,
    /// 遷移を軌道にしている区間（`phases` の添字）
    pub leg: Option<usize>,
    central: Option<CentralBody>,
}

/// 区間を軌道にしている遷移ごとに、出発・通過・到着の印を作る。どの区間も使っていない遷移は、区間の無い印にする。
pub(super) fn events(design: &Design, built: &[Built], marks: &[TransferMarks]) -> Vec<Event> {
    let mut out = Vec::new();
    for m in marks {
        let name = design
            .maneuvers
            .get(m.maneuver.as_str())
            .map_or_else(String::new, |x| {
                fune_model::display_name::name_or_id(x.label.as_deref(), &m.maneuver)
            });
        let legs: Vec<Option<usize>> = built
            .iter()
            .enumerate()
            .filter(|(_, b)| b.leg.maneuver.as_deref() == Some(m.maneuver.as_str()))
            .map(|(i, _)| Some(i))
            .collect();
        for leg in if legs.is_empty() { vec![None] } else { legs } {
            let central = leg
                .and_then(|i| built[i].sampled.as_ref())
                .map(|s| s.orbit.central());
            let at = |kind, epoch, body| Event {
                id: m.maneuver.clone(),
                name: name.clone(),
                kind,
                epoch,
                body,
                leg,
                central,
            };
            if let Some(from) = m.from {
                out.push(at(OrbitViewEventKind::Maneuver, m.departure, from));
            }
            for (body, epoch) in &m.flybys {
                out.push(at(OrbitViewEventKind::Flyby, *epoch, *body));
            }
            if let Some(to) = m.to {
                out.push(at(OrbitViewEventKind::Arrival, m.arrival, to));
            }
        }
    }
    out
}

/// 印の表示（位置は日付の `body` の位置を、区間の中心天体から見たもの）。
pub(super) fn event_views(events: &[Event], origin: Option<Epoch>) -> Vec<OrbitViewEvent> {
    events
        .iter()
        .map(|e| {
            let position = e
                .central
                .map(|c| e.body.position_eci_m(e.epoch) - c.position_eci_m(e.epoch));
            OrbitViewEvent {
                id: e.id.clone(),
                name: e.name.clone(),
                kind: e.kind,
                epoch: e.epoch.to_iso(),
                t_s: e.epoch.seconds_since(origin.unwrap_or(e.epoch)),
                phase: e.leg.map(|i| i as u32),
                body: e.body,
                body_name: body_name(e.body),
                central: e.central,
                position_m: position.map(metres),
                ecliptic_m: position
                    .filter(|_| e.central == Some(CentralBody::Sun))
                    .map(|p| metres(eci_to_ecliptic_j2000(p))),
            }
        })
        .collect()
}

/// フレームと描く天体。
pub(super) struct Frames {
    pub frames: Vec<OrbitViewFrame>,
    pub bodies: Vec<OrbitViewBodies>,
}

/// 軌道を作れた区間を中心天体ごとにまとめ（最初に現れた順）、見方と描く天体を決める。
pub(super) fn frames(built: &[Built], epoch: Option<Epoch>, events: &[OrbitViewEvent]) -> Frames {
    let mut out = Frames {
        frames: Vec::new(),
        bodies: Vec::new(),
    };
    let Some(origin) = epoch else {
        return out;
    };
    let mut centrals: Vec<CentralBody> = Vec::new();
    for s in built.iter().filter_map(|b| b.sampled.as_ref()) {
        if !centrals.contains(&s.orbit.central()) {
            centrals.push(s.orbit.central());
        }
    }
    for central in centrals {
        let legs: Vec<usize> = built
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.sampled
                    .as_ref()
                    .is_some_and(|s| s.orbit.central() == central)
            })
            .map(|(i, _)| i)
            .collect();
        out.frames.push(OrbitViewFrame {
            central,
            name: body_name(central),
            views: views(central),
            phases: legs.iter().map(|i| *i as u32).collect(),
        });
        let frame = Span::of(built, &legs, origin);
        out.bodies.push(OrbitViewBodies {
            central,
            bodies: frame_bodies(central, &frame, events),
        });
    }
    out
}

/// 中心天体で意味のある見方（地上軌跡は自転のモデルがある天体、黄道面は日心）。
fn views(central: CentralBody) -> Vec<OrbitViewKind> {
    let mut v = vec![OrbitViewKind::Space];
    match central {
        CentralBody::Earth | CentralBody::Moon => v.push(OrbitViewKind::GroundTrack),
        CentralBody::Sun => v.push(OrbitViewKind::Ecliptic),
        _ => {}
    }
    v
}

/// フレームの区間がまたぐ期間（ミッションの時計）と、軌道の最大の半径。
pub(super) struct Span {
    pub origin: Epoch,
    pub from_s: f64,
    pub span_s: f64,
    pub max_radius_m: f64,
}

impl Span {
    pub fn of(built: &[Built], legs: &[usize], origin: Epoch) -> Self {
        let mut from = f64::INFINITY;
        let mut to = f64::NEG_INFINITY;
        let mut max_r = 0.0_f64;
        for s in legs.iter().filter_map(|i| built[*i].sampled.as_ref()) {
            let start = s.start.seconds_since(origin);
            from = from.min(start);
            to = to.max(start + s.span_s);
            max_r = s.view.path.r_m.iter().fold(max_r, |m, p| m.max(p.norm()));
        }
        Self {
            origin,
            from_s: from,
            span_s: to - from,
            max_radius_m: max_r,
        }
    }
}

/// 日心の図に出す惑星の軌道の半径の、軌道の最大の半径に対する比の上限（外側の惑星まで描かない）。
const REACH_MARGIN: f64 = 1.15;

/// フレームの描く天体: 中心天体、太陽（中心天体でなければ）、日心なら地球と、軌道が届く範囲の惑星、このフレームの印の天体。
fn frame_bodies(
    central: CentralBody,
    span: &Span,
    events: &[OrbitViewEvent],
) -> Vec<OrbitViewBody> {
    let mut wanted: Vec<(CentralBody, OrbitViewBodyRole)> =
        vec![(central, OrbitViewBodyRole::Central)];
    if central != CentralBody::Sun {
        wanted.push((CentralBody::Sun, OrbitViewBodyRole::Sun));
    }
    if central == CentralBody::Sun {
        wanted.extend(
            CentralBodyKind::ALL
                .iter()
                .map(|k| central_body(*k))
                .filter(|b| b.parent() == Some(CentralBody::Sun))
                // 地球は見通しの線の先なので、軌道が届かなくても描く
                .filter(|b| {
                    *b == CentralBody::Earth
                        || b.orbit_radius_m()
                            .is_some_and(|a| a <= REACH_MARGIN * span.max_radius_m)
                })
                .map(|b| (b, OrbitViewBodyRole::Other)),
        );
    }
    for e in events.iter().filter(|e| e.central == Some(central)) {
        if !wanted.iter().any(|(b, _)| *b == e.body) {
            wanted.push((e.body, OrbitViewBodyRole::Other));
        }
    }
    wanted
        .into_iter()
        .map(|(body, role)| OrbitViewBody {
            body,
            name: body_name(body),
            role,
            radius: quantity_auto(body.radius_m(), Length::name()),
            path: (role != OrbitViewBodyRole::Central)
                .then(|| body_positions(central, body, span))
                .flatten(),
        })
        .collect()
}

/// 天体の位置の列。日心の惑星は、期間が公転周期より短ければ 1 周分まで伸ばす（軌道の形を見せる）。
fn body_positions(
    central: CentralBody,
    body: CentralBody,
    span: &Span,
) -> Option<OrbitViewBodyPath> {
    let period = if central == CentralBody::Sun {
        heliocentric_period_s(body)
    } else {
        heliocentric_period_s(central)
    };
    let length = if central == CentralBody::Sun {
        span.span_s.max(period.unwrap_or(0.0))
    } else {
        span.span_s
    };
    let points = body_path_points(length, period);
    let (t_s, r_m) = body_path(central, body, span.origin, (span.from_s, length), points).ok()?;
    Some(OrbitViewBodyPath {
        t_s,
        position_m: r_m.iter().map(|v| metres(*v)).collect(),
        ecliptic_m: (central == CentralBody::Sun).then(|| {
            r_m.iter()
                .map(|v| metres(eci_to_ecliptic_j2000(*v)))
                .collect()
        }),
    })
}

/// 地上局（地球のまわりの軌道があるときだけ）。
pub(super) fn stations(
    ctx: &Context<'_>,
    stations: &[sat_astro::ground::GroundStation],
) -> Vec<OrbitViewStation> {
    stations
        .iter()
        .map(|g| {
            let label = ctx
                .design
                .conditions
                .ground
                .get(&g.id)
                .and_then(|x| x.label.as_deref());
            OrbitViewStation {
                name: fune_model::display_name::name_or_id(label, &g.id),
                latitude_deg: g.latitude.value().to_degrees(),
                longitude_deg: g.longitude.value().to_degrees(),
                latitude: quantity_auto(g.latitude.value(), Angle::name()),
                longitude: quantity_auto(g.longitude.value(), Angle::name()),
                position_ecef_m: metres(sat_astro::earth::geodetic_to_ecef(
                    g.latitude.value(),
                    g.longitude.value(),
                    g.altitude.value(),
                )),
                altitude: quantity_auto(g.altitude.value(), Length::name()),
                min_elevation: quantity_auto(g.min_elevation.value(), Angle::name()),
                min_elevation_deg: g.min_elevation.value().to_degrees(),
                id: g.id.clone(),
            }
        })
        .collect()
}
