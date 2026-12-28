//! RCS でのアンロードの推薬と ΔV（`propulsion.dv_budget` の区分 `unloading` に足す計算値）。
//!
//! 区間（leg）ごとに `aocs.rw_unloading` を、その区間の軌道・姿勢則・形態で 1 回だけ評価する（時系列は区間の代表の期間。区間の長さ全体は積分しない）。
//! 区間の長さ `T`（フェーズの `duration`。フェーズに期間が無い設計はミッション期間の 1 区間）に対し、
//! 捨てる角運動量 `ΔH = H_day × T / 1 日`、推薬 `m = m_day × T / 1 日`、ΔV `Δv = Δv_day × T / 1 日`（`H_day`・`m_day`・`Δv_day` は
//! [`crate::aocs::RwUnloadingRcs`]。推薬の量 `m = ΔH / (腕 · Isp · g₀)` と ΔV 換算は `rcs_unload` と `sat_astro::rocket` が持つ）。
//! ΔV は日数に比例するとみなす（質量は入力の機体の質量のまま）ので区間の和が使える。
//!
//! - 期間の無い区間は足さずに一覧にだけ載せる（`counted = false`）。
//! - 捨てる向きのスラスタが無い区間は足さず、**警告**を出す（0 として黙って足さない）。足せる区間が 1 つも無ければ理由（[`UnloadingNote`]）を返す。
//! - 磁気トルカでのアンロードは足さない（RCS が無ければ [`UnloadingNote::NoRcs`]）。

use super::input::{PropulsionInput, UnloadingInput, UnloadingLeg, UnloadingNote};
use crate::aocs::RwUnloading;
use crate::budget::{UncountedReason, UncountedUnloading};
use crate::spec::{Analysis, AnalysisError, Check, Verdict};
use sat_astro::constants::SECONDS_PER_DAY;
use sat_astro::rocket::{exhaust_velocity, mass_flow_kg_s};
use sat_units::typed::{AngularMomentum, Mass, Qty, Time, Velocity};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// 区間 1 つのアンロード。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DvUnloadingLeg {
    /// フェーズの ID（ミッション期間の区間は `None`）
    pub phase: Option<String>,
    /// 区間の長さ（無ければ足していない）
    pub duration: Option<Qty<Time>>,
    /// 合計に足したか（期間が無い・捨てる向きが無い区間は `false`）
    pub counted: bool,
    /// 区間で捨てる角運動量
    pub dumped_momentum: Option<Qty<AngularMomentum>>,
    /// 最も推薬の要る向き（機体の ±x・±y・±z）
    pub worst_direction: Option<String>,
    /// 区間の推薬
    pub propellant: Option<Qty<Mass>>,
    /// 区間の ΔV 換算
    pub delta_v: Option<Qty<Velocity>>,
}

/// RCS でのアンロードの合計（足した区間の和）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DvUnloading {
    /// 区間（入力の順。足していない区間も載せる）
    pub legs: Vec<DvUnloadingLeg>,
    /// 足した区間の長さの和
    pub covered_duration: Qty<Time>,
    /// 捨てる角運動量の合計
    pub dumped_momentum: Qty<AngularMomentum>,
    /// 推薬の合計
    pub propellant: Qty<Mass>,
    /// ΔV 換算の合計（区分 `unloading` に足す値）
    pub delta_v: Qty<Velocity>,
}

/// アンロードの寄与（足せたか、足せない理由、区間の警告）。
pub(super) struct Contribution {
    pub unloading: Option<DvUnloading>,
    pub note: Option<UnloadingNote>,
    pub checks: Vec<Check>,
}

