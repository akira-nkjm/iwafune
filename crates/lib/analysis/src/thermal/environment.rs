//! 熱環境（太陽光・中心天体のアルベドと赤外放射・宇宙の背景温度）と、中心天体に合わせた値の決め方。
//!
//! 値は「書いた値 → プリセット（`thermal::preset`）→ 中心天体の既定値（`thermal::planet`）」の順に決める。
//! 中心天体が太陽のとき（惑星間の巡航）は、アルベドと天体の赤外は常に 0（書いた値・プリセットは使わない）、
//! 太陽光の強さは書かなければ時刻ごとの太陽距離から（プリセットの 1 AU の値も使わない）。
//! プリセットの太陽光（近日点・遠日点の 1 AU の値）は太陽距離の慣例値が 1 AU の天体（地球・月）だけ、
//! プリセットのアルベド・赤外（LEO の代表値）は地球だけに使う。決まらない値は `InvalidInput`（入力を書く）。

use crate::spec::AnalysisError;
use crate::thermal::planet::{PlanetIr, planet_environment};
use crate::thermal::preset::ThermalPreset;
use sat_astro::ephem::CentralBody;
use sat_units::typed::{Fraction, Irradiance, Qty, Temperature};
use serde::{Deserialize, Serialize};

/// 熱環境（高温・低温のケースで値を変える）。書かれていない値はプリセット、それも無ければ中心天体の既定値。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ThermalEnvironment {
    /// 最悪ケースのプリセット（書かれていない太陽光・アルベド・赤外に使う。`thermal::preset`）
    #[serde(default)]
    pub preset: Option<ThermalPreset>,
    /// 太陽光の強さ（既定は太陽との距離から。高温ケースは 1414 W/m² などを与える）
    #[serde(default)]
    pub solar_flux: Option<Qty<Irradiance>>,
    /// 中心天体のアルベド（既定は天体ごと。`thermal::planet`）
    #[serde(default)]
    pub albedo: Option<Fraction>,
    /// 中心天体の赤外放射（一律の値。既定は天体ごとで、月は直下点の地方時で変わる。`thermal::planet`）
    #[serde(default)]
    pub planet_ir: Option<Qty<Irradiance>>,
    /// 宇宙の背景温度（既定 [`DEFAULT_SPACE_TEMPERATURE_K`]）
    #[serde(default)]
    pub space_temperature: Option<Qty<Temperature>>,
}

/// 宇宙の背景温度の既定値 [K]。
pub const DEFAULT_SPACE_TEMPERATURE_K: f64 = 3.0;

/// 中心天体に合わせて決めた熱環境（入熱の計算に使う）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ResolvedEnvironment {
    /// 太陽光の強さ [W/m²]（`None` なら時刻ごとの太陽との距離から）
    pub solar_flux_w_m2: Option<f64>,
    pub albedo: f64,
    pub ir: PlanetIr,
    /// 中心天体の半径 [m]（形態係数に使う）
    pub body_radius_m: f64,
}

fn missing(central: CentralBody, what: &str, key: &str) -> AnalysisError {
    AnalysisError::InvalidInput(format!(
        "No default {what} for central body {central:?}. Set {key} in the environment conditions"
    ))
}

impl ThermalEnvironment {
    /// 宇宙の背景温度（省略時 [`DEFAULT_SPACE_TEMPERATURE_K`]）。
    pub fn space_temperature(&self) -> Qty<Temperature> {
        self.space_temperature
            .unwrap_or(Qty::from_raw(DEFAULT_SPACE_TEMPERATURE_K))
    }

    /// 書かれた値の検査（**熱環境の値の検査はここだけ**）。太陽光・天体の赤外・背景温度は有限で 0 以上、
    /// アルベドは 0 以上 1 以下。負の太陽光は吸収熱を負にして内部発熱と相殺するので通さない。
    fn validate(&self) -> Result<(), AnalysisError> {
        let non_negative = |key: &str, v: Option<f64>| match v {
            Some(x) if !(x.is_finite() && x >= 0.0) => Err(AnalysisError::InvalidInput(format!(
                "Thermal environment {key} must be finite and not negative (got {x})"
            ))),
            _ => Ok(()),
        };
        non_negative("solar_flux", self.solar_flux.map(Qty::value))?;
        non_negative("planet_ir", self.planet_ir.map(Qty::value))?;
        non_negative("space_temperature", self.space_temperature.map(Qty::value))?;
        match self.albedo.map(Fraction::value) {
            Some(a) if !(0.0..=1.0).contains(&a) => Err(AnalysisError::InvalidInput(format!(
                "Thermal environment albedo must be between 0 and 1 (got {a})"
            ))),
            _ => Ok(()),
        }
    }

