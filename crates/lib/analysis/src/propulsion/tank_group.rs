//! 推薬の名前ごとの組（`propulsion.propellant` の `groups`）: 使うスラスタ・タンク・搭載量・タンクの容積の余裕・使い方。
//!
//! - 名前の無いスラスタ・タンクは、推薬が 1 種類だけならそれとみなす。
//! - `required` は設計の列が必要とする量（アンロードの推薬を含む）。`loaded_propellant` は効く搭載量: 書いた量（`load_basis` が `written`）か、
//!   書いてなければ `required`。容積の判定（`tank_volume`）は `loaded` の容積をタンクの容積と比べる。
//! - 使った量・残る量・残留・使える余りは組のタンクの合計。余りがもたらす ΔV は、列の終わりの質量（乾燥質量 + 全タンクの残る量）から、
//!   その組で最後に推薬を引いたスラスタの排気速度で `ve ln(m0 / (m0 − 余り))`（`sat_astro::rocket::delta_v`）。

use super::input::{PropulsionInput, TANK_MARGIN_WARNING};
use super::load::LoadBasis;
use super::sequence::Sequence;
use super::tank_load::{Draws, Need, PropellantTankRow, load_verb};
use super::tank_pool::{key_of, only_name};
use super::tank_use::TankAccount;
use crate::spec::{Check, Verdict, margin_verdict, quantity_text, ratio_margin};
use sat_astro::rocket::{delta_v, exhaust_velocity};
use sat_units::typed::{Fraction, Mass, MassDensity, Qty, Velocity, Volume};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 推薬 1 種類とそのタンク。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PropellantGroup {
    /// 推薬の名前（スラスタにもタンクにも名前が無ければ `None`）
    pub propellant: Option<String>,
    /// この推薬を使うスラスタ
    pub thrusters: Vec<String>,
    pub tanks: Vec<String>,
    /// 設計の列が必要とする推薬（マージン込みで使う分 + 残る分 + アンロードの分）
    pub required: Qty<Mass>,
    /// 積む推薬: 書いた搭載量の合計（`load_basis` が `written`）か、書いてなければ `required`
    pub loaded_propellant: Qty<Mass>,
    /// `loaded_propellant` が書いた量か、必要な量か
    pub load_basis: LoadBasis,
    pub density: Option<Qty<MassDensity>>,
    /// 必要な推薬の容積（密度が無ければ `None`）
    pub required_volume: Option<Qty<Volume>>,
    pub tank_volume: Qty<Volume>,
    /// タンクの容積の余裕 = タンク / 積む量の容積 − 1（積む量が 0 か判定できなければ `None`）
    pub volume_margin: Option<Fraction>,
    /// 容量に対する搭載量の割合（密度が無ければ `None`）
    pub fill_ratio: Option<Fraction>,
    /// 設計の列が引く推薬（組のタンクの合計。マージン込み、残る分は含めない）
    pub used_propellant: Qty<Mass>,
    /// 列のあとに組のタンクに残る推薬
    pub remaining_propellant: Qty<Mass>,
    /// 残る推薬のうち使えない分（残留）
    pub residual_propellant: Qty<Mass>,
    /// 残る推薬のうち使える余り（必要な量を積むなら 0。負なら足りない）
    pub usable_surplus: Qty<Mass>,
    /// 使える余りを列の終わりに最後のスラスタで噴射したときの ΔV（その組のスラスタが推薬を引かなければ `None`）
    pub surplus_delta_v: Option<Qty<Velocity>>,
    pub checks: Vec<Check>,
}

/// 組を作るための、列の全体の値。
pub(super) struct Context<'a, 'b> {
    pub input: &'a PropulsionInput,
    pub seq: &'a Sequence<'b>,
    pub draws: &'a Draws<'a>,
    pub rows: &'a [PropellantTankRow],
    pub needs: &'a [Need],
    pub account: &'a [TankAccount],
    pub basis: LoadBasis,
}

/// 組 1 つの集計の元（スラスタ・タンクの添字・必要な推薬）。
#[derive(Default)]
struct Members {
    thrusters: Vec<String>,
    tanks: Vec<usize>,
    required: f64,
}

/// 推薬の名前ごとに、使う推薬・スラスタ・タンクを集める。
pub(super) fn groups(cx: &Context<'_, '_>) -> Vec<PropellantGroup> {
    let only = only_name(cx.input);
    let mut by: BTreeMap<Option<String>, Members> = BTreeMap::new();
    for t in &cx.input.thrusters {
        let e = by.entry(key_of(t.propellant.as_ref(), only)).or_default();
        e.thrusters.push(t.id.clone());
    }
    for (i, t) in cx.rows.iter().enumerate() {
        let e = by.entry(key_of(t.propellant.as_ref(), only)).or_default();
        e.tanks.push(i);
        e.required += cx.draws.named.get(t.id.as_str()).copied().unwrap_or(0.0)
            + t.unloading_propellant.value();
    }
    // タンクの無い組も、名指しされない推薬の全量を判定に使う。
    for (key, (required, _)) in &cx.draws.pooled {
        by.entry(key.clone()).or_default().required += required;
    }
    let end_mass = cx.input.dry_mass.value() + cx.account.iter().map(|a| a.remaining).sum::<f64>();
    by.into_iter()
        .map(|(name, m)| group(cx, name, m, end_mass))
        .collect()
}

