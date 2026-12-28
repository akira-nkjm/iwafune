//! 推進系の射影: `propulsion.maneuvers`・`propulsion.dv_budget`・`propulsion.propellant`・`propulsion.thruster_usage`・
//! `propulsion.orbit_history`・`propulsion.transfer_check`（同じ入力 `PropulsionInput`。日付つきの遷移の日付は `maneuver_dates` が読んだものを
//! マヌーバの入力に写すだけで、遷移が無ければ解析が空の結果を返す。RCS のアンロードは ΔV バジェットだけが使う）と
//! `propulsion.mass_properties`（質量特性の入力も足す）。
//!
//! - 数値伝播（`propagated`）のマヌーバは `[constraints]` を `ThrustConstraints` に写し、無視した制約にしない。
//!   スラスタが無ければ不足の入力にする。
//!
//! - 軌道は前提条件の軌道（`conditions/orbit.toml`）、マヌーバは `Design::ordered_maneuvers` の実行の順。
//! - 乾燥質量は `analysis.propulsion.dry_mass`、無ければ部品の質量特性の総質量（structure の射影）。
//! - スラスタは役割 `propulsion_thruster` の部品と、マヌーバが指す部品。タンクは役割 `propellant_tank` の部品。
//! - 噴射中の消費電力は部品の `power` の噴射の状態（`STATE_THRUSTER_FIRING`）の値。
//! - 推進系が有るか（[`present`]）は、マヌーバか推進系の部品（`propulsion_thruster`・`propellant_tank`）があるか。
//!   質量のバジェットの推薬と高度低下の軌道維持が同じ判断を使う。
//! - マージンなどの既定値は持たない（解析が持つ）。区分と計算の段階は model ⇄ analysis の対応で写す。

use crate::context::Context;
use crate::malformed::{checked, optional};
use crate::maneuver_dates;
use crate::missing::MissingInputs;
use crate::parts::{self, POWER_REASON, by_role};
use crate::quantity::{qty_opt, setting_opt};
use crate::{aocs, mass_geometry};
use fune_model::Target;
use fune_model::builtin::{Role, STATE_THRUSTER_FIRING};
use fune_model::design::DepartureBy as ModelDepartureBy;
use fune_model::design::setting_dims as dims;
use fune_model::design::{Maneuver, ManeuverCategory, ManeuverMethod, ManeuverSteering, Phase};
use fune_model::resolve::{ResolvedPart, SiValue};
use fune_model::value::Quantity;
use sat_analysis::propulsion::{
    DatedTransferInput, DepartureProvider, DvCategory, FlybyInput, ManeuverInput, OrbitTarget,
    PropellantMassInput, PropellantTank, PropulsionInput, PropulsionThruster, ThrustConstraints,
    TransferMethod, UnloadingInput, UnloadingLeg, UnloadingNote,
};
use sat_astro::force::thrust::ThrustSteering;
use sat_units::typed::{
    Dimensionless, Force, Fraction, Impulse, Length, Mass, MassDensity, Power, Qty, Time, Velocity,
    Volume,
};

mod launch_window;
pub mod tank_check;
pub mod tank_refs;
pub use launch_window::launch_window;

/// 設計の区分 → 解析の区分。
pub fn category(c: ManeuverCategory) -> DvCategory {
    match c {
        ManeuverCategory::Insertion => DvCategory::Insertion,
        ManeuverCategory::StationKeeping => DvCategory::StationKeeping,
        ManeuverCategory::Unloading => DvCategory::Unloading,
        ManeuverCategory::Deorbit => DvCategory::Deorbit,
        ManeuverCategory::Other => DvCategory::Other,
    }
}

/// 設計の計算の段階 → 解析の計算の段階。
pub fn method(m: ManeuverMethod) -> TransferMethod {
    match m {
        ManeuverMethod::Impulsive => TransferMethod::Impulsive,
        ManeuverMethod::FiniteBurn => TransferMethod::FiniteBurn,
        ManeuverMethod::LowThrust => TransferMethod::LowThrust,
        ManeuverMethod::Propagated => TransferMethod::Propagated,
    }
}

