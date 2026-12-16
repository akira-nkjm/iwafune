//! 局ごとの「回線が閉じる最低仰角」と、それを重ねた局の一覧（`comm.data_throughput` の部品）。

use super::{
    DataThroughputInput, DataThroughputLink, DataThroughputLinkClosure,
    DataThroughputStationClosure,
};
use crate::comm::link_budget::range::{
    earth_range_over_mission, link_range, station_range_over_mission, uses_station_range,
};
use crate::comm::passes::SearchWindow;
use crate::spec::AnalysisError;
use sat_astro::ground::{GroundStation, earth_range};
use sat_astro::orbit::Trajectory;
use sat_units::typed::{Angle, Qty};

/// 局に使う回線の条件（その局の専用）。
fn link_for<'a>(input: &'a DataThroughputInput, station: &str) -> Option<&'a DataThroughputLink> {
    input
        .station_links
        .iter()
        .find(|s| s.station == station)
        .map(|s| &s.link)
}

/// 局ごとの成立判定。月周回は回線バジェットと同じ軌道と期間を使い、パス探索の epoch と β は当てない。
pub(super) fn station_closures(
    input: &DataThroughputInput,
    w: &SearchWindow,
) -> Result<Vec<DataThroughputStationClosure>, AnalysisError> {
    let lunar_orbit = uses_station_range(input.sampling.orbit.central())
        .then(|| input.range_orbit.as_ref().unwrap_or(&input.sampling.orbit));
    let far = match (input.station_links.is_empty(), lunar_orbit) {
        (false, Some(orbit)) => Some(earth_range_over_mission(orbit, input.range_duration)?),
        (false, None) if w.orbit.ranges_from_earth() => {
            Some(earth_range(&w.orbit, w.start, w.span_s, w.step_s)?)
        }
        _ => None,
    };
    let counted = input.stations.iter().map(|st| {
        let mut result = DataThroughputStationClosure {
            station: st.id.clone(),
            closure: DataThroughputLinkClosure::NotEvaluated,
            range: Default::default(),
        };
        let Some(link) = link_for(input, &st.id) else {
            return Ok(result);
        };
        let Some(earth_range) = far.as_ref() else {
            result.closure = earth_orbit_closure(input, link, &w.orbit)?;
            return Ok(result);
        };
        let orbit = lunar_orbit.unwrap_or(&w.orbit);
        let station_range = lunar_orbit
            .map(|orbit| station_range_over_mission(st, orbit, input.range_duration))
            .transpose()?
            .flatten();
        let range = link_range(
            orbit.central(),
            orbit.altitude_m().map(Qty::from_raw),
            st.min_elevation,
            Some(earth_range),
            station_range.as_ref(),
        )?;
        let margin = link.rf.eb_n0_margin_db(
            range.max_m,
            input.downlink_rate.value(),
            link.required_eb_n0_db,
        );
        result.range.slant_range = lunar_orbit.map(|_| range.max());
        result.range.margin_db = lunar_orbit.map(|_| margin.into());
        result.closure =
            at_elevation((margin >= input.required_margin_db().value()).then_some(0.0));
        Ok(result)
    });
    let without_band = input.stations_without_band.iter().map(|id| {
        Ok(DataThroughputStationClosure {
            station: id.clone(),
            closure: DataThroughputLinkClosure::NoBandSettings,
            range: Default::default(),
        })
    });
    counted.chain(without_band).collect()
}

/// 地球周回の成立仰角。平均高度（長半径 − 地球の半径）を使う。
fn earth_orbit_closure(
    input: &DataThroughputInput,
    link: &DataThroughputLink,
    orbit: &Trajectory,
) -> Result<DataThroughputLinkClosure, AnalysisError> {
    let altitude = orbit.altitude_m().ok_or_else(|| {
        AnalysisError::InvalidInput(
            "The downlink closure needs an orbit given by Kepler elements (it uses the altitude)"
                .to_owned(),
        )
    })?;
    if altitude <= 0.0 {
        return Err(AnalysisError::InvalidInput(
            "Orbit altitude is negative".to_owned(),
        ));
    }
    Ok(at_elevation(link.rf.min_elevation_for_margin(
        orbit.central().radius_m(),
        altitude,
        input.downlink_rate.value(),
        link.required_eb_n0_db,
        input.required_margin_db(),
    )))
}

/// 成立する仰角が無ければ、局は送信量に数えない。
fn at_elevation(elevation: Option<f64>) -> DataThroughputLinkClosure {
    match elevation {
        Some(e) => DataThroughputLinkClosure::ClosesAbove {
            min_elevation: Qty::from_raw(e),
        },
        None => DataThroughputLinkClosure::NeverCloses,
    }
}

/// 全体の閉じ方: どれかの局で閉じるなら最も低い仰角、どの局でも閉じなければ `NeverCloses`、
/// 成立が確認できた局がなく、未評価の局があれば `NotEvaluated`。
pub(super) fn summarize(closures: &[DataThroughputStationClosure]) -> DataThroughputLinkClosure {
    use DataThroughputLinkClosure::{ClosesAbove, NeverCloses, NoBandSettings, NotEvaluated};
    let mut summary = NotEvaluated;
    // 帯域の設定が無い局は数えないので、要約に入れない。
    for c in closures.iter().filter(|c| c.closure != NoBandSettings) {
        summary = match (summary, c.closure) {
            (s, NotEvaluated) => s,
            (NotEvaluated | NeverCloses, c) => c,
            (ClosesAbove { min_elevation: a }, ClosesAbove { min_elevation: b }) => ClosesAbove {
                min_elevation: if b.value() < a.value() { b } else { a },
            },
            (s @ ClosesAbove { .. }, _) => s,
            (NoBandSettings, c) => c,
        };
    }
    if summary == NeverCloses && closures.iter().any(|c| c.closure == NotEvaluated) {
        NotEvaluated
    } else {
        summary
    }
}

/// 数える局（閉じない局は除き、閉じる局は最低仰角を回線が閉じる仰角まで上げる）。
pub(super) fn usable_stations(
    input: &DataThroughputInput,
    closures: &[DataThroughputStationClosure],
) -> Vec<GroundStation> {
    input
        .stations
        .iter()
        .zip(closures)
        .filter_map(|(st, c)| match c.closure {
            DataThroughputLinkClosure::NeverCloses | DataThroughputLinkClosure::NoBandSettings => {
                None
            }
            DataThroughputLinkClosure::NotEvaluated => Some(st.clone()),
            DataThroughputLinkClosure::ClosesAbove { min_elevation } => {
                Some(raise_min_elevation(st, min_elevation))
            }
        })
        .collect()
}

fn raise_min_elevation(station: &GroundStation, min_el: Qty<Angle>) -> GroundStation {
    let mut st = station.clone();
    st.min_elevation = Qty::from_raw(st.min_elevation.value().max(min_el.value()));
    st
}
