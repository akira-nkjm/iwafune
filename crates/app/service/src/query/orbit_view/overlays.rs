//! 軌道のサンプルと同じ時刻の読み出し・地球の自転・地上局の可視の表示。

use super::{Sampled, range};
use crate::dto::{
    OrbitViewDistances, OrbitViewEarthOverlay, OrbitViewEarthSight, OrbitViewFootprint,
    OrbitViewHiddenInterval, OrbitViewReadouts, OrbitViewStationVisibility,
    OrbitViewVisibilityInterval,
};
use crate::units::quantity_auto;
use sat_analysis::comm::passes::pass_interval;
use sat_analysis::orbit::view::{Extent, split_at_date_line, viewer_visibility};
use sat_astro::ephem::CentralBody;
use sat_astro::ground::{GroundStation, GroundTrackPoint, footprint_circle, footprint_radius_rad};
use sat_astro::orbit::measures_range_from_earth;
use sat_astro::timeline::geometry::{body_distance_from_position_m, light_time_s};
use sat_units::typed::{Angle, Length, NamedKind, Time};
use std::fmt::Write;

// 地図は概略を描く。頂点の間隔は球面上の方位で均等。
const OUTLINE_SEGMENTS: usize = 16;
const MAP_UNITS_PER_DEG: u32 = 4;

pub(super) fn readouts(s: &Sampled) -> OrbitViewReadouts {
    let path = &s.view.path;
    let central = s.orbit.central();
    let distances = measures_range_from_earth(central, s.orbit.altitude_m())
        .then(|| distances(s))
        .flatten();
    OrbitViewReadouts {
        dates: path
            .t_s
            .iter()
            .map(|&t| s.start.plus_seconds(t).to_iso())
            .collect(),
        altitude: (central != CentralBody::Sun).then(|| {
            let si: Vec<f64> = path
                .r_m
                .iter()
                .map(|r| r.norm() - central.radius_m())
                .collect();
            displays(&si, Length::name())
        }),
        distances,
    }
}

/// 太陽・地球までの距離と、地球までの片道の光の伝搬時間（サンプルが空なら `None`）。
fn distances(s: &Sampled) -> Option<OrbitViewDistances> {
    let path = &s.view.path;
    let to = |body| -> Vec<f64> {
        path.t_s
            .iter()
            .zip(&path.r_m)
            .map(|(&t, &r)| {
                let epoch = s.start.plus_seconds(t);
                body_distance_from_position_m(s.orbit.central(), epoch, r, body)
            })
            .collect()
    };
    let earth = to(CentralBody::Earth);
    let light: Vec<f64> = earth.iter().map(|&d| light_time_s(d)).collect();
    let far = s.view.earth_distance_m?;
    let light_time = Extent {
        min: light_time_s(far.min),
        max: light_time_s(far.max),
    };
    Some(OrbitViewDistances {
        sun: displays(&to(CentralBody::Sun), Length::name()),
        earth: displays(&earth, Length::name()),
        light_time: displays(&light, Time::name()),
        earth_range: range(far, Length::name()),
        light_time_range: range(light_time, Time::name()),
    })
}

fn displays(si: &[f64], kind: &str) -> Vec<String> {
    si.iter().map(|&v| quantity_auto(v, kind).display).collect()
}

/// 日心の軌道の、地球への見通し（ほかの中心天体では `None`）。
pub(super) fn earth_sight(s: &Sampled) -> Option<OrbitViewEarthSight> {
    let hidden = s.view.earth_hidden.as_ref()?;
    Some(OrbitViewEarthSight {
        hidden: hidden
            .iter()
            .map(|r| OrbitViewHiddenInterval {
                start_s: r.start,
                end_s: r.end,
                start: s.start.plus_seconds(r.start).to_iso(),
                end: s.start.plus_seconds(r.end).to_iso(),
                duration: quantity_auto(r.end - r.start, Time::name()),
            })
            .collect(),
    })
}