/// 設計の出発の噴射を行うもの → 解析の出発の噴射を行うもの（書かなければ解析の既定値。モデルの既定も衛星で、解析の `Default` と同じ）。
pub fn departure_by(d: Option<ModelDepartureBy>) -> DepartureProvider {
    d.map(|d| match d {
        ModelDepartureBy::Spacecraft => DepartureProvider::Spacecraft,
        ModelDepartureBy::Launcher => DepartureProvider::Launcher,
    })
    .unwrap_or_default()
}

/// 設計の推力の向き → 解析の推力の向き。
pub fn steering(s: ManeuverSteering) -> ThrustSteering {
    match s {
        ManeuverSteering::Tangential => ThrustSteering::Tangential,
        ManeuverSteering::Inertial => ThrustSteering::Inertial,
    }
}

/// 解析の推力の向き → 設計の推力の向き（表示名は設計の語彙 `maneuver_steering`）。
pub fn model_steering(s: ThrustSteering) -> ManeuverSteering {
    match s {
        ThrustSteering::Tangential => ManeuverSteering::Tangential,
        ThrustSteering::Inertial => ManeuverSteering::Inertial,
    }
}

/// 解析の区分 → 設計の区分（表示名は設計の語彙 `maneuver_category` から引く）。
pub fn model_category(c: DvCategory) -> ManeuverCategory {
    match c {
        DvCategory::Insertion => ManeuverCategory::Insertion,
        DvCategory::StationKeeping => ManeuverCategory::StationKeeping,
        DvCategory::Unloading => ManeuverCategory::Unloading,
        DvCategory::Deorbit => ManeuverCategory::Deorbit,
        DvCategory::Other => ManeuverCategory::Other,
    }
}

/// 解析の計算の段階 → 設計の計算の段階（表示名は設計の語彙 `maneuver_method`）。
pub fn model_method(m: TransferMethod) -> ManeuverMethod {
    match m {
        TransferMethod::Impulsive => ManeuverMethod::Impulsive,
        TransferMethod::FiniteBurn => ManeuverMethod::FiniteBurn,
        TransferMethod::LowThrust => ManeuverMethod::LowThrust,
        TransferMethod::Propagated => ManeuverMethod::Propagated,
    }
}

/// マヌーバの列と推薬の計算に使う入力（`propulsion.propellant` など。アンロードを含めない）。質量のバジェットの推薬や
/// ほかの系の解析もこれを使う。噴射の電力とスラスタの定格は使わないので読まず、読めなくても止めない。
pub fn sequence(ctx: &Context<'_>) -> Result<PropulsionInput, MissingInputs> {
    input(ctx, Extra::None)
}

/// `propulsion.maneuvers`（噴射の電力も出す）。
pub fn maneuvers(ctx: &Context<'_>) -> Result<PropulsionInput, MissingInputs> {
    input(ctx, Extra::FiringPower)
}

/// `propulsion.thruster_usage`（スラスタの定格と比べる）。
pub fn thruster_usage(ctx: &Context<'_>) -> Result<PropulsionInput, MissingInputs> {
    input(ctx, Extra::Ratings)
}

/// [`sequence`] に足して、1 つの解析だけが使う入力。**使わない解析では読まない**（書かれているのに読めない値で、それを使わない
/// 解析まで止めないため）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Extra {
    None,
    /// 噴射の電力（`power`）
    FiringPower,
    /// 定格（`rated_*`）と最小インパルスビット
    Ratings,
    /// RCS でのアンロード
    Unloading,
}

/// 推進系が有るか: マヌーバか、推進系の部品（役割 `propulsion_thruster`・`propellant_tank`）がある。
/// 無ければ推薬を数えない（質量のバジェットの推薬・高度低下の軌道維持）。有れば推進系の入力が要る。
pub fn present(ctx: &Context<'_>) -> bool {
    !ctx.ordered_maneuvers().is_empty()
        || by_role(ctx, Role::PropulsionThruster)
            .chain(by_role(ctx, Role::PropellantTank))
            .next()
            .is_some()
}