/// 区間 1 つの結果。RCS が無ければ `None`。
fn leg(l: &UnloadingLeg) -> Result<Option<(DvUnloadingLeg, Option<Check>)>, AnalysisError> {
    let uncounted = |direction| DvUnloadingLeg {
        phase: l.phase.clone(),
        duration: l.duration,
        counted: false,
        dumped_momentum: None,
        worst_direction: direction,
        propellant: None,
        delta_v: None,
    };
    let Some(duration) = l.duration else {
        return Ok(Some((uncounted(None), None)));
    };
    let Some(rcs) = RwUnloading::run(&l.rw_unloading)?.rcs_unloading else {
        return Ok(None);
    };
    let days = duration.value() / SECONDS_PER_DAY;
    let (Some(mp), Some(dv)) = (rcs.per_day.propellant, rcs.delta_v_per_day) else {
        let label = rcs.per_day.label;
        let who = l
            .phase
            .as_ref()
            .map_or_else(|| "The mission".to_owned(), |p| format!("Phase {p}"));
        let check = if rcs.per_day.propellant.is_some() {
            Check::new(
                "unloading_delta_v",
                "RCS unloading delta-V conversion",
                Verdict::Warning,
                format!(
                    "{who}: daily RCS propellant must be below spacecraft mass for delta-V conversion, so its unloading is not included"
                ),
            )
        } else {
            Check::new(
                "unloading_direction",
                "Directions RCS can unload",
                Verdict::Warning,
                format!(
                    "{who}: no thruster can produce torque to dump momentum along {label}, so its unloading is not included"
                ),
            )
        };
        return Ok(Some((uncounted(Some(label)), Some(check))));
    };
    Ok(Some((
        DvUnloadingLeg {
            counted: true,
            dumped_momentum: Some(Qty::from_raw(rcs.momentum_per_day.value() * days)),
            worst_direction: Some(rcs.per_day.label),
            propellant: Some(Qty::from_raw(mp.value() * days)),
            delta_v: Some(Qty::from_raw(dv.value() * days)),
            ..uncounted(None)
        },
        None,
    )))
}

/// タンクごとのアンロードの推薬（[`propellant_by_tank`]）。
#[derive(Debug, Default)]
pub(super) struct TankPropellant {
    /// タンクの部品の ID → 推薬 [kg]
    pub by_tank: BTreeMap<String, f64>,
    /// 推薬を求められなかった区間（その区間で使う RCS がタンクを名指すものだけ）
    pub unsolved: Vec<UnsolvedLeg>,
}

/// 推薬を求められなかった区間。
#[derive(Debug)]
pub(super) struct UnsolvedLeg {
    /// フェーズの ID（ミッション期間の区間は `None`）
    pub phase: Option<String>,
    /// その区間で使う、タンクを名指す RCS のスラスタの ID
    pub thrusters: Vec<String>,
}

/// アンロードの推薬を、噴射するスラスタが取るタンクごとに分ける（タンクの部品の ID → 推薬 [kg]。マージン・残る分は含めない）。
/// 区間の推薬（足した区間と同じ: 期間があり、捨てる向きにスラスタがある区間）を、同時に同じ時間だけ噴射するスラスタの推薬の流量
/// （`sat_astro::rocket::mass_flow_kg_s`）の比で分ける。`tanks` に載っていないスラスタの分はどのタンクにも入れない（タンクを書かなければ
/// RCS の推薬はどのタンクにも数えない）。期間があるのに推薬を求められない区間（捨てる向きのスラスタが無い）は足さず、[`TankPropellant::unsolved`] に残す。
pub(super) fn propellant_by_tank(
    u: &UnloadingInput,
    tanks: &BTreeMap<String, String>,
) -> Result<TankPropellant, AnalysisError> {
    let mut out = TankPropellant::default();
    for l in &u.legs {
        let (Some(duration), Some(input)) = (l.duration, &l.rw_unloading.rcs) else {
            continue;
        };
        // 長さ 0 の区間は、向きによらず推薬も 0
        if duration.value() == 0.0 {
            continue;
        }
        let Some(rcs) = RwUnloading::run(&l.rw_unloading)?.rcs_unloading else {
            continue;
        };
        let Some(per_day) = rcs.per_day.propellant else {
            let thrusters: Vec<String> = input
                .thrusters
                .iter()
                .filter(|t| tanks.contains_key(&t.id))
                .map(|t| t.id.clone())
                .collect();
            if !thrusters.is_empty() {
                out.unsolved.push(UnsolvedLeg {
                    phase: l.phase.clone(),
                    thrusters,
                });
            }
            continue;
        };
        let leg_kg = per_day.value() * duration.value() / SECONDS_PER_DAY;
        let flows: Vec<(&str, f64)> = input
            .thrusters
            .iter()
            .filter(|t| rcs.per_day.thrusters.contains(&t.id))
            .map(|t| {
                let flow = mass_flow_kg_s(t.thrust.value(), exhaust_velocity(t.isp.value()));
                (t.id.as_str(), flow)
            })
            .collect();
        let total: f64 = flows.iter().map(|(_, f)| f).sum();
        if total <= 0.0 {
            continue;
        }
        for (id, flow) in flows {
            if let Some(tank) = tanks.get(id) {
                *out.by_tank.entry(tank.clone()).or_insert(0.0) += leg_kg * flow / total;
            }
        }
    }
    Ok(out)
}

