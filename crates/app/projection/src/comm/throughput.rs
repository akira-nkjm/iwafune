//! `comm.data_throughput` の射影（1 日の送信量。数える下り回線の選び方と、局ごとの回線の条件）。

use super::pointing::Pointing;
use super::{
    CommLinkSettings, CommSettings, comm, link_data_rate, mission_duration, rf_params, settings,
    split_by_band, with_band,
};
use crate::context::Context;
use crate::missing::MissingInputs;
use crate::{cdh, timeline};
use fune_model::Target;
use fune_model::design::{BudgetKind, LinkDirection, setting_dims};
use sat_analysis::comm::DataThroughputInput;
use sat_analysis::comm::data_throughput::{DataThroughputLink, DataThroughputStationLink};
use sat_analysis::comm::link_budget::uses_station_range;
use sat_analysis::spec::{Analysis, Check, Verdict};
use sat_astro::ground::GroundStation;
use sat_units::typed::{Decibel, Fraction, Qty};

/// `comm.data_throughput`: 1 日分。発生量は `cdh.data_budget` を回して求める。
pub fn data_throughput(ctx: &Context<'_>) -> Result<DataThroughputInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let s = settings(ctx, &mut m);
    let stations = ctx.comm_stations(&mut m);
    let sampling = timeline::day_sampling(ctx, &mut m);
    let uses_mission_range = sampling
        .as_ref()
        .is_some_and(|s| uses_station_range(s.orbit.central()));
    let range_duration = uses_mission_range.then(|| mission_duration(ctx)).flatten();
    let range_orbit = uses_mission_range.then(|| ctx.trajectory(&mut m)).flatten();
    let (down, other_downlinks) = data_downlink(s, &mut m);
    let rate =
        down.and_then(|(name, l)| link_data_rate(ctx, name, l, "Downlink data rate", &mut m));
    let (stations, without_band) = match down {
        Some((name, l)) => {
            let (with, without) = split_by_band(ctx, &stations, &l.band);
            if with.is_empty() {
                with_band(ctx, name, &l.band, &stations, &mut m);
            }
            let ids: Vec<String> = without.iter().map(|st| st.id.clone()).collect();
            (with.into_iter().cloned().collect(), ids)
        }
        None => (stations, Vec::new()),
    };
    let mut pointing = Pointing::default();
    let station_links = down
        .map(|(name, l)| station_links(ctx, (name, l), &stations, &mut pointing, &mut m))
        .unwrap_or_default();
    let (generated, generated_checks) = match generated_per_day(ctx, &mut m) {
        Some((g, c)) => (Some(g), c),
        None => (None, Vec::new()),
    };
    let required_margin_db = tightest_margin(ctx, down.map(|(n, _)| n.as_str()), &stations);
    let initial_backlog = crate::quantity::setting_opt(
        &setting_dims::COMM_INITIAL_BACKLOG,
        &[],
        s.and_then(|s| s.initial_backlog.as_ref()),
        &mut m,
    );
    m.finish(|| {
        Some(DataThroughputInput {
            sampling: sampling?,
            range_orbit,
            range_duration,
            stations,
            downlink_rate: rate?,
            usable_pass_fraction: s.and_then(|s| s.usable_pass_fraction).map(Fraction::new),
            generated_per_day: generated?,
            initial_backlog,
            storage_capacity: ctx
                .budget_limit(BudgetKind::Data)
                .map(|limit| Qty::from_raw(limit.si)),
            station_links,
            stations_without_band: without_band,
            downlink: down.map(|(name, _)| name.clone()),
            other_downlinks,
            required_margin_db,
            generated_checks,
            pointing: pointing.links,
        })
    })
}