/// `propulsion.dv_budget`（RCS でのアンロードの ΔV を含める）。
pub fn dv_budget(ctx: &Context<'_>) -> Result<PropulsionInput, MissingInputs> {
    input(ctx, Extra::Unloading)
}

fn input(ctx: &Context<'_>, extra: Extra) -> Result<PropulsionInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let orbit = ctx.orbit(&mut m);
    let s = ctx.propulsion_settings();
    let dry = match setting_opt(
        &dims::PROPULSION_DRY_MASS,
        &[],
        s.and_then(|s| s.dry_mass.as_ref()),
        &mut m,
    ) {
        Some(d) => Some(d),
        None => mass_geometry::mass_and_center(ctx, &mut m).map(|(mass, _)| mass),
    };
    let ordered = ctx.ordered_maneuvers();
    if ordered.is_empty() {
        m.push(
            Target::Maneuvers,
            "Maneuver (maneuvers/<id>.toml) not found",
        );
    }
    let maneuvers: Vec<ManeuverInput> = ordered
        .iter()
        .filter_map(|x| maneuver(ctx, x, &mut m))
        .collect();
    let thrusters = thrusters(ctx, &ordered, extra, &mut m);
    let tanks = tanks(ctx, &mut m);
    let thruster_tanks = tank_refs::thruster_tanks(ctx, &mut m);
    // RCS のスラスタがタンクを名指していれば、アンロードの推薬をそのタンクに数えるので、ΔV バジェット以外の解析にも入力を付ける
    let rcs_with_tank = tank_refs::rcs_with_tank(ctx);
    let (unloading, unloading_note) = if extra == Extra::Unloading || !rcs_with_tank.is_empty() {
        // アンロードの入力が足りないことは注意で知らせ、ほかの推薬の計算は止めない
        optional(ctx, unloading)
    } else {
        (None, None)
    };
    m.finish(|| {
        Some(PropulsionInput {
            initial_orbit: orbit?,
            dry_mass: dry?,
            thrusters,
            tanks,
            thruster_tanks,
            maneuvers,
            dv_margin: s.and_then(|s| s.dv_margin).map(Fraction::new),
            residual_fraction: s.and_then(|s| s.residual_fraction).map(Fraction::new),
            unloading,
            unloading_note,
            rcs_with_tank,
        })
    })
}

/// マヌーバ 1 つ（量の次元が違えば記録して `None`）。
fn maneuver(ctx: &Context<'_>, x: &Maneuver, m: &mut MissingInputs) -> Option<ManeuverInput> {
    let id = x.id.as_str();
    let target = orbit_target(x, m);
    let propagated = x.method == ManeuverMethod::Propagated;
    if propagated && x.thruster.is_none() {
        m.push(
            Target::maneuver(id, Some("thruster")),
            "Numerical propagation (propagated) needs a thruster (thruster)",
        );
        return None;
    }
    if let Some(p) = &x.thruster
        && !ctx.part(p.as_str()).is_some()
    {
        m.push(
            Target::maneuver(id, Some("thruster")),
            format!("Part {p}, the thruster of the maneuver, not found"),
        );
        return None;
    }
    let transfer = transfer_input(x, m)?;
    Some(ManeuverInput {
        id: id.to_owned(),
        category: category(x.category),
        method: method(x.method),
        thruster: x.thruster.as_ref().map(|p| p.to_string()),
        target,
        via_altitude: length(id, "via_altitude", x.via_altitude.as_ref(), m),
        delta_v: written_delta_v(x, m),
        ignored_constraints: if propagated {
            Vec::new()
        } else {
            x.constraints
                .keys()
                .into_iter()
                .map(str::to_owned)
                .collect()
        },
        thrust: if propagated {
            thrust_constraints(x)
        } else {
            ThrustConstraints::default()
        },
        transfer,
    })
}

