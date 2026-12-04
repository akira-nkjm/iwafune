//! 推薬のタンクごとの内訳（`propulsion.propellant` の `tanks`）。
//!
//! スラスタが推薬を取るタンクは、スラスタが名指したタンク（[`PropulsionInput::thruster_tanks`]）か、名指さなければ同じ推薬のタンク。
//! - **名指したタンク**: そのスラスタが使う推薬（マージン込み + 残る分）が全部そのタンクに入る。RCS でのアンロードの推薬
//!   （区間ごとの推薬を、噴射するスラスタの流量の比で分けたもの。[`super::unloading::propellant_by_tank`]）も、名指したタンクにだけ入る。
//! - **名指さないスラスタ**: 同じ推薬のタンクのうち、どのスラスタにも名指されていないものへ容積の比で分ける
//!   （全部が名指されていれば、その推薬のタンク全部へ容積の比で分ける）。タンクを一つも名指さない設計では、推薬の名前ごとの
//!   組（`PropellantGroup`）の積む量を、組のタンクへ容積の比で分けるこれまでの計算と同じ数になる。
//! - RCS のスラスタがタンクを名指さなければ、アンロードの推薬はどのタンクにも入らない（`dv_budget` の `unloading` の行だけ）。
//!
//! 容積の判定（`Check`）は、スラスタがタンクを名指した推薬の組のタンクにだけ付ける（名指さなければ組の判定と同じ値になる）。

use super::input::{PropulsionInput, TANK_MARGIN_WARNING};
use super::load::LoadBasis;
use super::sequence::Sequence;
use super::tank_pool::{is_named, key_of, only_name, pool_for};
use super::tank_use::TankAccount;
use crate::spec::{AnalysisError, Check, Verdict, margin_verdict, quantity_text, ratio_margin};
use sat_units::typed::{Fraction, Mass, MassDensity, Qty, Volume};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 推薬のタンク 1 つの内訳。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PropellantTankRow {
    /// タンクの部品の ID
    pub id: String,
    /// 推薬の名前
    pub propellant: Option<String>,
    /// このタンクから推薬を取るスラスタ
    pub thrusters: Vec<String>,
    /// スラスタがこのタンクを名指しているか（`false` は同じ推薬のタンクとして容積の比で分けた）
    pub named: bool,
    /// マヌーバに積む推薬（マージン込みで使う分 + 残る分）
    pub maneuver_propellant: Qty<Mass>,
    /// RCS でのアンロードに積む推薬（使う分 + 残る分。RCS のスラスタがこのタンクを名指したときだけ 0 でない）
    pub unloading_propellant: Qty<Mass>,
    /// 積む推薬。搭載量を書いたタンクはその量（`load_basis` が `written`）。書かなければ必要な量（マヌーバ + アンロード）
    pub loaded: Qty<Mass>,
    /// `loaded` が書いた量か、必要な量か
    pub load_basis: LoadBasis,
    /// 容量に対する搭載量の割合（密度が無ければ `None`）
    pub fill_ratio: Option<Fraction>,
    /// 設計の列（とアンロード）が引く推薬（マージン込み。残る分は含めない）
    pub used_propellant: Qty<Mass>,
    /// 列のあとにタンクに残る推薬 = 搭載量 − 使った量（必要な量を積むなら残る割合の分だけ。足りなければ負）
    pub remaining_propellant: Qty<Mass>,
    /// 残る推薬のうち使えない分（残る割合 × 使った量。必要な量を積むなら残る量と同じ）
    pub residual_propellant: Qty<Mass>,
    /// 残る推薬のうち使える余り = 残る − 残留（必要な量を積むなら 0。負なら足りない）
    pub usable_surplus: Qty<Mass>,
    /// タンクの容積
    pub volume: Qty<Volume>,
    pub density: Option<Qty<MassDensity>>,
    /// 必要な推薬（マヌーバ + アンロード）の容積（密度が無ければ `None`）
    pub required_volume: Option<Qty<Volume>>,
    /// 入れられる推薬の質量 = 容積 × 密度（密度が無ければ `None`）
    pub capacity: Option<Qty<Mass>>,
    /// 容積の余裕 = タンク / 積む量の容積 − 1（積む量が 0 か判定できなければ `None`。積む量は `loaded`）
    pub volume_margin: Option<Fraction>,
    pub checks: Vec<Check>,
}

