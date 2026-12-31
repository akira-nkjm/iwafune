//! 推薬を積んだとき（寿命初期）と使ったあと（寿命末期）の質量と重心（`propulsion.mass_properties`）。
//!
//! - 乾燥の部品（タンクの部品の質量を含む）は `structure.mass_properties` と同じ項目。質量特性の計算は
//!   [`crate::structure::mass_properties`]（質量特性はそこだけ）に任せ、ここは推薬の点質量を足すだけ。
//! - 寿命初期の推薬は `propulsion.propellant` のタンクごとの積む量（`tanks`。搭載量を書いたタンクはその量。書いてなければ、スラスタが名指したタンクは
//!   その分、名指さなければ同じ推薬のタンクへ容積の比で分けた量。RCS が名指したタンクにはアンロードの推薬も入る）で、タンクの部品の重心に点質量として置く
//!   （液面・ブラダの形は扱わない）。
//! - 寿命末期はタンクごとの残る推薬（`tanks[].remaining`。書いた搭載量なら搭載量 − 使った量、書いてなければ残る割合の分）を同じタンクに置く。
//! - タンクの部品が質量特性の項目に無ければ、乾燥の重心に置いて警告する。

use super::input::PropulsionInput;
use super::propellant::Propellant;
use crate::budget::UncountedUnloading;
use crate::spec::{Analysis, AnalysisArea, AnalysisError, AnalysisKind, Check, System, Verdict};
use crate::structure::{
    MassPropertiesCombination, MassPropertiesInput, MassPropertiesItem, MassPropertiesJointSweep,
    MassPropertiesSummary, combination_check, joint_combination, joint_sweeps, mass_properties,
    sweep_checks,
};
use sat_astro::math::Vec3;
use sat_units::typed::{Length, Mass, Qty};
use serde::{Deserialize, Serialize};

/// 質量特性の入力（乾燥の部品）と推進系の入力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PropellantMassInput {
    pub structure: MassPropertiesInput,
    pub propulsion: PropulsionInput,
}

/// タンク 1 つの推薬。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TankLoad {
    pub id: String,
    /// 寿命初期（積む推薬）
    pub bol: Qty<Mass>,
    /// 寿命末期（残る推薬）
    pub eol: Qty<Mass>,
    /// 推薬を置いた位置（タンクの部品の重心。機体座標系）[m]
    pub position: Vec3,
}

/// `propulsion.mass_properties` の出力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PropellantMassOutput {
    /// 乾燥（推薬なし）
    pub dry: MassPropertiesSummary,
    /// 寿命初期（積む推薬を入れた）
    pub bol: MassPropertiesSummary,
    /// 寿命末期（残る推薬だけ）
    pub eol: MassPropertiesSummary,
    pub tanks: Vec<TankLoad>,
    /// 寿命初期から末期への重心の移動の大きさ
    pub com_shift: Qty<Length>,
    pub checks: Vec<Check>,
    /// 関節の可動範囲にわたる質量特性の範囲（乾燥・寿命初期・寿命末期のそれぞれ。計算は `structure` の走査と同じ。
    /// タンクの推薬は、タンクの部品を動かす関節に一緒に動く）。関節が無ければ出力に出さない
    #[serde(default, skip_serializing_if = "PropellantJointSweeps::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<PropellantJointSweeps>"))]
    pub joint_sweeps: PropellantJointSweeps,
}

/// 3 つの状態の関節の走査。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PropellantJointSweeps {
    pub dry: Vec<MassPropertiesJointSweep>,
    pub bol: Vec<MassPropertiesJointSweep>,
    pub eol: Vec<MassPropertiesJointSweep>,
    /// 複数の関節を同時に動かしたときの範囲（質量を動かす関節が 2 つ以上のときだけ）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub dry_combination: Option<MassPropertiesCombination>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub bol_combination: Option<MassPropertiesCombination>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub eol_combination: Option<MassPropertiesCombination>,
}