/// マヌーバの長さの量（次元が違えば不足入力に記録して `None`）。
fn length(id: &str, key: &str, v: Option<&Quantity>, m: &mut MissingInputs) -> Option<Qty<Length>> {
    qty_opt(v, Target::maneuver(id, Some(key)), m)
}

/// 目標の軌道（`[target]`。量の次元が違えば不足入力に記録して欠ける）。
fn orbit_target(x: &Maneuver, m: &mut MissingInputs) -> OrbitTarget {
    let id = x.id.as_str();
    let t = &x.target;
    OrbitTarget {
        body: t.body.map(crate::context::central_body),
        altitude: length(id, "target.altitude", t.altitude.as_ref(), m),
        perigee_altitude: length(
            id,
            "target.perigee_altitude",
            t.perigee_altitude.as_ref(),
            m,
        ),
        apogee_altitude: length(id, "target.apogee_altitude", t.apogee_altitude.as_ref(), m),
        inclination: qty_opt(
            t.inclination.as_ref(),
            Target::maneuver(id, Some("target.inclination")),
            m,
        ),
    }
}

/// 直接書いた ΔV（速度の次元でなければ不足入力に記録して `None`）。
fn written_delta_v(x: &Maneuver, m: &mut MissingInputs) -> Option<Qty<Velocity>> {
    let target = Target::maneuver(x.id.as_str(), Some("delta_v"));
    qty_opt(x.delta_v.as_ref(), target, m)
}

/// `[transfer]` の日付（読めなければ不足入力に記録して外側が `None`、書かれていなければ `Some(None)`）。
fn transfer_input(x: &Maneuver, m: &mut MissingInputs) -> Option<Option<DatedTransferInput>> {
    // 出発・到着の日付が読めなくても、通過の誤りも記録する
    let flybys = flyby_inputs(x, m);
    match maneuver_dates::parse(x) {
        None => Some(None),
        Some(Ok((departure, arrival))) => Some(Some(DatedTransferInput {
            departure,
            arrival,
            departure_by: departure_by(x.transfer.as_ref().and_then(|t| t.departure_by)),
            flybys: flybys?,
        })),
        Some(Err(problems)) => {
            for (key, why) in problems {
                let field = format!("transfer.{key}");
                m.push(Target::maneuver(x.id.as_str(), Some(&field)), why);
            }
            None
        }
    }
}

/// `[[transfer.flybys]]`（日付の順。読めない日付はすべて不足入力に記録して `None`、高度の下限の次元が違えば不足入力に記録する）。
fn flyby_inputs(x: &Maneuver, m: &mut MissingInputs) -> Option<Vec<FlybyInput>> {
    let written = x
        .transfer
        .as_ref()
        .map(|t| t.flybys.as_slice())
        .unwrap_or_default();
    let mut out = Some(Vec::with_capacity(written.len()));
    for (f, read) in written.iter().zip(maneuver_dates::parse_flybys(x)) {
        let target = Target::maneuver(x.id.as_str(), Some("transfer.flybys"));
        // 日付が読めなくても、同じ通過の高度の誤りも記録する
        let min_altitude = qty_opt(f.min_altitude.as_ref(), target.clone(), m);
        match read {
            Ok((body, date)) => {
                if let Some(flybys) = &mut out {
                    flybys.push(FlybyInput {
                        body,
                        date,
                        min_altitude,
                        powered: f.is_powered(),
                    });
                }
            }
            Err(why) => {
                m.push(target, why);
                out = None;
            }
        }
    }
    out
}

/// 数値伝播で効く制約（`[constraints]`）。
fn thrust_constraints(x: &Maneuver) -> ThrustConstraints {
    let c = &x.constraints;
    ThrustConstraints {
        sunlit_only: c.sunlit_only,
        mode: c.mode.as_ref().map(ToString::to_string),
        duty: c.duty.map(Fraction::new),
        steering: c.steering.map_or(ThrustSteering::default(), steering),
    }
}

/// 数値伝播のマヌーバがあるか（あればほかの解析がマヌーバの順の軌道の推移を使う）。
pub fn has_propagated(ctx: &Context<'_>) -> bool {
    ctx.design
        .maneuvers
        .values()
        .any(|x| x.method == ManeuverMethod::Propagated)
}