    /// 中心天体 `central` に合わせて値を決める（モジュールの説明の順）。書かれた値は先に検査する（[`Self::validate`]）。
    pub(crate) fn resolve(
        &self,
        central: CentralBody,
    ) -> Result<ResolvedEnvironment, AnalysisError> {
        self.validate()?;
        let defaults = planet_environment(central);
        if central == CentralBody::Sun {
            return Ok(ResolvedEnvironment {
                solar_flux_w_m2: self.solar_flux.map(Qty::value),
                albedo: 0.0,
                ir: PlanetIr::Uniform(0.0),
                body_radius_m: central.radius_m(),
            });
        }
        let earth_preset = self.preset.filter(|_| central == CentralBody::Earth);
        let solar_flux_w_m2 = match (self.solar_flux, self.preset) {
            (Some(f), _) => Some(f.value()),
            (None, Some(p)) if central.nominal_sun_distance_m().is_some() => {
                Some(p.solar_flux().value())
            }
            (None, Some(_)) => {
                return Err(AnalysisError::InvalidInput(format!(
                    "The preset solar flux is the 1 AU value, so set solar_flux for central body {central:?}"
                )));
            }
            (None, None) => None,
        };
        let albedo = self
            .albedo
            .or_else(|| earth_preset.map(ThermalPreset::albedo))
            .map(Fraction::value)
            .or_else(|| defaults.map(|d| d.albedo))
            .ok_or_else(|| missing(central, "albedo", "albedo"))?;
        let ir = self
            .planet_ir
            .or_else(|| earth_preset.map(ThermalPreset::earth_ir))
            .map(|q| PlanetIr::Uniform(q.value()))
            .or_else(|| defaults.map(|d| d.ir))
            .ok_or_else(|| missing(central, "planet IR", "planet_ir"))?;
        Ok(ResolvedEnvironment {
            solar_flux_w_m2,
            albedo,
            ir,
            body_radius_m: central.radius_m(),
        })
    }

    /// 使った値（中心天体 `central` に合わせて既定値を埋めたもの）。出力に返す。
    pub fn used(&self, central: CentralBody) -> Result<ThermalEnvironmentUsed, AnalysisError> {
        let r = self.resolve(central)?;
        let (planet_ir, night_ir) = match r.ir {
            PlanetIr::Uniform(v) => (Some(Qty::from_raw(v)), None),
            PlanetIr::LocalTime { night_w_m2 } => (None, Some(Qty::from_raw(night_w_m2))),
        };
        Ok(ThermalEnvironmentUsed {
            preset: self.preset,
            solar_flux: r.solar_flux_w_m2.map(Qty::from_raw),
            albedo: Fraction::new(r.albedo),
            planet_ir,
            space_temperature: self.space_temperature(),
            night_ir,
        })
    }
}

