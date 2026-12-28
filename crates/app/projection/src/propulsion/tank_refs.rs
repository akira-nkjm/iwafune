//! スラスタが推薬を取るタンク（部品の属性 `tank`。[`fune_model::design::refs::TANK_ATTR`]）の読み取り（検査は [`super::tank_check`]）。
//!
//! 役割 `propulsion_thruster` と `thruster`（RCS）の部品と、マヌーバが指す部品が `tank` に書いたタンクの部品の ID を、推進系の入力
//! （`PropulsionInput::thruster_tanks`）に写す。書かなければ表に載せない（同じ推薬のタンクから取る）。
//! 指す部品が無い・役割が `propellant_tank` でなければ、その属性の不足の入力にする（直し方の候補はタンク）。

use crate::context::Context;
use crate::malformed::{is_malformed_attr, optional};
use crate::missing::MissingInputs;
use crate::parts::by_role;
use fune_model::Target;
use fune_model::builtin::Role;
use fune_model::design::refs::TANK_ATTR;
use fune_model::resolve::{ResolvedPart, SiValue};
use std::collections::{BTreeMap, BTreeSet};

/// 推薬を取るタンクを書ける部品（推進系のスラスタと RCS のスラスタ、マヌーバが指す部品。推進系の入力が採用する部品と同じ集合）。
pub(super) fn thrusters<'a>(ctx: &'a Context<'_>) -> Vec<&'a ResolvedPart> {
    let ordered = ctx.design.ordered_maneuvers();
    let referenced = super::maneuver_thrusters(&ordered);
    ctx.resolved
        .parts
        .values()
        .filter(|p| {
            matches!(p.role, Some(Role::PropulsionThruster | Role::Thruster))
                || referenced.contains(&p.id.as_str())
        })
        .collect()
}

/// 部品が書いたタンクの部品の ID（書かれていなければ `None`）。
pub(super) fn named(ctx: &Context<'_>, p: &ResolvedPart) -> Option<String> {
    match ctx.attr(p, TANK_ATTR)? {
        SiValue::Text(s) | SiValue::Enum(s) => Some(s.clone()),
        _ => None,
    }
}

/// タンクを名指す RCS（役割 `thruster`）の部品の ID（あれば、推薬の解析にアンロードの入力が要る）。
pub(super) fn rcs_with_tank(ctx: &Context<'_>) -> Vec<String> {
    by_role(ctx, Role::Thruster)
        .filter(|p| named(ctx, p).is_some())
        .map(|p| p.id.clone())
        .collect()
}

/// `tanks` のどれかを名指す RCS（役割 `thruster`）と、そのタンク（部品の ID）。無ければ `None`。
/// 書いた値の形が誤っていてタンクが分からない RCS は、`tanks` のどれからも取りうるとする（読めないことで呼ぶ側の計算は止めない）。
pub(crate) fn rcs_drawing_from(
    ctx: &Context<'_>,
    tanks: &[String],
) -> Option<(BTreeSet<String>, BTreeSet<String>)> {
    let (mut thrusters, mut drawn) = (BTreeSet::new(), BTreeSet::new());
    for p in by_role(ctx, Role::Thruster) {
        let tank = optional(ctx, |ctx| named(ctx, p));
        let unknown = is_malformed_attr(p, TANK_ATTR);
        let from = tanks.iter().filter(|t| unknown || tank.as_ref() == Some(t));
        let from: Vec<_> = from.cloned().collect();
        if !from.is_empty() {
            thrusters.insert(p.id.clone());
            drawn.extend(from);
        }
    }
    (!drawn.is_empty()).then_some((thrusters, drawn))
}

/// スラスタの部品の ID → 推薬を取るタンクの部品の ID。タンクの部品が無い・役割が違うものは不足の入力にして表に載せない。
pub(super) fn thruster_tanks(ctx: &Context<'_>, m: &mut MissingInputs) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for p in thrusters(ctx) {
        let Some(tank) = named(ctx, p) else {
            continue;
        };
        let is_tank = ctx
            .resolved
            .parts
            .get(tank.as_str())
            .is_some_and(|t| t.role == Some(Role::PropellantTank));
        if is_tank {
            out.insert(p.id.clone(), tank);
        } else {
            m.push(
                Target::attr(&p.id, TANK_ATTR),
                format!(
                    "Part {tank}, the tank of thruster {}, is not a propellant tank",
                    p.id
                ),
            );
        }
    }
    out
}