/// `propulsion.mass_properties`（乾燥の部品の質量特性の入力と推進系の入力）。
pub fn mass_properties(ctx: &Context<'_>) -> Result<PropellantMassInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let structure = mass_geometry::mass_properties(ctx)
        .map_err(|e| m.extend(e))
        .ok();
    let propulsion = sequence(ctx).map_err(|e| m.extend(e)).ok();
    m.finish(|| {
        Some(PropellantMassInput {
            structure: structure?,
            propulsion: propulsion?,
        })
    })
}

/// 噴射の状態の消費電力（状態ごとの値ならその状態、スカラーならその値）。書かれているのに読めなければ不足入力。
fn firing_power(ctx: &Context<'_>, p: &ResolvedPart, m: &mut MissingInputs) -> Option<Qty<Power>> {
    parts::state_values_written(ctx, p, "power", POWER_REASON, m)?.get(STATE_THRUSTER_FIRING)
}

/// スラスタの定格の噴射回数（任意。整数に丸める）。書かれているのに読めない・有限で 0 以上でない値は不足入力。
fn rated_firings(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    why: &str,
    m: &mut MissingInputs,
) -> Option<u32> {
    let attr = "rated_firings";
    let n = ctx.scalar_written::<Dimensionless>(p, attr, why, m)?;
    if !n.is_finite() || n < 0.0 {
        m.push(
            Target::attr(&p.id, attr),
            "Rated firing count must be finite and nonnegative",
        );
        return None;
    }
    Some(n.round().min(f64::from(u32::MAX)) as u32)
}

/// スラスタの定格と最小インパルスビット（任意）。書かれているのに読めなければ「定格なし」にせず不足入力にする。
fn ratings(ctx: &Context<'_>, p: &ResolvedPart, t: &mut PropulsionThruster, m: &mut MissingInputs) {
    let why = "Propulsion thruster values";
    let impulse_bit = ctx.scalar_written::<Impulse>(p, "min_impulse_bit", why, m);
    let total_impulse = ctx.scalar_written::<Impulse>(p, "rated_total_impulse", why, m);
    let firing_time = ctx.scalar_written::<Time>(p, "rated_firing_time", why, m);
    t.min_impulse_bit = impulse_bit.map(Qty::from_raw);
    t.rated_total_impulse = total_impulse.map(Qty::from_raw);
    t.rated_firing_time = firing_time.map(Qty::from_raw);
    t.rated_firings = rated_firings(ctx, p, why, m);
}

/// 名前（列挙の値）の属性。
fn name_of(ctx: &Context<'_>, p: &ResolvedPart, attr: &str) -> Option<String> {
    match ctx.attr(p, attr)? {
        SiValue::Enum(s) | SiValue::Text(s) => Some(s.clone()),
        _ => None,
    }
}

/// マヌーバが指すスラスタの部品 ID。**推進系の入力が役割によらず採用する部品はここで決める**
/// （`thrusters` と `tank_refs::thrusters` が共有する）。
pub(crate) fn maneuver_thrusters<'a>(ordered: &[&'a Maneuver]) -> Vec<&'a str> {
    ordered
        .iter()
        .filter_map(|x| x.thruster.as_ref().map(|p| p.as_str()))
        .collect()
}

/// 推進系のスラスタ（役割 `propulsion_thruster`）と、マヌーバが指す部品（ID 順）。
fn thrusters(
    ctx: &Context<'_>,
    ordered: &[&Maneuver],
    extra: Extra,
    m: &mut MissingInputs,
) -> Vec<PropulsionThruster> {
    let referenced = maneuver_thrusters(ordered);
    ctx.parts_with(&[Role::PropulsionThruster], &referenced)
        .into_iter()
        .filter_map(|p| {
            let why = "Propulsion thruster values";
            let thrust = parts::part_qty::<Force>(ctx, p, "thrust", why, m);
            let isp = parts::part_qty::<Time>(ctx, p, "isp", why, m);
            let mut t = PropulsionThruster {
                id: p.id.clone(),
                thrust: thrust?,
                isp: isp?,
                propellant: name_of(ctx, p, "propellant"),
                min_impulse_bit: None,
                rated_total_impulse: None,
                rated_firing_time: None,
                rated_firings: None,
                firing_power: None,
            };
            match extra {
                Extra::FiringPower => t.firing_power = firing_power(ctx, p, m),
                Extra::Ratings => ratings(ctx, p, &mut t, m),
                Extra::None | Extra::Unloading => {}
            }
            Some(t)
        })
        .collect()
}