/// 組の ΔV を出すスラスタの排気速度（組のスラスタが最後に推薬を引いたもの）。
fn last_exhaust_velocity(seq: &Sequence<'_>, thrusters: &[String]) -> Option<f64> {
    seq.legs
        .iter()
        .rev()
        .filter(|l| l.propellant_kg.is_some_and(|p| p > 0.0))
        .find_map(|l| l.thruster.filter(|t| thrusters.contains(&t.id)))
        .map(|t| exhaust_velocity(t.isp.value()))
}

/// 組の判定の元の値。
struct Sizes {
    required: f64,
    loaded: f64,
    loaded_volume: Option<f64>,
    tank_volume: f64,
    has_tanks: bool,
    has_density: bool,
    margin: Option<Fraction>,
}

/// 組の判定（タンクが無い・密度が無い・容積の余裕）。
fn group_checks(basis: LoadBasis, name: &str, z: &Sizes) -> Vec<Check> {
    let mut checks = Vec::new();
    if z.required > 0.0 && !z.has_tanks {
        checks.push(Check::new(
            "tank",
            "Tank",
            Verdict::Violation,
            format!("No tank holds {name}"),
        ));
    } else if (z.required > 0.0 || z.loaded > 0.0) && !z.has_density {
        checks.push(Check::new(
            "density",
            "Propellant density",
            Verdict::Warning,
            format!("No density for {name}, so tank volume is not checked"),
        ));
    } else if let (Some(v), true) = (z.loaded_volume, z.has_tanks) {
        let verdict = z.margin.map_or(Verdict::Ok, |m| {
            margin_verdict(m.value(), TANK_MARGIN_WARNING)
        });
        checks.push(
            Check::new(
                "tank_volume",
                "Tank volume",
                verdict,
                format!(
                    "{name}: {} {} / tank {}",
                    load_verb(basis),
                    quantity_text::<Volume>(v),
                    quantity_text::<Volume>(z.tank_volume)
                ),
            )
            .with_ratio_margin(z.margin),
        );
    }
    checks
}

fn group(
    cx: &Context<'_, '_>,
    propellant: Option<String>,
    m: Members,
    end_mass: f64,
) -> PropellantGroup {
    let Members {
        thrusters,
        tanks: idx,
        required,
    } = m;
    let tanks: Vec<_> = idx.iter().map(|&i| &cx.input.tanks[i]).collect();
    let tank_volume: f64 = tanks.iter().map(|t| t.volume.value()).sum();
    let density = tanks.iter().find_map(|t| t.density);
    let loaded = match cx.basis {
        LoadBasis::Required => required,
        LoadBasis::Written => idx.iter().map(|&i| cx.needs[i].loaded).sum(),
    };
    let required_volume = density.map(|rho| required / rho.value());
    let loaded_volume = density.map(|rho| loaded / rho.value());
    let margin = loaded_volume.and_then(|v| ratio_margin(tank_volume, v));
    let checks = group_checks(
        cx.basis,
        propellant.as_deref().unwrap_or("propellant"),
        &Sizes {
            required,
            loaded,
            loaded_volume,
            tank_volume,
            has_tanks: !tanks.is_empty(),
            has_density: density.is_some(),
            margin,
        },
    );
    let sum =
        |pick: fn(&TankAccount) -> f64| idx.iter().map(|&i| pick(&cx.account[i])).sum::<f64>();
    let surplus = sum(|a| a.surplus);
    let dv = last_exhaust_velocity(cx.seq, &thrusters)
        .and_then(|ve| delta_v(ve, end_mass, surplus.max(0.0)));
    let capacity = density.map(|rho| tank_volume * rho.value());
    PropellantGroup {
        propellant,
        thrusters,
        tanks: tanks.iter().map(|t| t.id.clone()).collect(),
        required: Qty::from_raw(required),
        loaded_propellant: Qty::from_raw(loaded),
        load_basis: cx.basis,
        density,
        required_volume: required_volume.map(Qty::from_raw),
        tank_volume: Qty::from_raw(tank_volume),
        volume_margin: margin,
        fill_ratio: capacity
            .filter(|c| *c > 0.0)
            .map(|c| Fraction::new(loaded / c)),
        used_propellant: Qty::from_raw(sum(|a| a.used)),
        remaining_propellant: Qty::from_raw(sum(|a| a.remaining)),
        residual_propellant: Qty::from_raw(sum(|a| a.residual)),
        usable_surplus: Qty::from_raw(surplus),
        surplus_delta_v: dv.map(Qty::from_raw),
        checks,
    }
}