impl PropellantJointSweeps {
    fn is_empty(&self) -> bool {
        self.dry.is_empty() && self.bol.is_empty() && self.eol.is_empty()
    }
}

/// 寿命初期と末期の質量と重心。
pub struct PropellantMassProperties;

/// 推薬の点質量の項目（員数 1、外形なし）。
/// `moved_by` はタンクの部品を動かす関節（推薬はタンクと一緒に動く）。
pub fn propellant_point(
    id: &str,
    mass: Qty<Mass>,
    position: Vec3,
    moved_by: &[String],
) -> MassPropertiesItem {
    MassPropertiesItem {
        id: format!("{id}:propellant"),
        mass,
        count: 1,
        position,
        size: None,
        orientation: None,
        inertia: None,
        shape: Default::default(),
        moved_by: moved_by.to_vec(),
    }
}

impl Analysis for PropellantMassProperties {
    const ID: &'static str = "propulsion.mass_properties";
    const USES: &'static [&'static str] = &[crate::propulsion::Propellant::ID];
    const TITLE: &'static str = "推薬による質量特性の変化";
    const TITLE_EN: &'static str = "Mass properties with propellant";
    const AREA: AnalysisArea = AnalysisArea::System(System::Propulsion);
    const KIND: AnalysisKind = AnalysisKind::Steady;
    const DESCRIPTION: &'static str = "推薬を積んだとき（寿命初期）と使ったあと（寿命末期）の質量・重心・慣性（推薬はタンクの重心の点質量）";
    const DESCRIPTION_EN: &'static str = "Mass, center of mass and inertia with propellant loaded (beginning of life) and used (end of life); propellant as point masses at the tanks";

    type Input = PropellantMassInput;
    type Output = PropellantMassOutput;

    fn run(input: &Self::Input) -> Result<Self::Output, AnalysisError> {
        let items = &input.structure.items;
        let dry = mass_properties(items)?;
        let prop = Propellant::run(&input.propulsion)?;
        let load = prop.uncounted_load.iter().map(UncountedUnloading::check);
        let used = prop
            .uncounted_use
            .iter()
            .map(UncountedUnloading::written_check);
        let mut checks: Vec<Check> = load.chain(used).collect();
        let tanks: Vec<TankLoad> = prop
            .tanks
            .iter()
            .map(|row| (row.id.clone(), row.loaded.value(), row.remaining_propellant.value()))
            .map(|(id, bol, eol)| {
                let position = items.iter().find(|it| it.id == id).map_or_else(
                    || {
                        checks.push(Check::new(
                            "tank_position",
                            "Tank position",
                            Verdict::Warning,
                            format!("Tank {id} part is not in the mass properties, so the propellant was placed at the dry centre of mass"),
                        ));
                        dry.center_of_mass
                    },
                    |it| it.position,
                );
                TankLoad { bol: Qty::from_raw(bol), eol: Qty::from_raw(eol), position, id }
            })
            .collect();
        let with = |pick: fn(&TankLoad) -> f64| -> Result<_, AnalysisError> {
            let mut all = items.clone();
            all.extend(tanks.iter().filter(|t| pick(t) > 0.0).map(|t| {
                let moved_by = items
                    .iter()
                    .find(|it| it.id == t.id)
                    .map_or(&[][..], |it| it.moved_by.as_slice());
                propellant_point(&t.id, Qty::from_raw(pick(t)), t.position, moved_by)
            }));
            Ok((mass_properties(&all)?, all))
        };
        let (bol, bol_items) = with(|t| t.bol.value())?;
        let (eol, eol_items) = with(|t| t.eol.value())?;
        let joints = &input.structure.joints;
        let sweeps = PropellantJointSweeps {
            dry: joint_sweeps(items, joints)?,
            bol: joint_sweeps(&bol_items, joints)?,
            eol: joint_sweeps(&eol_items, joints)?,
            dry_combination: joint_combination(items, joints)?,
            bol_combination: joint_combination(&bol_items, joints)?,
            eol_combination: joint_combination(&eol_items, joints)?,
        };
        for (state, alone, combined) in [
            ("dry", &sweeps.dry, &sweeps.dry_combination),
            ("bol", &sweeps.bol, &sweeps.bol_combination),
            ("eol", &sweeps.eol, &sweeps.eol_combination),
        ] {
            checks.extend(sweep_checks(alone, Some(state)));
            checks.extend(combined.iter().map(|c| combination_check(c, Some(state))));
        }
        let com_shift = Qty::from_raw((bol.center_of_mass - eol.center_of_mass).norm());
        Ok(PropellantMassOutput {
            dry,
            bol,
            eol,
            tanks,
            com_shift,
            checks,
            joint_sweeps: sweeps,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::propulsion::tests::{input, raise};

    fn item(id: &str, mass: f64, z: f64) -> MassPropertiesItem {
        MassPropertiesItem {
            id: id.to_owned(),
            mass: Qty::from_raw(mass),
            count: 1,
            position: Vec3::new(0.0, 0.0, z),
            size: None,
            orientation: None,
            inertia: None,
            shape: Default::default(),
            moved_by: Vec::new(),
        }
    }

    /// 乾燥 9 kg が原点・タンク 1 kg が z = 0.1 m、推薬 p をタンクに置く: 重心 z = 0.1 (1 + p) / (10 + p)（手計算）。
    #[test]
    fn bol_and_eol_center_of_mass_by_hand() {
        let structure = MassPropertiesInput {
            items: vec![item("BUS", 9.0, 0.0), item("TANK", 1.0, 0.1)],
            max_mass: None,
            com_box: None,
            joints: Vec::new(),
        };
        let propulsion = input(vec![raise()]);
        let out = PropellantMassProperties::run(&PropellantMassInput {
            structure,
            propulsion,
        })
        .unwrap();
        let p = out.tanks[0].bol.value();
        assert!(p > 0.0);
        assert!((out.bol.total_mass.value() - (10.0 + p)).abs() < 1e-12);
        assert!((out.bol.center_of_mass.z - 0.1 * (1.0 + p) / (10.0 + p)).abs() < 1e-12);
        // 残る推薬は積む量の 3 % / 103 %（既定の残る割合）
        let r = out.tanks[0].eol.value();
        assert!((r / p - 0.03 / 1.03).abs() < 1e-9, "{}", r / p);
        assert!((out.eol.center_of_mass.z - 0.1 * (1.0 + r) / (10.0 + r)).abs() < 1e-12);
        assert!(
            (out.com_shift.value() - (out.bol.center_of_mass.z - out.eol.center_of_mass.z)).abs()
                < 1e-12
        );
        assert!(out.checks.is_empty());
    }

    /// 書いた搭載量 0.8 kg: 寿命初期の推薬は 0.8 kg、寿命末期は残り（0.8 − 使った量）を同じタンクの点質量として置く。
    #[test]
    fn a_written_load_gives_the_bol_load_and_the_remaining_at_eol() {
        let structure = MassPropertiesInput {
            items: vec![item("BUS", 9.0, 0.0), item("TANK", 1.0, 0.1)],
            max_mass: None,
            com_box: None,
            joints: Vec::new(),
        };
        let mut propulsion = input(vec![raise()]);
        propulsion.tanks[0].loaded = Some(Qty::from_raw(0.8));
        let used = Propellant::run(&propulsion)
            .unwrap()
            .usable_propellant
            .value();
        let out = PropellantMassProperties::run(&PropellantMassInput {
            structure,
            propulsion,
        })
        .unwrap();
        assert!((out.tanks[0].bol.value() - 0.8).abs() < 1e-12);
        assert!((out.tanks[0].eol.value() - (0.8 - used)).abs() < 1e-12);
        assert!((out.bol.total_mass.value() - 10.8).abs() < 1e-12);
        assert!((out.eol.total_mass.value() - (10.8 - used)).abs() < 1e-12);
    }
}
