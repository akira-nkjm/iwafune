//! 推薬の質量とタンク（`propulsion.propellant`）。
//!
//! - マヌーバの ΔV にマージンを掛けた設計値で、質量を減らしながら順に推薬を求める（`sequence`）。タンクに搭載量を書いてなければ、初期質量（ウェット）は
//!   最後に「乾燥質量 + 残る推薬」が残る質量。残る推薬は使う推薬 × 残る割合（既定 [`super::DEFAULT_RESIDUAL_FRACTION`]）。
//! - タンクに搭載量（`propellant_mass`）を書いてあれば、列は乾燥質量 + 書いた搭載量から始まり（[`super::load`]）、各マヌーバがタンクから推薬を引いて
//!   残りが減る（[`super::tank_use`]）。使った量・残る量・残留・使える余り・足りないマヌーバを出す（[`super::load_checks`]）。
//! - 推薬の名前（スラスタとタンクの `propellant`）ごとにまとめ（[`super::tank_group`]）、積む推薬の容積 `m / ρ` をタンクの容積と比べる
//!   （比の余裕 `ratio_margin`、警告の幅 [`super::input::TANK_MARGIN_WARNING`]）。
//! - RCS のスラスタがタンクを名指す場合は、そのアンロードの推薬をタンクと推薬の種類ごとの必要量に含める。

use super::input::{DvCategory, PropulsionInput};
use super::load::{LoadBasis, basis};
use super::load_checks;
use super::sequence::{Options, Sequence, run};
use super::tank_group::{self, PropellantGroup};
use super::tank_load::{self, PropellantTankRow};
use super::tank_use::{self, ManeuverDraw};
use super::unloading;
use crate::spec::{Analysis, AnalysisArea, AnalysisError, AnalysisKind, Check, System, Verdict};
use sat_units::typed::{Fraction, Mass, Qty};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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

/// RCS が名指したタンクごとのアンロードの推薬 [kg] と、足せないときの警告。RCS のスラスタ（マヌーバのスラスタに数えない部品）が
/// タンクを名指していて、アンロードの入力が無ければ、その推薬はどのタンクにも入らないと警告する。
fn unloading_by_tank(
    input: &PropulsionInput,
) -> Result<(BTreeMap<String, f64>, Vec<Check>), AnalysisError> {
    if input.thruster_tanks.is_empty() {
        return Ok((BTreeMap::new(), Vec::new()));
    }
    if let Some(u) = &input.unloading {
        return Ok((
            unloading::propellant_by_tank(u, &input.thruster_tanks)?,
            Vec::new(),
        ));
    }
    let rcs: Vec<&str> = input
        .thruster_tanks
        .keys()
        .filter(|id| !input.thrusters.iter().any(|t| &&t.id == id))
        .map(String::as_str)
        .collect();
    let checks = (!rcs.is_empty())
        .then(|| {
            Check::new(
                "unloading_tank",
                "Unloading propellant tank",
                Verdict::Warning,
                format!(
                    "RCS thrusters ({}) name a tank, but the unloading propellant is not available, so it is not counted in the tank",
                    rcs.join(", ")
                ),
            )
        })
        .into_iter()
        .collect();
    Ok((BTreeMap::new(), checks))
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
    let (unloading_kg, unloading_checks) = unloading_by_tank(input)?;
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
    let tanks = tank_load::rows(input, &draws, &needs, &account.tanks);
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
    let mut checks = unloading_checks;
    checks.extend(load_checks::checks(
        input,
        basis,
        opts.residual_fraction,
        (&needs, &account.tanks),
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
    let groups = tank_group::groups(&tank_group::Context {
        input,
        seq: &seq,
        draws: &draws,
        rows: &tanks,
        needs: &needs,
        account: &account.tanks,
        basis,
    });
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
        checks,
    };
    Ok((out, by_category))
}
