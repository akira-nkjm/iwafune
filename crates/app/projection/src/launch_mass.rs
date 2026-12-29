//! 打ち上げ時のタンクの搭載推薬。推進系の質量特性と同じタンク別の搭載量を読む。

use crate::context::Context;
use crate::malformed::{checked, optional};
use crate::missing::MissingInputs;
use crate::parts;
use fune_model::Target;
use fune_model::builtin::Role;
use fune_model::resolve::ResolvedPart;
use sat_analysis::budget::{UncountedReason, UncountedUnloading};
use sat_analysis::orbit::UnplannedPropulsion;
use sat_analysis::propulsion::load::written_total;
use sat_analysis::propulsion::unloading::unloading_is_zero;
use sat_analysis::propulsion::{Propellant, PropellantOutput};
use sat_analysis::spec::Analysis;
use sat_units::typed::{Mass, Qty};
use std::collections::BTreeMap;

/// 推薬の解析の出力。入力の不足と計算の失敗は `m` に足す。
fn propellant(ctx: &Context<'_>, m: &mut MissingInputs) -> Option<PropellantOutput> {
    let input = match crate::propulsion::sequence(ctx) {
        Ok(input) => input,
        Err(e) => {
            m.extend(e);
            return None;
        }
    };
    match Propellant::run(&input) {
        Ok(out) => Some(out),
        Err(e) => {
            m.push(
                Target::any_part("propellant"),
                format!("Cannot compute the loaded propellant ({e})"),
            );
            None
        }
    }
}

/// 書いた搭載量だけで質量を決めるときに、書いていないタンク `unwritten` に抜けている RCS でのアンロードの推薬（名指す RCS が無ければ読まない）。
/// 質量に推薬の解析は要らないので、その入力の不足や計算の失敗では止めず、抜けている量が分からないことを伝える（質量によらない判定は続けられる）。
fn uncounted_beside_written(ctx: &Context<'_>, unwritten: &[String]) -> Option<UncountedUnloading> {
    let (thrusters, tanks) = crate::propulsion::tank_refs::rcs_drawing_from(ctx, unwritten)?;
    if let Ok(input) = optional(ctx, |ctx| checked(ctx, crate::propulsion::sequence))
        && let Ok(out) = Propellant::run(&input)
    {
        return out.uncounted_load;
    }
    // 推薬の解析は計算できない（マヌーバが無い設計も）。アンロードの推薬が 0 かは、アンロードの入力だけで分かることがある
    let (unloading, note) = optional(ctx, crate::propulsion::unloading);
    if unloading_is_zero(unloading.as_ref(), note, &thrusters) {
        return None;
    }
    Some(UncountedUnloading {
        thrusters: thrusters.into_iter().collect(),
        tanks: tanks.into_iter().collect(),
        reason: UncountedReason::PropellantNotComputed,
        uncounted_phases: Vec::new(),
    })
}

#[derive(Default)]
pub(crate) struct LaunchMass {
    tanks: BTreeMap<String, Qty<Mass>>,
    pub total_propellant: Option<Qty<Mass>>,
    /// 搭載量を書いていないタンクの ID（マヌーバが無いとき、推薬は 0 として数えるので、その注意に使う）。
    unwritten: Vec<String>,
    /// 搭載推薬に数えられなかった RCS でのアンロードの推薬
    pub uncounted_unloading: Option<UncountedUnloading>,
}

impl LaunchMass {
    pub fn read(ctx: &Context<'_>, m: &mut MissingInputs) -> Self {
        if !crate::propulsion::present(ctx) {
            return Self::default();
        }
        let tanks: BTreeMap<_, _> = parts::by_role(ctx, Role::PropellantTank)
            .filter_map(|p| {
                Some((
                    p.id.clone(),
                    crate::propulsion::written_tank_load(ctx, p, m)?,
                ))
            })
            .collect();
        let total_propellant = written_total(tanks.values().copied());
        if total_propellant.is_some() || ctx.ordered_maneuvers().is_empty() {
            let unwritten = parts::by_role(ctx, Role::PropellantTank)
                .filter(|p| !tanks.contains_key(&p.id))
                .map(|p| p.id.clone())
                .collect::<Vec<_>>();
            let uncounted_unloading = uncounted_beside_written(ctx, &unwritten);
            return Self {
                tanks,
                total_propellant,
                unwritten,
                uncounted_unloading,
            };
        }
        let Some(out) = propellant(ctx, m) else {
            return Self::default();
        };
        Self {
            uncounted_unloading: out.uncounted_load,
            total_propellant: Some(out.loaded_propellant),
            tanks: out
                .tanks
                .into_iter()
                .map(|row| (row.id, row.loaded))
                .collect(),
            unwritten: Vec::new(),
        }
    }

    /// マヌーバが無い設計の推薬の状態（書いた搭載量の合計と、書いていないタンク）。推薬を数える唯一の規則
    /// （書いた搭載量だけを数え、書いていないタンクは 0）をここから渡す。推進系の部品が無ければ `None`。
    pub fn without_maneuvers(
        ctx: &Context<'_>,
        m: &mut MissingInputs,
    ) -> Option<UnplannedPropulsion> {
        if !crate::propulsion::present(ctx) || !ctx.ordered_maneuvers().is_empty() {
            return None;
        }
        let read = Self::read(ctx, m);
        Some(UnplannedPropulsion {
            written: read.total_propellant,
            unwritten_tanks: read.unwritten,
        })
    }

    pub fn propellant_at(&self, id: &str) -> Option<Qty<Mass>> {
        self.tanks.get(id).copied().filter(|q| q.value() > 0.0)
    }

    /// 部品の単体質量と員数。推薬を含める場合は、タンクの総質量を員数 1 で返す。
    pub fn part(
        &self,
        ctx: &Context<'_>,
        p: &ResolvedPart,
        m: &mut MissingInputs,
    ) -> Option<(Qty<Mass>, u32)> {
        let dry = parts::mass_or_missing(ctx, p, m);
        if let Some(propellant) = self.propellant_at(&p.id) {
            let wet = match dry {
                Some(kg) => parts::extensive(p, kg) + propellant.value(),
                None => propellant.value(),
            };
            Some((Qty::from_raw(wet), 1))
        } else {
            Some((Qty::from_raw(dry?), p.count_or_one()))
        }
    }
}
