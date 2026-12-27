//! 推薬の質量とタンク（`propulsion.propellant`）。
//!
//! - マヌーバの ΔV にマージンを掛けた設計値で、質量を減らしながら順に推薬を求める（`sequence`）。タンクに搭載量を書いてなければ、初期質量（ウェット）は
//!   最後に「乾燥質量 + 残る推薬」が残る質量。残る推薬は使う推薬 × 残る割合（既定 [`super::DEFAULT_RESIDUAL_FRACTION`]）。
//! - タンクに搭載量（`propellant_mass`）を書いてあれば、列は乾燥質量 + 書いた搭載量から始まり（[`super::load`]）、各マヌーバがタンクから推薬を引いて
//!   残りが減る（[`super::tank_use`]）。使った量・残る量・残留・使える余り・足りないマヌーバを出す（[`super::load_checks`]）。
//! - 推薬の名前（スラスタとタンクの `propellant`）ごとにまとめ（[`super::tank_group`]）、積む推薬の容積 `m / ρ` をタンクの容積と比べる
//!   （比の余裕 `ratio_margin`、警告の幅 [`super::input::TANK_MARGIN_WARNING`]）。
//! - RCS のスラスタがタンクを名指す場合は、そのアンロードの推薬をタンクと推薬の種類ごとの必要量に含める。
//!   求められなければ `uncounted_unloading` に残し、そのタンクの判定を適合にしない（[`crate::budget::UncountedUnloading`]）。

use super::input::{DvCategory, PropulsionInput, UnloadingNote};
use super::load::{LoadBasis, basis};
use super::load_checks;
use super::sequence::{Options, Sequence, run};
use super::tank_group::{self, PropellantGroup};
use super::tank_load::{self, PropellantTankRow};
use super::tank_use::{self, ManeuverDraw};
use super::unloading;
use crate::budget::{UncountedReason, UncountedUnloading};
use crate::spec::{Analysis, AnalysisArea, AnalysisError, AnalysisKind, Check, System, Verdict};
use sat_units::typed::{Fraction, Mass, Qty};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// `propulsion.propellant` の出力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PropellantOutput {
    pub dry_mass: Qty<Mass>,
    /// マージンを見込まない推薬（`propulsion.maneuvers` の合計）
    pub nominal_propellant: Qty<Mass>,
    /// マージン込みで使う推薬
    pub usable_propellant: Qty<Mass>,
    /// 残る推薬のうち使えない分（残留。残る割合 × 使う推薬。必要な量を積むなら、列の終わりに残る推薬と同じ）
    pub residual_propellant: Qty<Mass>,
    /// 積む推薬。搭載量を書いてあれば、書いた搭載量の合計。書いてなければ必要な量（使う分 + 残る分。RCS のスラスタがタンクを名指していれば、そのアンロードの推薬の積む分も含む）
    pub loaded_propellant: Qty<Mass>,
    /// RCS でのアンロードに積む推薬（使う分 + 残る分）のうち、RCS のスラスタが名指したタンクに入れた分
    /// （どのスラスタもタンクを名指さなければ 0。`usable_propellant`・`residual_propellant` はマヌーバの分だけ）
    pub unloading_propellant: Qty<Mass>,
    /// ウェット質量（乾燥質量 + 積む推薬。必要な量を積むときは、アンロードの推薬はマヌーバの列の質量には入れず、あとから足す。
    /// 書いた搭載量はアンロードの推薬を含めた合計で、列はその質量から始まる）
    pub wet_mass: Qty<Mass>,
    /// `loaded_propellant` が書いた搭載量か、必要な量か
    pub load_basis: LoadBasis,
    /// 列のあと（アンロードの推薬を引いたあと）にタンクに残る推薬の合計
    pub remaining_propellant: Qty<Mass>,
    /// 残る推薬のうち使える余りの合計（必要な量を積むなら 0。負ならタンクの合計で足りない）
    pub usable_surplus: Qty<Mass>,
    pub dv_margin: Fraction,
    pub residual_fraction: Fraction,
    pub groups: Vec<PropellantGroup>,
    /// タンクごとの内訳（入力のタンクの順。合計は `groups` と同じ積む量）
    pub tanks: Vec<PropellantTankRow>,
    /// マヌーバごとの推薬の引き方（設計の列。実行の順）
    pub maneuver_draws: Vec<ManeuverDraw>,
    /// スラスタが無く推薬を求められないマヌーバ
    pub maneuvers_without_thruster: Vec<String>,
    /// 数えられなかった RCS でのアンロードの推薬（無ければ書かない）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub uncounted_unloading: Option<UncountedUnloading>,
    /// そのうち、積む推薬（`loaded_propellant`・`wet_mass`）に足りない分: 搭載量を書いていないタンクの分（無ければ書かない）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub uncounted_load: Option<UncountedUnloading>,
    pub checks: Vec<Check>,
}