/// 区間ごとに求めて足す。
pub(super) fn contribution(u: &UnloadingInput) -> Result<Contribution, AnalysisError> {
    let mut legs = Vec::new();
    let mut checks = Vec::new();
    for l in &u.legs {
        let Some((leg, check)) = leg(l)? else {
            return Ok(Contribution {
                unloading: None,
                note: Some(UnloadingNote::NoRcs),
                checks: Vec::new(),
            });
        };
        legs.push(leg);
        checks.extend(check);
    }
    let sum = |f: fn(&DvUnloadingLeg) -> Option<f64>| -> f64 {
        legs.iter().filter(|l| l.counted).filter_map(f).sum()
    };
    if !legs.iter().any(|l| l.counted) {
        let note = if checks.is_empty() {
            UnloadingNote::NoMissionDuration
        } else {
            UnloadingNote::NotUnloadable
        };
        return Ok(Contribution {
            unloading: None,
            note: Some(note),
            checks,
        });
    }
    let total = DvUnloading {
        covered_duration: Qty::from_raw(sum(|l| l.duration.map(|d| d.value()))),
        dumped_momentum: Qty::from_raw(sum(|l| l.dumped_momentum.map(|v| v.value()))),
        propellant: Qty::from_raw(sum(|l| l.propellant.map(|v| v.value()))),
        delta_v: Qty::from_raw(sum(|l| l.delta_v.map(|v| v.value()))),
        legs,
    };
    Ok(Contribution {
        unloading: Some(total),
        note: None,
        checks,
    })
}

/// 求められなかったアンロードの推薬。
pub(super) struct UnloadingGap {
    reason: UncountedReason,
    /// 求められなかった区間（どの区間か分からないときは、名指すスラスタをすべて持つ 1 つ）
    legs: Vec<UnsolvedLeg>,
}

impl UnloadingGap {
    /// 搭載量を書いたタンク（`written`）か、書いていないタンクの分（そのタンクを名指すスラスタが無ければ `None`）。
    /// スラスタもフェーズも、そのタンクに関わるものだけにする。
    pub(super) fn uncounted(
        &self,
        input: &PropulsionInput,
        written: bool,
    ) -> Option<UncountedUnloading> {
        let is_written = |id: &str| input.tanks.iter().any(|t| t.id == id && t.loaded.is_some());
        let mut thrusters = BTreeSet::new();
        let mut tanks = BTreeSet::new();
        let mut uncounted_phases = Vec::new();
        for leg in &self.legs {
            let named = leg.thrusters.iter().filter_map(|id| {
                let tank = input.thruster_tanks.get(id)?;
                (is_written(tank) == written).then(|| (id.clone(), tank.clone()))
            });
            let named: Vec<_> = named.collect();
            if !named.is_empty() {
                uncounted_phases.extend(leg.phase.clone());
            }
            for (thruster, tank) in named {
                thrusters.insert(thruster);
                tanks.insert(tank);
            }
        }
        (!tanks.is_empty()).then(|| UncountedUnloading {
            thrusters: thrusters.into_iter().collect(),
            tanks: tanks.into_iter().collect(),
            reason: self.reason,
            uncounted_phases,
        })
    }
}

