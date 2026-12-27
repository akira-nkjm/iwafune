//! タンクごとの推薬の使い方（`propulsion.propellant` の `tanks`・`maneuver_draws`）: 設計の列の各マヌーバがどのタンクからどれだけ引き、
//! 残りがどう減るか。
//!
//! - マヌーバの推薬は、スラスタが名指したタンクから、名指さなければ同じ推薬のタンクへ容積の比で分けて引く（[`super::tank_load`] の分け方と同じ）。
//!   RCS のアンロードの推薬は、列のあとに名指したタンクから引く（質量の列には入れない）。
//! - 使った量 `u`、残る量 `搭載量 − u`、使えず残る量（残留）`残る割合 × u`、使える余り `残る − 残留`。
//!   搭載量が書いた量なら、使える余りが負になる最初のマヌーバが「完了できないマヌーバ」で、足りない量は `残留 − 残る`。
//! - 搭載量が必要な量なら、残るのは残留だけ（余りは 0）。残る量は質量特性（`propulsion.mass_properties`）の寿命末期にも使う。

use super::input::PropulsionInput;
use super::load::LoadBasis;
use super::sequence::{Leg, Sequence};
use super::tank_pool::{key_of, only_name, pool_for};
use sat_units::typed::{Mass, Qty};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 足りないと判定する下限（引く量の合計に対する相対。搭載量をちょうど必要な量に合わせたときの丸めを足りないと見なさない）。
const SHORT_TOLERANCE: f64 = 1e-9;

/// マヌーバがタンク 1 つから引く推薬。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TankDraw {
    /// タンクの部品の ID
    pub tank: String,
    /// このマヌーバが引いた推薬（マージン込み。残る分は含めない）
    pub drawn_propellant: Qty<Mass>,
    /// このマヌーバのあとにタンクに残る推薬（搭載量 − そこまでに引いた量。足りなければ負）
    pub remaining_propellant: Qty<Mass>,
}

/// マヌーバ 1 つの推薬の引き方（設計の列。実行の順）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ManeuverDraw {
    pub maneuver: String,
    /// 使うスラスタ（無ければ推薬は引かない）
    pub thruster: Option<String>,
    /// 噴射前の質量
    pub mass_before: Qty<Mass>,
    /// 噴射後の質量
    pub mass_after: Qty<Mass>,
    /// 引いた推薬の合計
    pub drawn_propellant: Qty<Mass>,
    /// 引いたタンクごとの量と、そのあとの残り
    pub tanks: Vec<TankDraw>,
}

/// 搭載量では足りなくなる最初の場所。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Shortfall {
    /// 完了できないマヌーバ（RCS のアンロードで足りなくなるときは `None`）
    pub maneuver: Option<String>,
    /// 足りない量 [kg]（搭載量で使える量を超える推薬）
    pub kg: f64,
}

/// タンク 1 つの使い方 [kg]。
#[derive(Debug, Clone)]
pub(super) struct TankAccount {
    pub used: f64,
    pub remaining: f64,
    pub residual: f64,
    pub surplus: f64,
    pub short: Option<Shortfall>,
}

/// 設計の列の使い方（タンクごとと、マヌーバごと）。
pub(super) struct Account {
    pub tanks: Vec<TankAccount>,
    pub draws: Vec<ManeuverDraw>,
}

/// マヌーバ 1 つの推薬 `kg` の分け先（タンクの添字と量）。
fn split(input: &PropulsionInput, leg: &Leg<'_>, kg: f64) -> Vec<(usize, f64)> {
    let Some(t) = leg.thruster.filter(|_| kg > 0.0) else {
        return Vec::new();
    };
    if let Some(tank) = input.thruster_tanks.get(&t.id) {
        return input
            .tanks
            .iter()
            .position(|k| &k.id == tank)
            .map(|i| (i, kg))
            .into_iter()
            .collect();
    }
    let only = only_name(input);
    let tanks = pool_for(input, only, &key_of(t.propellant.as_ref(), only));
    let total: f64 = tanks.iter().map(|&j| input.tanks[j].volume.value()).sum();
    tanks
        .into_iter()
        .map(|j| {
            (
                j,
                kg * if total > 0.0 {
                    input.tanks[j].volume.value() / total
                } else {
                    0.0
                },
            )
        })
        .collect()
}

/// 設計の列の推薬をタンクから引いていく。`loads` はタンクごとの搭載量 [kg]（効く量）、`unloading_kg` は RCS が名指したタンクごとの
/// アンロードの推薬（マージン・残る分なし）、`eol_ratio` は搭載量が必要な量のときの「残る / 積む」の比。
pub(super) fn account(
    input: &PropulsionInput,
    seq: &Sequence<'_>,
    loads: &[f64],
    unloading_kg: &BTreeMap<String, f64>,
    (basis, residual, eol_ratio): (LoadBasis, f64, f64),
) -> Account {
    let n = input.tanks.len();
    let mut cum = vec![0.0; n];
    let mut short: Vec<Option<Shortfall>> = vec![None; n];
    let mut draws = Vec::with_capacity(seq.legs.len());
    for leg in &seq.legs {
        let kg = leg.propellant_kg.unwrap_or(0.0);
        let parts = split(input, leg, kg);
        for &(i, d) in &parts {
            cum[i] += d;
            let lack = (1.0 + residual) * cum[i] - loads[i];
            if basis == LoadBasis::Written
                && short[i].is_none()
                && lack > SHORT_TOLERANCE * (1.0 + residual) * cum[i]
            {
                short[i] = Some(Shortfall {
                    maneuver: Some(leg.maneuver.id.clone()),
                    kg: lack,
                });
            }
        }
        draws.push(ManeuverDraw {
            maneuver: leg.maneuver.id.clone(),
            thruster: leg.thruster.map(|t| t.id.clone()),
            mass_before: Qty::from_raw(leg.mass_before_kg),
            mass_after: Qty::from_raw(leg.mass_after_kg),
            drawn_propellant: Qty::from_raw(kg),
            tanks: parts
                .iter()
                .map(|&(i, d)| TankDraw {
                    tank: input.tanks[i].id.clone(),
                    drawn_propellant: Qty::from_raw(d),
                    remaining_propellant: Qty::from_raw(loads[i] - cum[i]),
                })
                .collect(),
        });
    }
    let tanks = (0..n)
        .map(|i| {
            let id = &input.tanks[i].id;
            let used = cum[i] + unloading_kg.get(id).copied().unwrap_or(0.0);
            if basis == LoadBasis::Required {
                let remaining = loads[i] * eol_ratio;
                return TankAccount {
                    used,
                    remaining,
                    residual: remaining,
                    surplus: 0.0,
                    short: None,
                };
            }
            let remaining = loads[i] - used;
            let res = residual * used;
            let surplus = remaining - res;
            let end_short = (short[i].is_none()
                && -surplus > SHORT_TOLERANCE * (1.0 + residual) * used)
                .then_some(Shortfall {
                    maneuver: None,
                    kg: -surplus,
                });
            TankAccount {
                used,
                remaining,
                residual: res,
                surplus,
                short: short[i].take().or(end_short),
            }
        })
        .collect();
    Account { tanks, draws }
}
