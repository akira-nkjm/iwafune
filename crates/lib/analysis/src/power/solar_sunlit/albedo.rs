//! 日照時の発電（`power.solar_sunlit`）の、アルベド（中心天体が反射した太陽光。[`crate::power::solar::albedo`] の規則）のぶんの内訳。
//! アルベドを足さないときは結果の欄ごと省く（ケースの行の欄にしない）。方向だけのケースは中心天体を持たないので足さない。

use super::{SolarSunlitCase, SolarSunlitSun};
use crate::power::solar::{AlbedoModel, SolarArray, SolarLife};
use crate::spec::{AnalysisError, Check};
use sat_astro::math::Vec3;
use sat_astro::timeline::TimelineSample;
use sat_units::typed::{Power, Qty};
use serde::{Deserialize, Serialize};

/// 1 ケースの、発電のうちアルベドのぶん（日照中の平均。`SolarSunlitCaseResult` の合計に含まれる）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SolarSunlitAlbedo {
    /// ケースの ID
    pub case: String,
    /// アルベドのぶん（BOL）
    pub bol: Qty<Power>,
    /// アルベドのぶん（EOL）
    pub eol: Qty<Power>,
    /// パネル別（入力のパネルの順）
    pub panels: Vec<SolarSunlitPanelAlbedo>,
}

/// 1 パネルの、発電のうちアルベドのぶん。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SolarSunlitPanelAlbedo {
    pub id: String,
    pub bol: Qty<Power>,
    pub eol: Qty<Power>,
}

/// アルベドを足したとき、結果の注意に載せる情報（ケースの中心天体は設計で 1 つなので、時系列のケースのうち最初の値で決める）。
/// 方向だけのケースがあれば、その旨を添える。
pub(super) fn albedo_check(
    array: &SolarArray,
    cases: &[SolarSunlitCase],
) -> Result<Option<Check>, AnalysisError> {
    let direction = cases
        .iter()
        .any(|c| matches!(c.sun, SolarSunlitSun::Direction { .. }));
    for c in cases {
        if let SolarSunlitSun::Timeline { timeline } = &c.sun {
            let model = array.albedo_model(timeline.orbit().central())?;
            return Ok(model.map(|m| m.check(direction)));
        }
    }
    Ok(None)
}

/// 1 ケースのパネルごとのアルベドのぶんの時系列（BOL・EOL）。
pub(super) struct AlbedoTrace {
    bol: Vec<Vec<f64>>,
    eol: Vec<Vec<f64>>,
}

impl AlbedoTrace {
    pub(super) fn new(panels: usize) -> Self {
        Self {
            bol: vec![Vec::new(); panels],
            eol: vec![Vec::new(); panels],
        }
    }

    /// サンプル 1 点のアルベドのぶんを求めて、直達の発電 `(bol, eol)`（パネルごと）に足し、時系列に控える。
    pub(super) fn add(
        &mut self,
        array: &SolarArray,
        model: &AlbedoModel,
        sample: &TimelineSample,
        normals: &[Vec3],
        (pb, pe): (&mut [Qty<Power>], &mut [Qty<Power>]),
    ) {
        let ab = array.sample_albedo_powers(model, normals, sample, SolarLife::Bol);
        let ae = array.sample_albedo_powers(model, normals, sample, SolarLife::Eol);
        for i in 0..pb.len() {
            pb[i] = pb[i] + ab[i];
            pe[i] = pe[i] + ae[i];
            self.bol[i].push(ab[i].value());
            self.eol[i].push(ae[i].value());
        }
    }

    /// 日照中の平均（`mean`）にして、ケースの内訳にする。
    pub(super) fn finish(
        self,
        array: &SolarArray,
        case: &str,
        mean: impl Fn(&[f64]) -> f64,
    ) -> SolarSunlitAlbedo {
        let panels: Vec<SolarSunlitPanelAlbedo> = array
            .panels
            .iter()
            .enumerate()
            .map(|(i, p)| SolarSunlitPanelAlbedo {
                id: p.id.clone(),
                bol: Qty::from_raw(mean(&self.bol[i])),
                eol: Qty::from_raw(mean(&self.eol[i])),
            })
            .collect();
        SolarSunlitAlbedo {
            case: case.to_owned(),
            bol: panels.iter().fold(Qty::ZERO, |a, p| a + p.bol),
            eol: panels.iter().fold(Qty::ZERO, |a, p| a + p.eol),
            panels,
        }
    }
}
