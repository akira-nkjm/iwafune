//! 要素で書いた軌道の数値伝播に、機体の値（質量・面積・係数）から抗力と太陽輻射圧を足す（**どの力を入れ、どれを外すかはここだけ**）。
//! 重力と第三体は機体の値が要らないので [`ForceConfig::element_orbit_defaults`] のまま。ここは値の有無で力を足すか外すかを決め、
//! 外した力はその理由と一緒に返す（呼ぶ側が結果の注意と `fune check` で伝える。黙って外さない）。
//! 面積質量比の式は `area / mass`、抗力・太陽輻射圧の加速度の式は [`super::acceleration_breakdown_about`] にある（ここは持たない）。

use super::{DragParams, ForceConfig, ForceTerm, SrpParams};
use crate::AstroError;
use crate::atmosphere::AtmosphereModel;
use crate::ephem::CentralBody;

/// 抗力係数 Cd の既定値（自由分子流の中の箱形の衛星の慣例値 2.2。Vallado, 4th ed., §8.6.2）。**既定値はここだけ**
/// （`orbit.decay` も同じ値を使う）。
pub const DEFAULT_DRAG_COEFFICIENT: f64 = 2.2;

/// 太陽輻射圧の反射係数 Cr の既定値（1.3）。Cr は完全吸収で 1、完全鏡面反射で 2（Montenbruck & Gill, *Satellite Orbits*, §3.4）。
/// 1.3 は箱形で一部が反射する機体の慣例の値。**既定値はここだけ**。
pub const DEFAULT_REFLECTIVITY_COEFFICIENT: f64 = 1.3;

/// 機体の値（SI）。足りない値は `None`（面積・質量はその値を要る力だけが外れる。係数は既定値 [`DEFAULT_DRAG_COEFFICIENT`]・
/// [`DEFAULT_REFLECTIVITY_COEFFICIENT`] を当てる）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CraftValues {
    /// 機体の質量 [kg]
    pub mass_kg: Option<f64>,
    /// 抗力の面積 [m²]
    pub drag_area_m2: Option<f64>,
    /// 抗力係数 Cd（無ければ [`DEFAULT_DRAG_COEFFICIENT`]）
    pub drag_coefficient: Option<f64>,
    /// 太陽輻射圧の面積 [m²]
    pub srp_area_m2: Option<f64>,
    /// 反射係数 Cr（無ければ [`DEFAULT_REFLECTIVITY_COEFFICIENT`]）
    pub reflectivity: Option<f64>,
}

/// 力を外した理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOutReason {
    /// 機体の質量が無い（または正でない）
    NoMass,
    /// 抗力の面積が無い（または正でない）
    NoDragArea,
    /// 太陽輻射圧の面積が無い（または正でない）
    NoSrpArea,
    /// 大気のモデルは地球の軌道だけ
    NotEarth,
    /// 太陽まわりの軌道には太陽輻射圧を当てない（太陽の方向が定まらない）
    AboutTheSun,
}

impl LeftOutReason {
    /// 英語の理由（結果の注意と `fune check` の文に使う）。
    pub fn text(self) -> &'static str {
        match self {
            Self::NoMass => "no spacecraft mass",
            Self::NoDragArea => "no drag area",
            Self::NoSrpArea => "no solar-pressure area",
            Self::NotEarth => "the atmosphere model covers orbits about the Earth only",
            Self::AboutTheSun => "the orbit is about the Sun",
        }
    }
}

/// 外した力（[`ForceTerm::Drag`] か [`ForceTerm::SolarRadiationPressure`]）とその理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeftOutForce {
    pub term: ForceTerm,
    pub reason: LeftOutReason,
}

impl LeftOutForce {
    /// 英語の句（例: `atmospheric drag left out: no drag area`）。結果の注意と `fune check` が使う。
    pub fn describe(&self) -> String {
        let name = match self.term {
            ForceTerm::Drag => super::describe::DRAG_NAME,
            _ => super::describe::SRP_NAME,
        };
        format!("{name} left out: {}", self.reason.text())
    }
}

/// 機体の値を当てた、要素の軌道の力の組と、外した力。
#[derive(Debug, Clone, PartialEq)]
pub struct ElementOrbitForces {
    pub forces: ForceConfig,
    pub left_out: Vec<LeftOutForce>,
}

fn positive(x: Option<f64>) -> Option<f64> {
    x.filter(|v| v.is_finite() && *v > 0.0)
}

impl ForceConfig {
    /// [`Self::element_orbit_defaults`] に、機体の値 `craft` で抗力・太陽輻射圧を足した力の組（**要素の軌道の数値伝播の力はここだけ**）。
    /// - 抗力: 地球の軌道だけ。質量・抗力の面積・Cd が要る。大気は指数大気（[`DragParams`] の既定。太陽活動に依らない平均の密度）。
    ///   指数大気は表の上端（1000 km）の上でも最上層の式で続くので、高度の上限は設けない（そこでは密度が無視できる）。
    /// - 太陽輻射圧: 太陽以外が中心の軌道。質量・面積・Cr が要る（キャノンボール。日陰は円錐の影）。
    ///
    /// 値が足りない力だけを外し、外した理由を返す。
    pub fn element_orbit_with_craft(
        central: CentralBody,
        zonal_degree: u8,
        craft: &CraftValues,
    ) -> Result<ElementOrbitForces, AstroError> {
        let mut forces = Self::element_orbit_defaults(central, zonal_degree)?;
        let mut left_out = Vec::new();
        let mass = positive(craft.mass_kg);
        let ratio = |area: Option<f64>, no_area: LeftOutReason| match (mass, positive(area)) {
            (Some(m), Some(a)) => Ok(a / m),
            (None, _) => Err(LeftOutReason::NoMass),
            (_, None) => Err(no_area),
        };
        let drag = if central == CentralBody::Earth {
            ratio(craft.drag_area_m2, LeftOutReason::NoDragArea)
        } else {
            Err(LeftOutReason::NotEarth)
        };
        match drag {
            Ok(area_to_mass) => {
                forces.drag = Some(DragParams {
                    cd: craft.drag_coefficient.unwrap_or(DEFAULT_DRAG_COEFFICIENT),
                    area_to_mass,
                    atmosphere: AtmosphereModel::Exponential,
                });
            }
            Err(reason) => left_out.push(LeftOutForce {
                term: ForceTerm::Drag,
                reason,
            }),
        }
        let srp = if central == CentralBody::Sun {
            Err(LeftOutReason::AboutTheSun)
        } else {
            ratio(craft.srp_area_m2, LeftOutReason::NoSrpArea)
        };
        match srp {
            Ok(area_to_mass) => {
                forces.srp = Some(SrpParams {
                    cr: craft
                        .reflectivity
                        .unwrap_or(DEFAULT_REFLECTIVITY_COEFFICIENT),
                    area_to_mass,
                });
            }
            Err(reason) => left_out.push(LeftOutForce {
                term: ForceTerm::SolarRadiationPressure,
                reason,
            }),
        }
        super::validate_about(central, &forces)?;
        Ok(ElementOrbitForces { forces, left_out })
    }
}

#[cfg(test)]
mod tests;
