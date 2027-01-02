//! 軌道ビューア（`GET /orbit/view`・`fune orbit view`）: ミッション全体の軌道を、フェーズごとの間引きサンプル・地上軌跡・蝕・
//! マヌーバと通過の印・描く天体・地上局・見方（フレーム）にして返す。**描画に要るデータはここで作り、Web は並べるだけ。**
//!
//! 入力は `fune_projection::orbit_view`（区間ごとの軌道・遷移の印・地上局）、サンプルの取り方は `sat_analysis::orbit::view`
//! （上限と間引きの規則はそちら）。伝播・蝕・座標・天体の位置の実装は sat-astro のまま使う。このモジュールは DTO にするだけ
//! （表示名・整形した量・添字・ミッションの時計）。軌道を作れない区間は、その理由（不足入力）を持つ区間として返し、全体は落とさない。
//!
//! | モジュール | 中身 |
//! |---|---|
//! | `bodies` | 描く天体（フレームごと）・印・地上局 |
//! | `maneuvers` | 区間に属するマヌーバ（名前と ΔV） |
//! | `overlays` | 自転・地上局の可視・読み出し |
//! | `rotating` | 回転座標系（2 天体が共に回る座標系）の軌跡・印・天体 |

mod bodies;
mod maneuvers;
mod overlays;
mod rotating;

use crate::dto::{
    OrbitView, OrbitViewEclipse, OrbitViewEclipseKind, OrbitViewGroundTrack, OrbitViewLimits,
    OrbitViewName, OrbitViewPath, OrbitViewPhase, OrbitViewPhaseKind, OrbitViewRange,
};
use crate::units::quantity_auto;
use crate::workspace::Snapshot;
use fune_model::design::OrbitSource;
use fune_projection::{Context, orbit_view as input};
use sat_analysis::orbit::view::{
    BASE_INTERVALS, BODY_PATH_POINTS, EclipseKind, Extent, LegView, MANY_TURN_DEG,
    MANY_TURN_MAX_POINTS, MAX_POINTS, MAX_TURN_DEG, leg_view, split_at_date_line,
};
use sat_analysis::orbit::{GeometrySpanBasis, geometry::leg_span};
use sat_astro::ephem::{CentralBody, eci_to_ecliptic_j2000};
use sat_astro::ground::{GroundStation, coastline_deg, coastline_unit_sphere};
use sat_astro::math::Vec3;
use sat_astro::orbit::Trajectory;
use sat_astro::time::Epoch;
use sat_units::typed::{Angle, Length, NamedKind, Time};

/// 軌道を作れて、サンプルも取れた区間。
pub(super) struct Sampled {
    pub orbit: Trajectory,
    pub view: LegView,
    pub start: Epoch,
    pub span_s: f64,
    pub basis: GeometrySpanBasis,
}

/// 区間 1 つ（入力と、サンプルできたときはその結果）。
pub(super) struct Built {
    pub leg: input::ViewLeg,
    pub sampled: Option<Sampled>,
    pub missing: Vec<fune_projection::MissingInput>,
    pub error: Option<String>,
}

/// 軌道ビューアの表示（保存されたスナップショットから）。
pub(crate) fn orbit_view(s: &Snapshot) -> OrbitView {
    let ctx = Context::bare(&s.design, &s.resolved);
    let built: Vec<Built> = input::legs(&ctx)
        .into_iter()
        .map(|leg| build(s, leg))
        .collect();
    let marks = input::transfers(&s.design);
    let events = bodies::events(&s.design, &built, &marks);
    let epoch = mission_epoch(&built, &events);
    let undated = maneuvers::undated(&s.design, &built, &marks);
    let delta_v = maneuvers::delta_v_by_id(&ctx, &built, &undated);
    let stations = if built.iter().any(|b| {
        b.sampled
            .as_ref()
            .is_some_and(|s| s.orbit.central() == CentralBody::Earth)
    }) {
        input::stations(&ctx)
    } else {
        Vec::new()
    };
    let phases: Vec<OrbitViewPhase> = built
        .iter()
        .map(|b| phase(&s.design, b, epoch, &delta_v, &stations))
        .collect();
    let events = bodies::event_views(&events, epoch);
    let frames = bodies::frames(&built, epoch, &events);
    let rotating_frames = rotating::rotating_frames(&built, epoch, &events);
    let coast = needs_coastline(&built);
    OrbitView {
        epoch: epoch.map(|e| e.to_iso()),
        frames: frames.frames,
        phases,
        eclipses: eclipses(&built),
        events,
        bodies: frames.bodies,
        rotating_frames,
        stations: bodies::stations(&ctx, &stations),
        undated_maneuvers: undated
            .iter()
            .map(|m| maneuvers::view(m, m.id.as_str(), &delta_v))
            .collect(),
        coastline: if coast {
            coastline_deg().to_vec()
        } else {
            Vec::new()
        },
        coastline_unit_sphere: if coast {
            coastline_unit_sphere()
        } else {
            Vec::new()
        },
        limits: OrbitViewLimits {
            max_points: MAX_POINTS as u32,
            base_intervals: BASE_INTERVALS as u32,
            max_turn_deg: MAX_TURN_DEG,
            many_turn_max_points: MANY_TURN_MAX_POINTS as u32,
            many_turn_deg: MANY_TURN_DEG,
            body_points: BODY_PATH_POINTS as u32,
        },
    }
}