/// 推薬の質量（ウェット・ドライ）とタンクの容積の余裕。
pub struct Propellant;

/// 区分ごとに、スラスタが使う推薬（[`Propellant::run_for_category`]）。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ThrusterPropellant {
    /// スラスタの ID
    pub thruster: String,
    /// そのスラスタのマヌーバが使う推薬（マージン込み）
    pub propellant: Qty<Mass>,
}

impl Propellant {
    /// [`Analysis::run`] と同じ出力に加えて、指定した区分のマヌーバがスラスタごとに使う推薬 [kg]
    /// （マージン込み。出力の `usable_propellant` と同じ設計値の列から取る。スラスタを名指すマヌーバだけ。
    /// 同じスラスタは 1 つにまとめ、並びは入力のスラスタの順）。
    pub(crate) fn run_for_category(
        input: &PropulsionInput,
        category: DvCategory,
    ) -> Result<(PropellantOutput, Vec<ThrusterPropellant>), AnalysisError> {
        evaluate(input, Some(category))
    }
}

impl Analysis for Propellant {
    const ID: &'static str = "propulsion.propellant";
    const TITLE: &'static str = "推薬とタンク";
    const TITLE_EN: &'static str = "Propellant and tanks";
    const AREA: AnalysisArea = AnalysisArea::System(System::Propulsion);
    const KIND: AnalysisKind = AnalysisKind::Steady;
    const DESCRIPTION: &'static str = "ロケット方程式をマヌーバの順に質量を減らしながら当て、マージン込みの推薬・ウェット質量とタンクの容積の余裕を出す";
    const DESCRIPTION_EN: &'static str = "Applies the rocket equation maneuver by maneuver with decreasing mass: propellant with margin, wet mass and tank volume margin";

    type Input = PropulsionInput;
    type Output = PropellantOutput;

    fn run(input: &Self::Input) -> Result<Self::Output, AnalysisError> {
        evaluate(input, None).map(|(out, _)| out)
    }
}

/// 区分 `category` のマヌーバがスラスタごとに使う推薬 [kg]（スラスタを名指すマヌーバだけ）。
fn used_by_thruster(
    input: &PropulsionInput,
    seq: &Sequence<'_>,
    category: DvCategory,
) -> Vec<ThrusterPropellant> {
    input
        .thrusters
        .iter()
        .filter_map(|t| {
            let legs: Vec<_> = seq
                .legs
                .iter()
                .filter(|l| {
                    l.maneuver.category == category && l.thruster.is_some_and(|x| x.id == t.id)
                })
                .collect();
            let kg = legs.iter().filter_map(|l| l.propellant_kg).sum();
            (!legs.is_empty()).then(|| ThrusterPropellant {
                thruster: t.id.clone(),
                propellant: Qty::from_raw(kg),
            })
        })
        .collect()
}

/// RCS が名指したタンクごとのアンロードの推薬 [kg] と、求められなかったこと。
fn unloading_by_tank(
    input: &PropulsionInput,
) -> Result<(BTreeMap<String, f64>, Option<UncountedUnloading>), AnalysisError> {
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
        return Ok((
            BTreeMap::new(),
            uncounted(input, reason, input.rcs_tank_users(), Vec::new()),
        ));
    };
    let found = unloading::propellant_by_tank(u, &input.thruster_tanks)?;
    let gap = (!found.unsolved.is_empty())
        .then(|| {
            let thrusters: BTreeSet<&str> = found
                .unsolved
                .iter()
                .flat_map(|l| l.thrusters.iter().map(String::as_str))
                .collect();
            let phases = found
                .unsolved
                .iter()
                .filter_map(|l| l.phase.clone())
                .collect();
            let reason = UncountedReason::NotUnloadable;
            uncounted(input, reason, thrusters.into_iter().collect(), phases)
        })
        .flatten();
    Ok((found.by_tank, gap))
}

