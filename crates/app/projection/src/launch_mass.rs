//! 打ち上げ時のタンクの搭載推薬。推進系の質量特性と同じタンク別の搭載量を読む。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::parts;
use fune_model::Target;
use fune_model::builtin::Role;
use fune_model::resolve::ResolvedPart;
use sat_analysis::propulsion::Propellant;
use sat_analysis::propulsion::load::written_total;
use sat_analysis::spec::Analysis;
use sat_units::typed::{Mass, Qty};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct LaunchMass {
    tanks: BTreeMap<String, Qty<Mass>>,
    pub total_propellant: Option<Qty<Mass>>,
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
            return Self {
                tanks,
                total_propellant,
            };
        }
        let input = match crate::propulsion::maneuvers(ctx) {
            Ok(input) => input,
            Err(e) => {
                m.extend(e);
                return Self::default();
            }
        };
        match Propellant::run(&input) {
            Ok(out) => Self {
                total_propellant: Some(out.loaded_propellant),
                tanks: out
                    .tanks
                    .into_iter()
                    .map(|row| (row.id, row.loaded))
                    .collect(),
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