/// 地球の海岸線を返すか（地球の地上軌跡がある区間があるとき。設計によらない同じ線で、大きいので使わないときは返さない）。
fn needs_coastline(built: &[Built]) -> bool {
    built
        .iter()
        .filter_map(|b| b.sampled.as_ref())
        .any(|s| s.orbit.central() == CentralBody::Earth && s.view.ground_track.is_some())
}

/// 区間の軌道からサンプルを取る（軌道を作れなければ不足入力、サンプルを取れなければその理由を残す）。
fn build(s: &Snapshot, leg: input::ViewLeg) -> Built {
    let (orbit, missing) = match &leg.orbit {
        Ok(o) => (
            Some(o.clone()),
            crate::fixes::complete(s, leg.missing.clone().into_vec()),
        ),
        Err(m) => (None, crate::fixes::complete(s, m.clone().into_vec())),
    };
    let Some(orbit) = orbit else {
        return Built {
            leg,
            sampled: None,
            missing,
            error: None,
        };
    };
    let cycle = orbit.cycle();
    let (span_s, basis) = leg_span(cycle, leg.duration);
    match leg_view(&orbit) {
        Ok(view) => Built {
            sampled: Some(Sampled {
                start: orbit.epoch(),
                orbit,
                view,
                span_s,
                basis,
            }),
            leg,
            missing,
            error: None,
        },
        Err(e) => Built {
            leg,
            sampled: None,
            missing,
            error: Some(e.to_string()),
        },
    }
}

/// ミッションの時計の原点: 軌道を作れた区間の始めと、区間に載る印の日のうち最も早い日。
fn mission_epoch(built: &[Built], events: &[bodies::Event]) -> Option<Epoch> {
    built
        .iter()
        .filter_map(|b| b.sampled.as_ref().map(|s| s.start))
        .chain(events.iter().filter(|e| e.leg.is_some()).map(|e| e.epoch))
        .min_by(|a, b| a.j2000_s.total_cmp(&b.j2000_s))
}

/// 区間 1 つの表示。
fn phase(
    design: &fune_model::design::Design,
    b: &Built,
    epoch: Option<Epoch>,
    delta_v: &std::collections::BTreeMap<String, f64>,
    stations: &[GroundStation],
) -> OrbitViewPhase {
    let name = b.leg.phase.as_deref().map(|id| {
        let label = design.phases.get(id).and_then(|p| p.label.as_deref());
        fune_model::display_name::name_or_id(label, id)
    });
    let s = b.sampled.as_ref();
    let central = s.map_or(b.leg.central, |s| s.orbit.central());
    let clock = |e: Epoch| epoch.map(|o| e.seconds_since(o));
    let end = s.map(|s| s.start.plus_seconds(s.span_s));
    OrbitViewPhase {
        id: b.leg.phase.clone(),
        name,
        orbit_label: b.leg.orbit_label.clone(),
        kind: kind(b.leg.source),
        central,
        start: s.map(|s| s.start.to_iso()),
        end: end.map(|e| e.to_iso()),
        start_s: s.and_then(|s| clock(s.start)),
        end_s: end.and_then(clock),
        duration: s.map(|s| quantity_auto(s.span_s, Time::name())),
        span_basis: s.map(|s| s.basis),
        period: s
            .and_then(|s| s.orbit.cycle().period_s())
            .map(|p| quantity_auto(p, Time::name())),
        altitude: s
            .filter(|_| central != CentralBody::Sun)
            .map(|s| distance_range(&s.view, central.radius_m())),
        sun_distance: s
            .filter(|_| central == CentralBody::Sun)
            .map(|s| distance_range(&s.view, 0.0)),
        path: s.map(|s| path(&s.view, central)),
        ground_track: s.and_then(|s| ground_track(&s.view)),
        readouts: s.map(overlays::readouts),
        earth_overlay: s.and_then(|s| overlays::earth_overlay(s, stations)),
        earth_sight: s.and_then(overlays::earth_sight),
        maneuvers: maneuvers::of_phase(design, b, delta_v),
        missing: b.missing.clone(),
        error: b.error.clone(),
    }
}

