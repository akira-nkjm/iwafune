//! 地上局を追う関節に載せたアンテナの指向損失（#862）。**書いた `pointing_loss` があればそれを使い、無いときだけ関節の動きから求める。**

use super::CommLinkSettings;
use crate::context::Context;
use crate::missing::MissingInputs;
use crate::{parts, pose, timeline};
use fune_model::Target;
use sat_analysis::comm::RfLinkParams;
use sat_analysis::comm::pointing::{
    AntennaPointing, LinkPointing, PointingResult, StationPointing, station_pointing,
};
use sat_analysis::joint::SolarJointLaw;
use sat_astro::ground::GroundStation;
use sat_astro::timeline::TimelineSpec;
use sat_units::typed::{Angle, Qty};
use std::collections::{BTreeMap, BTreeSet};

/// アンテナの指向のずれ（局の ID → 結果）か、求められない理由。
type AntennaResult = Result<BTreeMap<String, Option<StationPointing>>, String>;

/// 回線の指向損失を求める。同じアンテナの時系列は 1 回だけ解く。
#[derive(Default)]
pub(super) struct Pointing {
    antennas: BTreeMap<String, Option<AntennaResult>>,
    /// 求めた回線 × 局の出どころ
    pub(super) links: Vec<LinkPointing>,
}

impl Pointing {
    /// 回線 `name`（局 `station`）の `rf` に、関節の動きから求めた指向損失を入れて、出どころを残す。
    /// 損失が書かれている回線と、アンテナが地上局を追う関節に載っていない回線は変えない。
    pub(super) fn apply(
        &mut self,
        ctx: &Context<'_>,
        (name, link): (&str, &CommLinkSettings),
        station: &str,
        rf: &mut RfLinkParams,
        m: &mut MissingInputs,
    ) {
        if link.pointing_loss.is_some() {
            return;
        }
        let antenna = link.antenna.as_ref().unwrap_or(&link.part).as_str();
        let solved = self
            .antennas
            .entry(antenna.to_owned())
            .or_insert_with(|| solve(ctx, antenna, m));
        let result = match solved {
            None => return,
            Some(Err(needs)) => PointingResult::NotDerived {
                needs: needs.clone(),
            },
            Some(Ok(by_station)) => match by_station.get(station) {
                Some(Some(p)) => {
                    rf.pointing_loss_db = Some(p.loss_db);
                    PointingResult::Derived(p.clone())
                }
                _ => PointingResult::NotTracked,
            },
        };
        self.links.push(LinkPointing {
            link: name.to_owned(),
            station: station.to_owned(),
            antenna: antenna.to_owned(),
            result,
        });
    }
}

/// アンテナの指向のずれ。地上局を追う関節に載っていなければ `None`。
fn solve(ctx: &Context<'_>, antenna: &str, m: &mut MissingInputs) -> Option<AntennaResult> {
    let mode = timeline::case_mode_id(ctx);
    let ctx = &ctx.with_joint_mode(mode.as_deref());
    let part = ctx.part(antenna)?;
    // 関節の無いアンテナでは、関節のほかの入力を読まない（読んだ対象と不足入力を変えない）
    if !pose::tracks_station(ctx, antenna) {
        return None;
    }
    let joints = pose::joints_of(ctx, BTreeSet::from([antenna]), m);
    let stations = joints.iter().find_map(|j| match &j.law {
        SolarJointLaw::StationTracking { stations, .. } => Some(stations.clone()),
        _ => None,
    })?;
    let beamwidth = ctx.scalar_written::<Angle>(part, "beamwidth", "Antenna beamwidth", m);
    let mut needs = Vec::new();
    if ctx.vec3(part, "boresight").is_none() {
        needs.push(format!("the `boresight` of {antenna}"));
    }
    if beamwidth.is_none() {
        needs.push(format!("the `beamwidth` of {antenna}"));
    }
    let timeline = day_timeline(ctx, mode.as_deref());
    if timeline.is_none() {
        needs.push("an analysis case whose mode has an attitude law".to_owned());
    }
    let (Some(beamwidth), Some(timeline), true) = (beamwidth, timeline, needs.is_empty()) else {
        return Some(Err(needs.join(" and ")));
    };
    let boresight = parts::direction_body(ctx, part, "boresight", "Antenna boresight", m)?;
    let ids: Vec<String> = stations
        .iter()
        .map(|s: &GroundStation| s.id.clone())
        .collect();
    let input = AntennaPointing {
        id: antenna.to_owned(),
        boresight,
        beamwidth: Qty::from_raw(beamwidth),
        joints,
        stations,
        timeline,
    };
    match station_pointing(&input) {
        Ok(results) => Some(Ok(ids.into_iter().zip(results).collect())),
        Err(e) => {
            let target = Target::Part {
                id: antenna.to_owned(),
            };
            m.push(target, format!("Cannot compute the antenna pointing ({e})"));
            None
        }
    }
}

/// パスと同じ 1 日の時系列（ケースのモードの姿勢則）。姿勢則が無ければ `None`（回線の計算そのものは姿勢を使わない）。
fn day_timeline(ctx: &Context<'_>, mode: Option<&str>) -> Option<TimelineSpec> {
    let mut unused = MissingInputs::new();
    let law = ctx.attitude_law(mode, &mut unused)?;
    let sampling = timeline::day_sampling(ctx, &mut unused)?;
    Some(TimelineSpec::from_sampling(sampling, law))
}