/// 送信量に数える下り回線と、数えない下り回線の名前。`data_downlink` があればその回線、無ければ名前順の先頭。
/// 指定が無い回線・下りでない回線を指していれば不足入力（`check` も誤りにする）。
fn data_downlink<'a>(
    s: Option<&'a CommSettings>,
    m: &mut MissingInputs,
) -> (Option<(&'a String, &'a CommLinkSettings)>, Vec<String>) {
    let downs: Vec<_> = s
        .into_iter()
        .flat_map(|s| s.links.iter())
        .filter(|(_, l)| l.direction == LinkDirection::Down)
        .collect();
    let chosen = match s.and_then(|s| s.data_downlink.as_deref()) {
        Some(name) => m.need(
            downs.iter().find(|(n, _)| n.as_str() == name).copied(),
            comm(&["data_downlink"]),
            "Downlink named by data_downlink (a link with direction = \"down\")",
        ),
        None => m.need(
            downs.first().copied(),
            comm(&["link"]),
            "Downlink (direction = \"down\")",
        ),
    };
    let others = downs
        .iter()
        .filter(|(n, _)| chosen.is_none_or(|(c, _)| c != *n))
        .map(|(n, _)| (*n).clone())
        .collect();
    (chosen, others)
}

/// 下り回線 1 本の、局ごとの回線の条件（地上側の利得・雑音温度・G/T は局ごとに違う）。
fn station_links(
    ctx: &Context<'_>,
    (name, link): (&str, &CommLinkSettings),
    stations: &[GroundStation],
    pointing: &mut Pointing,
    m: &mut MissingInputs,
) -> Vec<DataThroughputStationLink> {
    // 所要 Eb/N0 は回線の設定で、局によらない。読めないときは 1 回だけ不足入力にし、局ごとの条件は作らない
    let Some(required_eb_n0_db) = super::gains::required_eb_n0(name, link, m) else {
        return Vec::new();
    };
    stations
        .iter()
        .filter_map(|st| {
            let (mut rf, _) = rf_params(ctx, name, link, &st.id, m)?;
            pointing.apply(ctx, (name, link), &st.id, &mut rf, m);
            Some(DataThroughputStationLink {
                station: st.id.clone(),
                link: DataThroughputLink {
                    rf,
                    required_eb_n0_db,
                },
            })
        })
        .collect()
}

/// 1 日の発生量と、`cdh.data_budget` と同じ発生量の算出の警告（レートの無い状態を 0 として除外したなど。結果にそのまま出す）。
/// 搭載ストレージの容量とその判定は使わない。
fn generated_per_day(
    ctx: &Context<'_>,
    m: &mut MissingInputs,
) -> Option<(Qty<sat_units::typed::Information>, Vec<Check>)> {
    match cdh::data_volumes(ctx) {
        Ok(input) => match sat_analysis::cdh::data_volumes(&input) {
            Ok(out) => {
                // 警告だけを引き継ぐ
                let warnings = out
                    .checks
                    .into_iter()
                    .filter(|c| c.verdict == Verdict::Warning)
                    .collect();
                Some((out.total_per_day, warnings))
            }
            Err(e) => {
                let target = Target::Analysis {
                    id: sat_analysis::cdh::DataBudget::ID.to_owned(),
                };
                m.push(target, format!("Cannot compute the data volume ({e})"));
                None
            }
        },
        Err(more) => {
            m.extend(more);
            None
        }
    }
}

/// 回線の余裕の要求（送信量に数える下り回線の、数える局ごとの `margin:<回線>@<局>` の基準）のうち最も厳しいもの。
/// この解析は 1 つの値をすべての局に使うので、局ごとの要求が違えば厳しい方に合わせる。**要求の無い局は解析の既定値で要求する**
/// （`comm.link_budget` が局ごとに既定を当てるのと同じ。既定値は解析が持ち、ここへ複製しない）。どの局にも要求が無ければ `None`。
fn tightest_margin(
    ctx: &Context<'_>,
    downlink: Option<&str>,
    stations: &[GroundStation],
) -> Option<Decibel> {
    let link = downlink?;
    let per_station: Vec<Option<Decibel>> = stations
        .iter()
        .map(|st| super::margin_criterion(ctx, link, &st.id))
        .collect();
    if per_station.iter().all(Option::is_none) {
        return None;
    }
    per_station
        .into_iter()
        .map(sat_analysis::comm::link::required_margin)
        .max_by(|a, b| a.value().total_cmp(&b.value()))
}