fn ground_track(view: &LegView) -> Option<OrbitViewGroundTrack> {
    let split = split_at_date_line(view.ground_track.as_ref()?);
    Some(OrbitViewGroundTrack {
        segments: split
            .iter()
            .map(|seg| {
                seg.iter()
                    .map(|&[lon, lat, _]| [round4(lon), round4(lat)])
                    .collect()
            })
            .collect(),
        t_s: split
            .iter()
            .map(|seg| seg.iter().map(|p| round4(p[2])).collect())
            .collect(),
    })
}

fn kind(source: OrbitSource) -> OrbitViewPhaseKind {
    match source {
        OrbitSource::Elements => OrbitViewPhaseKind::Orbit,
        OrbitSource::Transfer => OrbitViewPhaseKind::Transfer,
        OrbitSource::State => OrbitViewPhaseKind::State,
        OrbitSource::Libration => OrbitViewPhaseKind::Libration,
        OrbitSource::Table => OrbitViewPhaseKind::Table,
    }
}

/// SI の値の範囲の表示。`kind` は量の種類の名前。
pub(super) fn range(si: Extent, kind: &str) -> OrbitViewRange {
    OrbitViewRange {
        min: quantity_auto(si.min, kind),
        max: quantity_auto(si.max, kind),
    }
}

/// 中心からの距離の範囲から `base` を引いた範囲（高度なら中心天体の半径、中心からの距離なら 0）。
fn distance_range(view: &LegView, base: f64) -> OrbitViewRange {
    let Extent { min, max } = view.radius_m;
    range(
        Extent {
            min: min - base,
            max: max - base,
        },
        Length::name(),
    )
}

fn path(view: &LegView, central: CentralBody) -> OrbitViewPath {
    OrbitViewPath {
        t_s: view.path.t_s.clone(),
        position_m: view.path.r_m.iter().map(|v| metres(*v)).collect(),
        ecliptic_m: (central == CentralBody::Sun).then(|| {
            view.path
                .r_m
                .iter()
                .map(|v| metres(eci_to_ecliptic_j2000(*v)))
                .collect()
        }),
        span_s: view.path.span_s,
        repeats: view.path.repeats,
        coarse_turn: view
            .path
            .coarse_turn_rad
            .map(|a| quantity_auto(a, Angle::name())),
        revolution_s: view.path.revolution_s,
        revolution_starts_s: view
            .path
            .revolution_starts_s
            .iter()
            .map(|t| round4(*t))
            .collect(),
    }
}

/// 位置を 1 m に丸めて配列にする（JSON の大きさを抑える。描画には十分）。
pub(super) fn metres(v: Vec3) -> [f64; 3] {
    [v.x.round(), v.y.round(), v.z.round()]
}

fn round4(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

/// 蝕の区間（区間の並びの順、区間の中は時刻の順）。
fn eclipses(built: &[Built]) -> Vec<OrbitViewEclipse> {
    built
        .iter()
        .enumerate()
        .filter_map(|(i, b)| Some((i, b.sampled.as_ref()?)))
        .flat_map(|(i, s)| {
            s.view.eclipses.iter().map(move |w| OrbitViewEclipse {
                phase: i as u32,
                caster: w.caster,
                kind: match w.kind {
                    EclipseKind::Umbra => OrbitViewEclipseKind::Umbra,
                    EclipseKind::Penumbra => OrbitViewEclipseKind::Penumbra,
                },
                start_s: w.start_s,
                end_s: w.end_s,
                start: s.start.plus_seconds(w.start_s).to_iso(),
                end: s.start.plus_seconds(w.end_s).to_iso(),
                duration: quantity_auto(w.end_s - w.start_s, Time::name()),
            })
        })
        .collect()
}

/// 天体の日英の表示名（語彙 `central_body`）。
pub(super) fn body_name(body: CentralBody) -> OrbitViewName {
    let id = body_id(body);
    match fune_model::builtin::enum_label("central_body", &id) {
        Some(l) => OrbitViewName {
            label: l.label.clone(),
            label_en: l.label_en.clone(),
        },
        None => OrbitViewName {
            label: id,
            label_en: None,
        },
    }
}

/// 天体の綴り（`CentralBody` の JSON と同じ。語彙の値）。
pub(crate) fn body_id(body: CentralBody) -> String {
    serde_json::to_value(body)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}