/// スラスタ `id` のマヌーバが使う推薬 [kg]（マージン込み。残る分は含めない）。
fn thruster_used_kg(seq: &Sequence<'_>, id: &str) -> f64 {
    seq.legs
        .iter()
        .filter(|l| l.thruster.is_some_and(|x| x.id == id))
        .filter_map(|l| l.propellant_kg)
        .sum()
}

/// スラスタが取る推薬の振り分け（タンクの部品の ID・推薬の名前ごと）。
pub(super) struct Draws<'a> {
    /// 名指したタンクの、マヌーバに積む推薬 [kg]
    pub(super) named: BTreeMap<&'a str, f64>,
    /// 名指したタンクから取るスラスタ
    named_by: BTreeMap<&'a str, Vec<String>>,
    /// 名指さないスラスタの推薬の名前ごとの、マヌーバに積む推薬 [kg] とスラスタ
    pub(super) pooled: BTreeMap<Option<String>, (f64, Vec<String>)>,
}

/// 名指さないスラスタの推薬と名指したタンクの推薬を、スラスタの順に集める。
pub(super) fn draws<'a>(
    input: &'a PropulsionInput,
    seq: &Sequence<'_>,
    residual: f64,
) -> Result<Draws<'a>, AnalysisError> {
    for (thruster, tank) in &input.thruster_tanks {
        if !input.tanks.iter().any(|k| &k.id == tank) {
            return Err(AnalysisError::InvalidInput(format!(
                "Thruster {thruster} draws from tank {tank}, which is not in the tank list"
            )));
        }
    }
    let only = only_name(input);
    let mut d = Draws {
        named: BTreeMap::new(),
        named_by: BTreeMap::new(),
        pooled: BTreeMap::new(),
    };
    for t in &input.thrusters {
        let loaded = thruster_used_kg(seq, &t.id) * (1.0 + residual);
        if let Some(tank) = input.thruster_tanks.get(&t.id) {
            *d.named.entry(tank.as_str()).or_insert(0.0) += loaded;
            d.named_by
                .entry(tank.as_str())
                .or_default()
                .push(t.id.clone());
        } else {
            let e = d
                .pooled
                .entry(key_of(t.propellant.as_ref(), only))
                .or_default();
            e.0 += loaded;
            e.1.push(t.id.clone());
        }
    }
    Ok(d)
}

/// タンク `i` の、名指さないスラスタの推薬の取り分 [kg] と、そのスラスタ（分け先でなければ 0 と空）。容積の比 `v / Σv`。
fn pooled_share(
    input: &PropulsionInput,
    d: &Draws<'_>,
    only: Option<&String>,
    i: usize,
) -> (f64, Vec<String>) {
    let key = key_of(input.tanks[i].propellant.as_ref(), only);
    let tanks = pool_for(input, only, &key);
    if !tanks.contains(&i) {
        return (0.0, Vec::new());
    }
    let Some((required, thrusters)) = d.pooled.get(&key) else {
        return (0.0, Vec::new());
    };
    let total: f64 = tanks.iter().map(|&j| input.tanks[j].volume.value()).sum();
    let v = input.tanks[i].volume.value();
    (
        required * if total > 0.0 { v / total } else { 0.0 },
        thrusters.clone(),
    )
}

/// タンク 1 つの、必要な推薬と効く搭載量 [kg]。
#[derive(Debug, Clone, Copy)]
pub(super) struct Need {
    /// マヌーバに積む推薬（マージン込み + 残る分）
    pub maneuver: f64,
    /// RCS でのアンロードに積む推薬（使う分 + 残る分）
    pub unloading: f64,
    /// 効く搭載量: 書いた量（書いてなければ 0）か、必要な量（マヌーバ + アンロード）
    pub loaded: f64,
}

impl Need {
    /// 必要な推薬（マヌーバ + アンロード）。
    pub fn needed(&self) -> f64 {
        self.maneuver + self.unloading
    }
}

/// タンクごとの必要な推薬と効く搭載量（入力のタンクの順）。`unloading_kg` は RCS が名指したタンクごとのアンロードの推薬 [kg]
/// （マージン・残る分なし）。搭載量を書いたタンクがあれば（[`LoadBasis::Written`]）、効く搭載量は書いた量（`load` の唯一の置き場）。
pub(super) fn needs(
    input: &PropulsionInput,
    d: &Draws<'_>,
    residual: f64,
    unloading_kg: &BTreeMap<String, f64>,
) -> Vec<Need> {
    let only = only_name(input);
    let basis = super::load::basis(input);
    (0..input.tanks.len())
        .map(|i| {
            let tank = &input.tanks[i];
            let (share, _) = pooled_share(input, d, only, i);
            let maneuver = share + d.named.get(tank.id.as_str()).copied().unwrap_or(0.0);
            let unloading = unloading_kg
                .get(&tank.id)
                .map_or(0.0, |u| u * (1.0 + residual));
            let loaded = match basis {
                LoadBasis::Required => maneuver + unloading,
                LoadBasis::Written => tank.loaded.map_or(0.0, |m| m.value()),
            };
            Need {
                maneuver,
                unloading,
                loaded,
            }
        })
        .collect()
}