impl PropulsionInput {
    /// 推薬の解析（`propulsion.propellant`）を計算できないときに、搭載量を書いていないタンクに数えられなかったアンロードの推薬
    /// （タンクを名指す RCS をすべて対象にする）。推薬の解析によらずアンロードの推薬が 0 と分かれば（どの区間でも RCS を使わないなど）`None`。
    pub fn uncounted_without_propellant(&self) -> Option<UncountedUnloading> {
        let written = |id: &str| self.tanks.iter().any(|t| t.id == id && t.loaded.is_some());
        let users = self.rcs_tank_users();
        let drawing = users.iter().filter(|id| {
            let tank = self.thruster_tanks.get(**id);
            tank.is_some_and(|tank| !written(tank))
        });
        let drawing = drawing.map(|id| (*id).to_owned()).collect();
        if unloading_is_zero(self.unloading.as_ref(), self.unloading_note, &drawing) {
            return None;
        }
        let gap = UnloadingGap {
            reason: UncountedReason::PropellantNotComputed,
            legs: vec![UnsolvedLeg {
                phase: None,
                thrusters: users.into_iter().map(str::to_owned).collect(),
            }],
        };
        gap.uncounted(self, false)
    }
}

/// RCS のスラスタ `thrusters` がアンロードに使う推薬が 0 と分かるか（どの区間でも使わない・使う区間の期間が 0）。
/// 推薬の解析（マヌーバなど）の入力は要らない。求められなければ 0 とは言えない（`false`）。
pub fn unloading_is_zero(
    unloading: Option<&UnloadingInput>,
    note: Option<UnloadingNote>,
    thrusters: &BTreeSet<String>,
) -> bool {
    let Some(u) = unloading else {
        return matches!(note, Some(UnloadingNote::NoRcs));
    };
    // どの区間にも期間が無い: 使うなら 0 ではなく分からない
    if u.legs.iter().all(|l| l.duration.is_none()) {
        let rcs = u.legs.iter().filter_map(|l| l.rw_unloading.rcs.as_ref());
        return !rcs
            .flat_map(|r| &r.thrusters)
            .any(|t| thrusters.contains(&t.id));
    }
    // どのタンクから取るかは 0 かどうかによらないので、スラスタごとに求める
    let each = thrusters
        .iter()
        .map(|id| (id.clone(), id.clone()))
        .collect();
    propellant_by_tank(u, &each)
        .is_ok_and(|p| p.unsolved.is_empty() && p.by_tank.values().all(|kg| *kg == 0.0))
}

/// RCS が名指したタンクごとのアンロードの推薬 [kg] と、求められなかったこと。
pub(super) fn by_tank(
    input: &PropulsionInput,
) -> Result<(BTreeMap<String, f64>, Option<UnloadingGap>), AnalysisError> {
    if input.thruster_tanks.is_empty() {
        return Ok((BTreeMap::new(), None));
    }
    let Some(u) = &input.unloading else {
        let reason = match input.unloading_note {
            // どの区間でも RCS を使わない: 求められないのではなく 0
            Some(UnloadingNote::NoRcs) => return Ok((BTreeMap::new(), None)),
            Some(UnloadingNote::NoMissionDuration) => UncountedReason::NoDuration,
            Some(UnloadingNote::NotUnloadable) => UncountedReason::NotUnloadable,
            Some(UnloadingNote::UnloadingInputsMissing) | None => UncountedReason::InputsMissing,
        };
        let users = input.rcs_tank_users();
        let legs = vec![UnsolvedLeg {
            phase: None,
            thrusters: users.into_iter().map(str::to_owned).collect(),
        }];
        return Ok((BTreeMap::new(), Some(UnloadingGap { reason, legs })));
    };
    // どの区間にも期間が無い: 区間の推薬は 0 ではなく分からない（一部の区間だけに無ければ、その区間の寄与は 0）
    if u.legs.iter().all(|l| l.duration.is_none()) {
        let rcs = u.legs.iter().filter_map(|l| l.rw_unloading.rcs.as_ref());
        let named: BTreeSet<_> = rcs
            .flat_map(|r| &r.thrusters)
            .filter(|t| input.thruster_tanks.contains_key(&t.id))
            .map(|t| t.id.clone())
            .collect();
        let legs = vec![UnsolvedLeg {
            phase: None,
            thrusters: named.into_iter().collect(),
        }];
        let reason = UncountedReason::NoDuration;
        return Ok((BTreeMap::new(), Some(UnloadingGap { reason, legs })));
    }
    let found = propellant_by_tank(u, &input.thruster_tanks)?;
    let gap = UnloadingGap {
        reason: UncountedReason::NotUnloadable,
        legs: found.unsolved,
    };
    Ok((found.by_tank, Some(gap)))
}