/// 数えられなかったアンロードの推薬（求められなかった RCS `rcs` がタンクを名指していなければ `None`）。
fn uncounted(
    input: &PropulsionInput,
    reason: UncountedReason,
    rcs: Vec<&str>,
    phases: Vec<String>,
) -> Option<UncountedUnloading> {
    let tanks: BTreeSet<&String> = rcs
        .iter()
        .filter_map(|id| input.thruster_tanks.get(*id))
        .collect();
    (!tanks.is_empty()).then(|| UncountedUnloading {
        thrusters: rcs.iter().map(|id| (*id).to_owned()).collect(),
        tanks: tanks.into_iter().cloned().collect(),
        reason,
        uncounted_phases: phases,
    })
}

/// 数えられなかったアンロードの推薬 `all` のうち、積む推薬に足りない分（搭載量を書いていないタンクの分。書いたタンクは、書いた量に含まれる）。
fn uncounted_load(
    input: &PropulsionInput,
    all: Option<&UncountedUnloading>,
) -> Option<UncountedUnloading> {
    let all = all?;
    let unwritten = |id: &str| {
        let tank = input.thruster_tanks.get(id);
        input
            .tanks
            .iter()
            .any(|t| Some(&t.id) == tank && t.loaded.is_none())
    };
    let rcs = all.thrusters.iter().map(String::as_str);
    uncounted(
        input,
        all.reason,
        rcs.filter(|id| unwritten(id)).collect(),
        all.uncounted_phases.clone(),
    )
}

/// アンロードの推薬がタンクに入っていないことの警告。RCS がどの区間でも噴射しない（`NoRcs`）ときも、名指したタンクに何も入らないことを知らせる。
fn unloading_checks(
    input: &PropulsionInput,
    uncounted: Option<&UncountedUnloading>,
    load: Option<&UncountedUnloading>,
) -> Vec<Check> {
    let messages = match uncounted {
        Some(u) => u.messages(load),
        None if input.unloading.is_none() && !input.rcs_tank_users().is_empty() => vec![format!(
            "RCS thrusters ({}) name a tank, but no phase unloads with them, so the tank holds no unloading propellant",
            input.rcs_tank_users().join(", ")
        )],
        None => Vec::new(),
    };
    messages
        .into_iter()
        .map(|message| {
            Check::new(
                "unloading_tank",
                "Unloading propellant tank",
                Verdict::Warning,
                message,
            )
        })
        .collect()
}

/// アンロードの推薬が入っていないタンク `short` と、その組の容積の判定を適合にしない（積む量が実際より小さい。
/// 搭載量を書いたタンクの容積の判定はアンロードの推薬によらないので、`short` に入れない）。
fn hold_volumes(tanks: &mut [PropellantTankRow], groups: &mut [PropellantGroup], short: &[String]) {
    let hold = |checks: &mut Vec<Check>| {
        *checks = std::mem::take(checks)
            .into_iter()
            .map(UncountedUnloading::hold_check)
            .collect();
    };
    for t in tanks.iter_mut().filter(|t| short.contains(&t.id)) {
        hold(&mut t.checks);
    }
    for g in groups {
        if g.tanks.iter().any(|id| short.contains(id)) {
            hold(&mut g.checks);
        }
    }
}

/// スラスタの無いマヌーバの警告。
fn thruster_checks(without: &[String]) -> Option<Check> {
    (!without.is_empty()).then(|| {
        Check::new(
            "thruster",
            "Maneuver thrusters",
            Verdict::Warning,
            format!(
                "Propellant is not computed for maneuvers without a thruster ({})",
                without.join(", ")
            ),
        )
    })
}

/// スラスタがタンクを名指すのに、どのスラスタにも指されていないタンクの警告。
fn tank_unused_checks(tanks: &[PropellantTankRow]) -> Vec<Check> {
    if !tanks.iter().any(|t| t.named) {
        return Vec::new();
    }
    tanks
        .iter()
        .filter(|t| t.thrusters.is_empty())
        .map(|t| {
            Check::new(
                "tank_unused",
                "Tank without thrusters",
                Verdict::Warning,
                format!(
                    "No thruster draws from tank {}, while other tanks are named by thrusters",
                    t.id
                ),
            )
        })
        .collect()
}