/// タンクごとの内訳（入力のタンクの順）。`needs` は [`needs`]、`account` は設計の列の使い方（[`super::tank_use::account`]）。
pub(super) fn rows(
    input: &PropulsionInput,
    d: &Draws<'_>,
    needs: &[Need],
    account: &[TankAccount],
) -> Vec<PropellantTankRow> {
    let only = only_name(input);
    let basis = super::load::basis(input);
    let group_has_named = |i: usize| {
        let k = key_of(input.tanks[i].propellant.as_ref(), only);
        input
            .tanks
            .iter()
            .any(|t| key_of(t.propellant.as_ref(), only) == k && is_named(input, &t.id))
    };
    (0..input.tanks.len())
        .map(|i| {
            let tank = &input.tanks[i];
            let (_, pooled) = pooled_share(input, d, only, i);
            let (need, acct) = (needs[i], &account[i]);
            let mut thrusters = d
                .named_by
                .get(tank.id.as_str())
                .cloned()
                .unwrap_or_default();
            for (id, t) in &input.thruster_tanks {
                if t == &tank.id && !thrusters.contains(id) {
                    thrusters.push(id.clone());
                }
            }
            thrusters.extend(pooled);
            let loaded_volume = tank.density.map(|rho| need.loaded / rho.value());
            let margin = loaded_volume.and_then(|v| ratio_margin(tank.volume.value(), v));
            let checks = if group_has_named(i) || basis == LoadBasis::Written {
                volume_check(
                    &tank.id,
                    tank.volume.value(),
                    (loaded_volume, basis),
                    margin,
                )
            } else {
                Vec::new()
            };
            let capacity = tank.density.map(|rho| tank.volume.value() * rho.value());
            PropellantTankRow {
                id: tank.id.clone(),
                propellant: tank.propellant.clone(),
                thrusters,
                named: is_named(input, &tank.id),
                maneuver_propellant: Qty::from_raw(need.maneuver),
                unloading_propellant: Qty::from_raw(need.unloading),
                loaded: Qty::from_raw(need.loaded),
                load_basis: basis,
                fill_ratio: capacity
                    .filter(|c| *c > 0.0)
                    .map(|c| Fraction::new(need.loaded / c)),
                used_propellant: Qty::from_raw(acct.used),
                remaining_propellant: Qty::from_raw(acct.remaining),
                residual_propellant: Qty::from_raw(acct.residual),
                usable_surplus: Qty::from_raw(acct.surplus),
                volume: tank.volume,
                density: tank.density,
                required_volume: tank
                    .density
                    .map(|rho| Qty::from_raw(need.needed() / rho.value())),
                capacity: capacity.map(Qty::from_raw),
                volume_margin: margin,
                checks,
            }
        })
        .collect()
}

/// 容積の判定の文の動詞（書いた搭載量は `loaded`、必要な量は `needs`）。
pub(super) fn load_verb(basis: LoadBasis) -> &'static str {
    match basis {
        LoadBasis::Written => "loaded",
        LoadBasis::Required => "needs",
    }
}

/// タンク 1 つの容積の判定（密度が無ければ判定しない。組の判定が密度の警告を出す）。
fn volume_check(
    id: &str,
    volume: f64,
    (loaded, basis): (Option<f64>, LoadBasis),
    margin: Option<Fraction>,
) -> Vec<Check> {
    let Some(v) = loaded else {
        return Vec::new();
    };
    let verdict = margin.map_or(Verdict::Ok, |m| {
        margin_verdict(m.value(), TANK_MARGIN_WARNING)
    });
    vec![
        Check::new(
            "tank_volume",
            "Tank volume",
            verdict,
            format!(
                "Tank {id}: {} {} / tank {}",
                load_verb(basis),
                quantity_text::<Volume>(v),
                quantity_text::<Volume>(volume)
            ),
        )
        .with_ratio_margin(margin),
    ]
}
