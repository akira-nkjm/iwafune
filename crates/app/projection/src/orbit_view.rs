//! 軌道ビューア（`fune_service::query::orbit_view`）の入力: 区間（フェーズ 1 つ、フェーズが無い設計は設計の軌道）の軌道、
//! 日付つきの遷移の印（出発・通過・到着の日）、地上局。軌道をどう間引き、どの時刻を取るかは `sat_analysis::orbit::view` が決める。
//!
//! 区間の取り方は `orbit.geometry` の入力（[`crate::orbit::geometry`]）と同じ: 並びの順のフェーズ、軌道はそのフェーズで効いている軌道
//! （出どころは問わない）、ケースは選ばない。**作れない区間は、区間の不足入力として残し、全体を落とさない。**

use crate::context::Context;
use crate::malformed::{checked_into, require_files};
use crate::maneuver_dates;
use crate::missing::MissingInputs;
use crate::orbit_central::central_body;
use fune_model::Target;
use fune_model::design::{Design, OrbitSource};
use sat_astro::ephem::CentralBody;
use sat_astro::ground::GroundStation;
use sat_astro::orbit::Trajectory;
use sat_astro::time::Epoch;
use sat_units::typed::{Qty, Time};

/// ビューアの区間 1 つ。
#[derive(Debug)]
pub struct ViewLeg {
    /// フェーズの ID（フェーズが無い設計の設計の軌道は `None`）
    pub phase: Option<String>,
    /// 軌道の出どころ
    pub source: OrbitSource,
    /// 出どころが遷移のときのマヌーバ（`orbit.maneuver`）
    pub maneuver: Option<String>,
    /// 軌道の設定の `label`
    pub orbit_label: Option<String>,
    /// 軌道の設定が書く中心天体（書かれていなければ地球。軌道を作れなかった区間の見出しに使う。作れた軌道の中心は `Trajectory::central`）
    pub central: CentralBody,
    /// フェーズの期間（書かれていれば。設計の軌道は `None`）
    pub duration: Option<Qty<Time>>,
    /// そのフェーズで効いている軌道。作れなければ不足入力
    pub orbit: Result<Trajectory, MissingInputs>,
    /// 軌道を作れても記録された不足入力（期間の次元違い・未定義の形態など。軌道を作れなかった区間は `orbit` の中）
    pub missing: MissingInputs,
}

/// 日付つきの遷移の印（日付が読めるマヌーバだけ）。
#[derive(Debug, Clone)]
pub struct TransferMarks {
    pub maneuver: String,
    /// 出発の前の中心天体（`maneuver_dates::central_before`。設計の軌道の表が無くて分からなければ `None`）
    pub from: Option<CentralBody>,
    /// 到着の天体（`target.body`。書かれていなければ `None`）
    pub to: Option<CentralBody>,
    pub departure: Epoch,
    pub arrival: Epoch,
    /// 途中の通過の天体と日（日付の順）
    pub flybys: Vec<(CentralBody, Epoch)>,
}

/// 区間の一覧（並びの順。フェーズが無い設計は設計の軌道 1 つ）。ファイルが読めないフェーズは、並びの順が分からないので最後に、
/// ファイルを名指しする不足入力だけを持つ区間として残す。
pub fn legs(ctx: &Context<'_>) -> Vec<ViewLeg> {
    let phases = ctx.ordered_phases();
    let unread = ctx
        .design
        .unread_files()
        .filter_map(|(file, _)| match file {
            Target::Phase { id, .. } => Some(unread_leg(ctx, id, file)),
            _ => None,
        });
    let legs: Vec<ViewLeg> = phases
        .into_iter()
        .map(|p| leg(&ctx.in_phase(p), Some(p.id.as_str()), Some(p)))
        .chain(unread)
        .collect();
    if legs.is_empty() {
        return vec![leg(ctx, None, None)];
    }
    legs
}

/// ファイル `file` が読めなかったフェーズ `id` の区間。
fn unread_leg(ctx: &Context<'_>, id: &str, file: &Target) -> ViewLeg {
    let missing = require_files(ctx, [file.clone()]).err();
    ViewLeg {
        phase: Some(id.to_owned()),
        source: OrbitSource::Elements,
        maneuver: None,
        orbit_label: None,
        central: CentralBody::default(),
        duration: None,
        orbit: Err(missing.unwrap_or_default()),
        missing: MissingInputs::new(),
    }
}

fn leg(ctx: &Context<'_>, id: Option<&str>, phase: Option<&fune_model::design::Phase>) -> ViewLeg {
    let mut m = MissingInputs::new();
    let duration = phase.and_then(|p| {
        let target = Target::phase(p.id.as_str(), Some("duration"));
        crate::quantity::qty_opt::<Time>(p.duration.as_ref(), target, &mut m)
    });
    ctx.require_configuration_in(&mut m);
    let settings = ctx.orbit_settings();
    let built = checked_into(ctx, &mut m, |ctx, m| ctx.trajectory(m));
    let (orbit, missing) = match built {
        Some(orbit) => (Ok(orbit), m),
        None => (Err(m), MissingInputs::new()),
    };
    ViewLeg {
        phase: id.map(str::to_owned),
        source: settings.map_or(OrbitSource::Elements, |o| o.source_kind()),
        maneuver: settings.and_then(|o| o.maneuver.clone()),
        orbit_label: settings.and_then(|o| o.label.clone()),
        central: settings
            .and_then(|o| o.central)
            .map(central_body)
            .unwrap_or_default(),
        duration,
        orbit,
        missing,
    }
}

/// 日付が読める遷移のマヌーバの印（実行の順）。日付が読めないもの・遷移でないものは含めない（診断は `maneuver_dates::check`）。
pub fn transfers(design: &Design) -> Vec<TransferMarks> {
    design
        .ordered_maneuvers()
        .into_iter()
        .filter_map(|m| {
            let (departure, arrival) = maneuver_dates::parse(m)?.ok()?;
            let flybys = maneuver_dates::parse_flybys(m)
                .into_iter()
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            Some(TransferMarks {
                maneuver: m.id.to_string(),
                from: maneuver_dates::central_before(design, m),
                to: m.target.body.map(central_body),
                departure,
                arrival,
                flybys,
            })
        })
        .collect()
}

/// 地上局（全局。地上局が無ければ空で、不足入力にはしない）。
pub fn stations(ctx: &Context<'_>) -> Vec<GroundStation> {
    if ctx.all_stations().is_empty() {
        return Vec::new();
    }
    ctx.stations(&[], &mut MissingInputs::new())
}