/// 解析に使った熱環境（既定値を埋めたもの）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ThermalEnvironmentUsed {
    /// 使ったプリセット
    pub preset: Option<ThermalPreset>,
    /// 太陽光の強さ（`None` なら時刻ごとの太陽との距離から求めた）
    pub solar_flux: Option<Qty<Irradiance>>,
    /// 中心天体のアルベド
    pub albedo: Fraction,
    /// 中心天体の一律の赤外放射（地方時で変わるモデルなら `None`。そのときは `night_ir`）
    pub planet_ir: Option<Qty<Irradiance>>,
    pub space_temperature: Qty<Temperature>,
    /// 地方時で変わる赤外放射（月）の夜側の値。昼側は `(1 − アルベド)·太陽光·cos θ`（θ は直下点の太陽天頂角）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub night_ir: Option<Qty<Irradiance>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_each_invalid_environment_override() {
        let mut accepted = Vec::new();
        for central in [CentralBody::Earth, CentralBody::Sun] {
            for value in [-1.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
                let overrides = [
                    (
                        "solar_flux",
                        ThermalEnvironment {
                            solar_flux: Some(Qty::from_raw(value)),
                            ..Default::default()
                        },
                    ),
                    (
                        "planet_ir",
                        ThermalEnvironment {
                            planet_ir: Some(Qty::from_raw(value)),
                            ..Default::default()
                        },
                    ),
                    (
                        "space_temperature",
                        ThermalEnvironment {
                            space_temperature: Some(Qty::from_raw(value)),
                            ..Default::default()
                        },
                    ),
                    (
                        "albedo",
                        ThermalEnvironment {
                            albedo: Some(Fraction::new(value)),
                            ..Default::default()
                        },
                    ),
                ];
                for (key, env) in overrides {
                    match env.used(central) {
                        Err(AnalysisError::InvalidInput(msg)) => {
                            assert!(msg.contains(key), "{msg}")
                        }
                        other => accepted.push(format!("{central:?} {key}={value}: {other:?}")),
                    }
                }
            }
            let high = ThermalEnvironment {
                albedo: Some(Fraction::new(1.01)),
                ..Default::default()
            };
            if high.used(central).is_ok() {
                accepted.push(format!("{central:?} albedo=1.01"));
            }
            for albedo in [0.0, 1.0] {
                let edge = ThermalEnvironment {
                    solar_flux: Some(Qty::from_raw(0.0)),
                    planet_ir: Some(Qty::from_raw(0.0)),
                    space_temperature: Some(Qty::from_raw(0.0)),
                    albedo: Some(Fraction::new(albedo)),
                    ..Default::default()
                };
                assert!(edge.used(central).is_ok());
            }
        }
        assert!(
            accepted.is_empty(),
            "accepted invalid inputs: {accepted:#?}"
        );
    }

    /// プリセットは書かれていない値だけを埋める（地球）: 高温にアルベド 0.3 を書くと、太陽光 1414・赤外 258 は
    /// プリセット、アルベドは書いた 0.3。
    #[test]
    fn preset_fills_unwritten_values() {
        let env = ThermalEnvironment {
            preset: Some(ThermalPreset::Hot),
            albedo: Some(Fraction::new(0.3)),
            ..ThermalEnvironment::default()
        };
        let used = env.used(CentralBody::Earth).unwrap();
        assert_eq!(used.solar_flux.map(Qty::value), Some(1414.0));
        assert_eq!(used.albedo.value(), 0.3);
        assert_eq!(used.planet_ir.map(Qty::value), Some(258.0));
        assert!(used.night_ir.is_none());
    }

    /// 月ではプリセットは太陽光だけを決め、アルベド・赤外は月の既定値（赤外は地方時で変わる）。
    #[test]
    fn lunar_preset_uses_lunar_albedo_and_ir() {
        let env = ThermalEnvironment {
            preset: Some(ThermalPreset::Hot),
            ..ThermalEnvironment::default()
        };
        let used = env.used(CentralBody::Moon).unwrap();
        assert_eq!(used.solar_flux.map(Qty::value), Some(1414.0));
        assert_eq!(used.albedo.value(), 0.12);
        assert!(used.planet_ir.is_none());
        assert!((used.night_ir.unwrap().value() - 5.387).abs() < 1e-2);
    }

    /// 既定値の無い天体（火星）はアルベドと赤外を書かないと止まり、プリセットの 1 AU の太陽光も使えない。
    #[test]
    fn bodies_without_defaults_need_values() {
        let mut env = ThermalEnvironment::default();
        assert!(env.used(CentralBody::Mars).is_err());
        env.albedo = Some(Fraction::new(0.25));
        env.planet_ir = Some(Qty::from_raw(110.0));
        assert!(env.used(CentralBody::Mars).is_ok());
        env.preset = Some(ThermalPreset::Cold);
        assert!(env.used(CentralBody::Mars).is_err());
        env.solar_flux = Some(Qty::from_raw(586.0));
        let used = env.used(CentralBody::Mars).unwrap();
        assert_eq!(used.albedo.value(), 0.25);
        assert_eq!(used.planet_ir.map(Qty::value), Some(110.0));
    }

    /// 太陽中心: アルベド・天体の赤外は 0。書いたアルベド・赤外・プリセットは使わず、太陽光は書かなければ距離から決める。
    #[test]
    fn sun_central_has_no_albedo_or_ir_and_ignores_the_earth_preset() {
        let env = ThermalEnvironment {
            preset: Some(ThermalPreset::Hot),
            albedo: Some(Fraction::new(0.3)),
            planet_ir: Some(Qty::from_raw(258.0)),
            ..ThermalEnvironment::default()
        };
        let used = env.used(CentralBody::Sun).unwrap();
        assert_eq!(used.albedo.value(), 0.0);
        assert_eq!(used.planet_ir.map(Qty::value), Some(0.0));
        assert!(used.solar_flux.is_none());
        let env = ThermalEnvironment {
            solar_flux: Some(Qty::from_raw(900.0)),
            ..ThermalEnvironment::default()
        };
        assert_eq!(
            env.used(CentralBody::Sun)
                .unwrap()
                .solar_flux
                .map(Qty::value),
            Some(900.0)
        );
    }
}
