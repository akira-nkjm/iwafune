//! スラスタの射影: RCS（アンロード時間・1 日の推薬）と、モードで噴射するスラスタの推力誤差の擾乱。

use crate::context::{Context, mode_def};
use crate::missing::MissingInputs;
use crate::parts::{self, by_role, direction_body};
use crate::pose;
use fune_model::Target;
use fune_model::builtin::{Role, STATE_THRUSTER_FIRING};
use fune_model::resolve::ResolvedPart;
use sat_analysis::aocs::disturbance::{FiringThruster, ThrustDisturbance};
use sat_analysis::aocs::rw_unloading::RwUnloadingRcsInput;
use sat_analysis::aocs::thrusters::Thruster;
use sat_analysis::modes::{ModeDef, Population, active_units, counted_states};
use sat_analysis::structure::mass_properties::MassPropertiesSummary;
use sat_units::typed::{Force, Fraction, Time};

/// スラスタ（role = thruster）。位置は取付をたどった機体座標の部品原点、推力の向きは部品座標の `direction` を機体座標に回したもの。
/// `fixed` の関節の上のスラスタは、質量特性と同じく書かれた角度に回す（[`pose::fixed_motion`]）。
/// モード `mode` で日照中も蝕の中も使える台数が 0 のスラスタは、値を読まずに除く（[`idle_in_mode`]）。
pub(super) fn thrusters(
    ctx: &Context<'_>,
    mode: Option<&str>,
    m: &mut MissingInputs,
) -> Vec<Thruster> {
    by_role(ctx, Role::Thruster)
        .filter(|p| !idle_in_mode(ctx, p, mode))
        .filter_map(|p| {
            let why = "Thruster values";
            let thrust = parts::part_qty::<Force>(ctx, p, "thrust", why, m);
            let isp = parts::part_qty::<Time>(ctx, p, "isp", why, m);
            let direction = direction_body(ctx, p, "direction", "Thrust direction (part frame)", m);
            let (mut position, _) = pose::body_pose(ctx.resolved, &p.id)?;
            let motion = pose::fixed_motion(ctx, &p.id, m);
            let mut direction = direction?;
            if let Some(motion) = motion {
                position = motion.point(position);
                direction = motion.rotation.rotate(direction);
            }
            Some(Thruster {
                id: p.id.clone(),
                thrust: thrust?,
                isp: isp?,
                position,
                direction,
            })
        })
        .collect()
}

/// 部品 `p` が、モード `mode` の割り当てでも、その蝕の上書きを当てた割り当て（`in_eclipse`）でも、使える台数が確かに 0 か。
/// 稼働 0 台でも噴射の状態の warm 予備機がいれば 0 とみなさない（割り当てが不正で数えられないときも 0 とはみなさない）。台数の指定の誤りも 0 とみなさない（値を読み、誤りは `usable_units`・`firing_in` が不足入力にする）。
fn idle_in_mode(ctx: &Context<'_>, p: &ResolvedPart, mode: Option<&str>) -> bool {
    let def = mode.and_then(|id| ctx.design.modes.get(id)).map(mode_def);
    let idle = |d: Option<&ModeDef>| {
        let population = Population {
            count: p.count_or_one(),
            redundancy: parts::redundancy(p),
            states: &p.states,
        };
        let assignment = d.and_then(|d| d.assignment(&p.id));
        if !matches!(active_units(assignment, population), Ok(0)) {
            return false;
        }
        // 稼働 0 台でも、噴射の状態の warm 予備機は噴射する（`counted_states` が数える）。その部品は値を読む
        let spare_firing = assignment.is_some_and(|a| {
            let population = Population {
                count: p.count_or_one(),
                redundancy: parts::redundancy(p),
                states: &p.states,
            };
            // 数えられない（割り当ての誤り）ときは idle と決めず、値を読んで診断に渡す
            match counted_states(a, population) {
                Ok(terms) => terms
                    .iter()
                    .any(|(s, _, n)| s == STATE_THRUSTER_FIRING && *n > 0),
                Err(_) => true,
            }
        });
        !spare_firing
    };
    match &def {
        None => idle(None),
        Some(d) => idle(Some(d)) && idle(Some(&d.in_eclipse())),
    }
}

/// モード `mode` で使える（使える台数が確かに 0 とは言えない）スラスタが 1 つでもあるか。値の読み取りの成否は見ない。
pub(super) fn any_in_use(ctx: &Context<'_>, mode: Option<&str>) -> bool {
    by_role(ctx, Role::Thruster).any(|p| {
        let def = mode.and_then(|id| ctx.design.modes.get(id)).map(mode_def);
        let population = Population {
            count: p.count_or_one(),
            redundancy: parts::redundancy(p),
            states: &p.states,
        };
        let assignment = def.as_ref().and_then(|d| d.assignment(&p.id));
        !matches!(active_units(assignment, population), Ok(0))
    })
}