/// 推薬の解析の本体。`category` があれば、その区分のマヌーバがスラスタごとに使う推薬も返す。
fn evaluate(
    input: &PropulsionInput,
    category: Option<DvCategory>,
) -> Result<(PropellantOutput, Vec<ThrusterPropellant>), AnalysisError> {
    let opts = Options::design(input)?;
    let nominal = super::maneuvers::nominal(input)?;
    let seq = run(input, opts)?;
    let basis = basis(input);
    let usable = seq.used_propellant_kg();
    let residual = match basis {
        LoadBasis::Required => seq.residual_kg(),
        LoadBasis::Written => opts.residual_fraction * usable,
    };
    let (unloading_kg, uncounted_unloading) = unloading_by_tank(input)?;
    let draws = tank_load::draws(input, &seq, opts.residual_fraction)?;
    let needs = tank_load::needs(input, &draws, opts.residual_fraction, &unloading_kg);
    // 搭載量が必要な量のとき、残る量は積む量の「残る / 積む」の比（マヌーバの分: 残る / 積む。アンロードの分も同じ割合で残る）
    let maneuver_loaded = usable + residual;
    let eol_ratio = if maneuver_loaded > 0.0 {
        residual / maneuver_loaded
    } else {
        0.0
    };
    let loads: Vec<f64> = needs.iter().map(|n| n.loaded).collect();
    let account = tank_use::account(
        input,
        &seq,
        &loads,
        &unloading_kg,
        (basis, opts.residual_fraction, eol_ratio),
    );
    let mut tanks = tank_load::rows(input, &draws, &needs, &account.tanks);
    let unloading_loaded = tanks
        .iter()
        .fold(0.0, |a, t| a + t.unloading_propellant.value());
    let loaded_total: f64 = loads.iter().sum();
    let without: Vec<String> = seq
        .legs
        .iter()
        .filter(|l| l.thruster.is_none())
        .map(|l| l.maneuver.id.clone())
        .collect();
    let short: &[String] = uncounted_unloading
        .as_ref()
        .map_or(&[], |u| u.tanks.as_slice());
    let uncounted_load = uncounted_load(input, uncounted_unloading.as_ref());
    let mut checks = unloading_checks(input, uncounted_unloading.as_ref(), uncounted_load.as_ref());
    checks.extend(load_checks::checks(
        input,
        basis,
        opts.residual_fraction,
        (&needs, &account.tanks),
        short,
    ));
    checks.extend(thruster_checks(&without));
    checks.extend(tank_unused_checks(&tanks));
    let by_category = category.map_or_else(Vec::new, |c| used_by_thruster(input, &seq, c));
    let (loaded, wet) = match basis {
        LoadBasis::Required => (
            usable + residual + unloading_loaded,
            seq.initial_mass_kg + unloading_loaded,
        ),
        LoadBasis::Written => (loaded_total, seq.initial_mass_kg),
    };
    let mut groups = tank_group::groups(&tank_group::Context {
        input,
        seq: &seq,
        draws: &draws,
        rows: &tanks,
        needs: &needs,
        account: &account.tanks,
        basis,
    });
    if let Some(u) = &uncounted_load {
        hold_volumes(&mut tanks, &mut groups, &u.tanks);
    }
    let out = PropellantOutput {
        dry_mass: input.dry_mass,
        nominal_propellant: Qty::from_raw(nominal.used_propellant_kg()),
        usable_propellant: Qty::from_raw(usable),
        residual_propellant: Qty::from_raw(residual),
        loaded_propellant: Qty::from_raw(loaded),
        unloading_propellant: Qty::from_raw(unloading_loaded),
        wet_mass: Qty::from_raw(wet),
        load_basis: basis,
        remaining_propellant: Qty::from_raw(account.tanks.iter().map(|a| a.remaining).sum()),
        usable_surplus: Qty::from_raw(account.tanks.iter().map(|a| a.surplus).sum()),
        dv_margin: Fraction::new(opts.dv_scale - 1.0),
        residual_fraction: Fraction::new(opts.residual_fraction),
        groups,
        tanks,
        maneuver_draws: account.draws,
        maneuvers_without_thruster: without,
        uncounted_unloading,
        uncounted_load,
        checks,
    };
    Ok((out, by_category))
}