pub(super) fn earth_overlay(
    s: &Sampled,
    stations: &[GroundStation],
) -> Option<OrbitViewEarthOverlay> {
    if s.orbit.central() != CentralBody::Earth {
        return None;
    }
    let path = &s.view.path;
    let first = s.start.gmst_unwrapped_rad();
    let angle = s.start.gmst_rad();
    let rotation_rad = path
        .t_s
        .iter()
        .map(|&t| {
            let rotation = angle + (s.start.plus_seconds(t).gmst_unwrapped_rad() - first);
            drawing_angle(rotation)
        })
        .collect();
    let (visibility, visibility_error) = match station_visibility(s, stations) {
        Ok(visibility) => (visibility, None),
        Err(e) => (Vec::new(), Some(e.to_string())),
    };
    Some(OrbitViewEarthOverlay {
        rotation_rad,
        visibility,
        visibility_error,
        footprints: footprints(s, stations),
        map_units_per_deg: MAP_UNITS_PER_DEG,
    })
}

fn station_visibility(
    s: &Sampled,
    stations: &[GroundStation],
) -> Result<Vec<OrbitViewStationVisibility>, sat_analysis::spec::AnalysisError> {
    if stations.is_empty() {
        return Ok(Vec::new());
    }
    let span = s.view.path.span_s;
    let out = viewer_visibility(&s.orbit, span, stations)?;
    Ok(out
        .stations
        .into_iter()
        .map(|station| OrbitViewStationVisibility {
            intervals: out
                .passes
                .iter()
                .filter(|pass| pass.station == station.station)
                .map(|pass| {
                    let (start_s, end_s) = pass_interval(pass, s.start, span);
                    OrbitViewVisibilityInterval {
                        start_s,
                        end_s,
                        max_elevation: quantity_auto(pass.max_elevation.value(), Angle::name()),
                    }
                })
                .collect(),
            station_id: station.station,
            total_visible: quantity_auto(station.total_contact.value(), Time::name()),
        })
        .collect())
}

fn footprints(s: &Sampled, stations: &[GroundStation]) -> Vec<OrbitViewFootprint> {
    let Some(track) = &s.view.ground_track else {
        return Vec::new();
    };
    let mut groups: Vec<(f64, OrbitViewFootprint)> = Vec::new();
    let radius_m = s.orbit.central().radius_m();
    for station in stations {
        let el = station.min_elevation.value();
        if let Some((_, footprint)) = groups.iter_mut().find(|(other, _)| *other == el) {
            footprint.station_ids.push(station.id.clone());
            continue;
        }
        let (radius_rad, map_outline) = track
            .iter()
            .zip(&s.view.path.r_m)
            .map(|(center, r)| {
                let angle = footprint_radius_rad(radius_m, r.norm(), el);
                (drawing_angle(angle), outline(center, angle))
            })
            .unzip();
        groups.push((
            el,
            OrbitViewFootprint {
                station_ids: vec![station.id.clone()],
                radius_rad,
                map_outline,
            },
        ));
    }
    groups.into_iter().map(|(_, footprint)| footprint).collect()
}

/// 描画の角を 1 マイクロラジアンに丸める。
fn drawing_angle(rad: f64) -> f64 {
    (rad * 1e6).round() / 1e6
}

/// 地図に置ける折れ線を、整数座標と相対 SVG コマンドで詰める。
fn outline(center: &GroundTrackPoint, radius_rad: f64) -> String {
    let circle = footprint_circle(center, radius_rad, OUTLINE_SEGMENTS);
    let grid = |deg: f64| (deg * f64::from(MAP_UNITS_PER_DEG)).round() as i32;
    let mut path = String::new();
    for segment in split_at_date_line(&circle) {
        if let Some(([lon, lat, _], rest)) = segment.split_first() {
            let (mut x, mut y) = (grid(*lon), grid(*lat));
            let _ = write!(path, "M{x} {y}");
            for (i, &[lon, lat, _]) in rest.iter().enumerate() {
                let (nx, ny) = (grid(lon), grid(lat));
                let (dx, dy) = (nx - x, ny - y);
                if i == 0 {
                    path.push('l');
                } else if dx >= 0 {
                    path.push(' ');
                }
                // SVG は負号を次の座標の始めとして読める。
                let separator = if dy < 0 { "" } else { " " };
                let _ = write!(path, "{dx}{separator}{dy}");
                (x, y) = (nx, ny);
            }
        }
    }
    path
}
