//! 打ち上げ時のタンクの搭載推薬。推進系の質量特性と同じタンク別の搭載量を読む。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::parts;
use fune_model::Target;
use fune_model::builtin::Role;
use fune_model::resolve::ResolvedPart;
use sat_analysis::budget::UncountedUnloading;
use sat_analysis::orbit::UnplannedPropulsion;
use sat_analysis::propulsion::Propellant;
use sat_analysis::propulsion::load::written_total;
use sat_analysis::spec::Analysis;
use sat_units::typed::{Mass, Qty};
use std::collections::BTreeMap;

/// 搭載量を書いていないタンク `unwritten` に入るはずで、数えられなかった RCS でのアンロードの推薬。
/// 書いた搭載量の質量は推進系の入力によらず決まるので、その入力が足りなくても質量は不足にしない（足りない入力は推進系の解析が伝える）。
fn uncounted_in_unwritten(ctx: &Context<'_>, unwritten: &[String]) -> Option<UncountedUnloading> {
    if unwritten.is_empty() || ctx.design.maneuvers.is_empty() {
        return None;
    }
    let input = crate::propulsion::sequence(ctx).ok()?;
    Propellant::run(&input).ok()?.uncounted_load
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
        if total_propellant.is_some() || ctx.design.maneuvers.is_empty() {
            let unwritten = parts::by_role(ctx, Role::PropellantTank)
                .filter(|p| !tanks.contains_key(&p.id))
                .map(|p| p.id.clone())
                .collect::<Vec<_>>();
            let uncounted_unloading = uncounted_in_unwritten(ctx, &unwritten);
            return Self {
                tanks,
                total_propellant,
                unwritten,
                uncounted_unloading,
            };
        }
        let input = match crate::propulsion::sequence(ctx) {
            Ok(input) => input,
            Err(e) => {
                m.extend(e);
                return Self::default();
            }
        };
        match Propellant::run(&input) {
            Ok(out) => Self {
                uncounted_unloading: out.uncounted_load,
                total_propellant: Some(out.loaded_propellant),
                tanks: out
                    .tanks
                    .into_iter()
                    .map(|row| (row.id, row.loaded))
                    .collect(),
                unwritten: Vec::new(),
            },
            Err(e) => {
                m.push(
                    Target::any_part("propellant"),
                    format!("Cannot compute the loaded propellant ({e})"),
                );
                Self::default()
            }
        }
    }

    /// マヌーバが無い設計の推薬の状態（書いた搭載量の合計と、書いていないタンク）。推薬を数える唯一の規則
    /// （書いた搭載量だけを数え、書いていないタンクは 0）をここから渡す。推進系の部品が無ければ `None`。
    pub fn without_maneuvers(
        ctx: &Context<'_>,
        m: &mut MissingInputs,
    ) -> Option<UnplannedPropulsion> {
        if !crate::propulsion::present(ctx) || !ctx.design.maneuvers.is_empty() {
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