/// 推薬タンク（役割 `propellant_tank`）。
fn tanks(ctx: &Context<'_>, m: &mut MissingInputs) -> Vec<PropellantTank> {
    by_role(ctx, Role::PropellantTank)
        .filter_map(|p| {
            let volume = parts::part_qty::<Volume>(ctx, p, "tank_volume", "Tank volume", m);
            let why = "Propellant density";
            let density = ctx.scalar_written::<MassDensity>(p, "propellant_density", why, m);
            let loaded = written_tank_load(ctx, p, m);
            Some(PropellantTank {
                id: p.id.clone(),
                volume: volume?,
                propellant: name_of(ctx, p, "propellant"),
                density: density.map(Qty::from_raw),
                loaded,
            })
        })
        .collect()
}

/// タンクに書いた搭載推薬。推進系と打ち上げ時の質量が共有する。書かれているのに読めなければ不足入力（「書いていない」にしない）。
pub(crate) fn written_tank_load(
    ctx: &Context<'_>,
    part: &ResolvedPart,
    m: &mut MissingInputs,
) -> Option<Qty<Mass>> {
    let attr = "propellant_mass";
    let kg = ctx.scalar_written::<Mass>(part, attr, "Loaded propellant mass", m)?;
    if !kg.is_finite() || kg < 0.0 {
        m.push(
            Target::attr(&part.id, attr),
            "Loaded propellant mass must be finite and nonnegative",
        );
        return None;
    }
    Some(Qty::from_raw(kg))
}

/// RCS でのアンロードの入力（区間ごとの `aocs.rw_unloading` の射影と長さ）。足せなければ理由。
/// 区間はフェーズの並びの順で、フェーズの軌道・姿勢則・形態で評価し、長さはフェーズの `duration`
/// （どのフェーズにも期間が無い、またはフェーズが無い設計は、設計の軌道とミッション期間の 1 区間）。
pub(crate) fn unloading(ctx: &Context<'_>) -> (Option<UnloadingInput>, Option<UnloadingNote>) {
    if by_role(ctx, Role::Thruster).next().is_none() {
        return (None, Some(UnloadingNote::NoRcs));
    }
    let phases = ctx.ordered_phases();
    // 読めないフェーズがあると、残りのフェーズだけでは使わない（0）とは言えない
    let read = checked(ctx, |ctx| {
        ctx.ordered_phases();
        Ok(())
    });
    if read.is_err() {
        return (None, Some(UnloadingNote::UnloadingInputsMissing));
    }
    let legs = if phases.iter().any(|p| p.duration.is_some()) {
        phase_legs(ctx, &phases)
    } else {
        mission_leg(ctx)
    };
    match legs {
        Ok(legs) if legs.iter().all(|l| l.rw_unloading.rcs.is_none()) => {
            (None, Some(UnloadingNote::NoRcs))
        }
        Ok(legs) if legs.iter().all(|l| l.duration.is_none()) => {
            (None, Some(UnloadingNote::NoMissionDuration))
        }
        Ok(legs) => (Some(UnloadingInput { legs }), None),
        Err(()) => (None, Some(UnloadingNote::UnloadingInputsMissing)),
    }
}

/// 設計の軌道とミッション期間の 1 区間（フェーズに期間が無い設計。期間が無ければ区間の長さも `None`）。
fn mission_leg(ctx: &Context<'_>) -> Result<Vec<UnloadingLeg>, ()> {
    let rw_unloading = checked(ctx, aocs::rw_unloading).map_err(|_| ())?;
    Ok(vec![UnloadingLeg {
        phase: None,
        rw_unloading,
        duration: ctx.mission_duration(),
    }])
}