/// 員数分（`usable_units`）の同一スラスタをまとめた 1 本（推力が台数倍。トルク・力・推薬流量は台数に比例し、比推力は同じ）。
/// 使える台数が 0 のスラスタ（冷予備だけ、など）は推力 0 を残さず、集約から除く。
pub(super) fn combined(
    ctx: &Context<'_>,
    mode: Option<&str>,
    thrusters: &[Thruster],
    m: &mut MissingInputs,
) -> Vec<Thruster> {
    thrusters
        .iter()
        .filter_map(|t| {
            let Some(p) = ctx.resolved.parts.get(t.id.as_str()) else {
                return Some(t.clone());
            };
            let units = super::usable_units(ctx, p, mode, m)?;
            (units > 0).then(|| Thruster {
                thrust: super::times(t.thrust, units),
                ..t.clone()
            })
        })
        .collect()
}

/// RW のアンロードを RCS で行うときの入力（スラスタが無ければ `None`）。
pub(super) fn rcs(
    thrusters: &[Thruster],
    mp: &MassPropertiesSummary,
) -> Option<RwUnloadingRcsInput> {
    (!thrusters.is_empty()).then(|| RwUnloadingRcsInput {
        thrusters: thrusters.to_vec(),
        center_of_mass: mp.center_of_mass,
        mass: mp.total_mass,
    })
}

/// モード `mode` で噴射するスラスタの推力誤差（噴射するものが無ければ `None`）。
/// 噴射の割合は、モードの割り当てで [`STATE_THRUSTER_FIRING`] にいる台数と時間の割合（`duty`・`active`・予備機を `counted_states` で数える）。
/// モードが蝕の上書きを持つときは、蝕の中の噴射（上書きを当てた割り当て `in_eclipse`）も別に渡し、解析が日照率で重ねる。
pub(super) fn disturbance(
    ctx: &Context<'_>,
    mode: Option<&str>,
    thrusters: &[Thruster],
    mp: &MassPropertiesSummary,
    m: &mut MissingInputs,
) -> Option<ThrustDisturbance> {
    let mode = ctx.design.modes.get(mode?)?;
    let def = mode_def(mode);
    let firing = firing_in(ctx, &def, thrusters, m);
    // 蝕の割り当ての誤りも記録する（同じ誤りは日照中と同じ文なので、`MissingInputs::into_vec` が重複を除く）
    let eclipse_firing =
        (!def.eclipse.is_empty()).then(|| firing_in(ctx, &def.in_eclipse(), thrusters, m));
    let any = !firing.is_empty() || eclipse_firing.as_ref().is_some_and(|f| !f.is_empty());
    any.then_some(ThrustDisturbance {
        center_of_mass: mp.center_of_mass,
        firing,
        eclipse_firing,
    })
}

/// モード定義 `def` の割り当てで噴射するスラスタ。
fn firing_in(
    ctx: &Context<'_>,
    def: &ModeDef,
    thrusters: &[Thruster],
    m: &mut MissingInputs,
) -> Vec<FiringThruster> {
    thrusters
        .iter()
        .filter_map(|t| {
            let a = def.assignment(&t.id)?;
            let part = ctx.resolved.parts.get(t.id.as_str())?;
            let population = Population {
                count: part.count_or_one(),
                redundancy: parts::redundancy(part),
                states: &part.states,
            };
            // 噴射の状態にいる台数と時間割合（稼働台の duty と予備機を `counted_states` で分ける）
            let terms = match counted_states(a, population) {
                Ok(terms) => terms,
                Err(e) => {
                    m.push(
                        Target::mode(def.id.as_str(), Some(&t.id)),
                        format!("Thruster state assignment of mode {} ({e})", def.id),
                    );
                    return None;
                }
            };
            let firing_terms = terms.iter().filter(|(s, _, _)| s == STATE_THRUSTER_FIRING);
            let units: u32 = firing_terms.clone().map(|(_, _, n)| n).sum();
            let on_units: f64 = firing_terms.map(|(_, f, n)| f * f64::from(*n)).sum();
            (units > 0 && on_units > 0.0).then(|| FiringThruster {
                thruster: Thruster {
                    thrust: super::times(t.thrust, units),
                    ..t.clone()
                },
                firing_fraction: Fraction::new(on_units / f64::from(units)),
            })
        })
        .collect()
}