/// フェーズごとの区間。軌道・姿勢則・形態はそのフェーズのもの（[`Context::in_phase`]）。姿勢則のモードは、ケースを選んでいればそのモード、
/// なければフェーズの `modes` のうち姿勢則を持つ唯一のもの（無い・複数なら姿勢則の表から一意に選べるときだけ。選べなければ入力不足）。
fn phase_legs(ctx: &Context<'_>, phases: &[&Phase]) -> Result<Vec<UnloadingLeg>, ()> {
    let mut m = MissingInputs::new();
    let legs: Vec<Option<Option<UnloadingLeg>>> = phases
        .iter()
        .map(|&p| {
            let c = ctx.in_phase(p);
            // 期間の有無は区間にするかを決めるので、区間にしないフェーズでも読んだと記録する
            let target = Target::phase(p.id.as_str(), Some("duration"));
            ctx.note(target.clone());
            let duration = qty_opt::<Time>(p.duration.as_ref(), target, &mut m);
            // 期間のない（または 0 の）フェーズは寄与が 0 なので、入力が足りなくても集計できる他のフェーズの寄与を捨てない（そのフェーズは区間にしない）
            let idle = p.duration.is_none() || duration.is_some_and(|d| d.value() == 0.0);
            // 形態の不足はフェーズ単位で持ち、寄与が 0 のフェーズの分は共有の `m` へ足さない
            let mut phase_missing = MissingInputs::new();
            c.require_configuration_in(&mut phase_missing);
            if !phase_missing.is_empty() {
                if idle {
                    return Some(None);
                }
                m.extend(phase_missing);
            }
            let laws = c.laws();
            let mut with_law = p.modes.iter().filter(|id| laws.contains_key(id.as_str()));
            let unique = with_law.next().filter(|_| with_law.next().is_none());
            let mode = c
                .case_mode()
                .map(|x| x.id.as_str())
                .or(unique.map(|id| id.as_str()));
            match checked(&c, |c| aocs::rw_unloading_for_mode(c, mode)) {
                Ok(rw_unloading) => Some(Some(UnloadingLeg {
                    phase: Some(p.id.as_str().to_owned()),
                    rw_unloading,
                    duration,
                })),
                Err(_) if idle => Some(None),
                Err(_) => None,
            }
        })
        .collect();
    if !m.is_empty() {
        return Err(());
    }
    let legs: Vec<Option<UnloadingLeg>> = legs.into_iter().collect::<Option<_>>().ok_or(())?;
    Ok(legs.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 出発の噴射を行うものを書かなければ、解析の既定値（衛星）。書けばその値。
    #[test]
    fn an_omitted_departure_provider_takes_the_analysis_default() {
        assert_eq!(departure_by(None), DepartureProvider::default());
        assert_eq!(departure_by(None), DepartureProvider::Spacecraft);
        assert_eq!(
            departure_by(Some(ModelDepartureBy::Launcher)),
            DepartureProvider::Launcher
        );
    }

    /// 区分と計算の段階の綴りは設計と解析で同じ。
    #[test]
    fn vocabularies_have_the_same_spelling_on_both_sides() {
        for c in ManeuverCategory::ALL {
            assert_eq!(serde_json::to_value(category(*c)).unwrap(), c.as_str());
            assert_eq!(model_category(category(*c)), *c);
        }
        for x in ManeuverMethod::ALL {
            assert_eq!(serde_json::to_value(method(*x)).unwrap(), x.as_str());
            assert_eq!(model_method(method(*x)), *x);
        }
        assert_eq!(DvCategory::ALL.len(), ManeuverCategory::ALL.len());
        for s in ManeuverSteering::ALL {
            assert_eq!(serde_json::to_value(steering(*s)).unwrap(), s.as_str());
            assert_eq!(model_steering(steering(*s)), *s);
        }
    }
}
