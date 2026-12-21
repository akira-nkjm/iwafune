//! 太陽電池への中心天体のアルベド（反射した太陽光）の入射（任意。既定はオフ）。
//!
//! 直達の太陽光に、中心天体が反射した太陽光を足す。面への入射 [W/m²] は
//! `response · Φ · a · F · cos θ_sun`（`sat_astro::illumination::albedo_irradiance_w_m2`。**熱の外面と同じ式・同じ関数**）:
//! Φ は太陽光の強さ（直達と同じ）、a は中心天体のアルベド、F は面（関節で動かした法線）の中心天体への形態係数、
//! θ_sun は直下点の太陽天頂角（夜側は 0）、`response` は反射光に対するセルの感度（スペクトルが太陽光と違うぶん。0〜1）。
//! 入射から発電への換算（セル効率・実装率・EOL・パネル → バスの変換効率）は直達と同じ（`SolarPanel::power`）。
//!
//! - 面の入射の cos 因子は形態係数が持つ（直達のような `n̂·ŝ` は掛けない）。
//! - 日照率は掛けない（熱と同じ。中心天体の影で θ_sun の cos が 0 以下の夜側は 0 になる）。
//! - **部品どうしの影・箱の覆いは数えない**（反射光は広がった光源で、箱が遮るのは見込みの一部だけ。直達の影は直達だけに掛ける）。
//! - 中心天体が太陽（惑星間の巡航）のときは反射が無いので 0。方向だけ与えるケース（中心天体を持たない）には足さない。
//! - アルベドの既定値は中心天体ごとの既定値（`CentralBody::default_albedo`。熱と同じ）。**電源は熱のケースのアルベドを読まない**
//!   （電源の結果が、どんな熱のケースがあるかに依らないようにする）。

use super::{SolarArray, SolarLife, SolarProfile};
use crate::spec::{AnalysisError, Check, Verdict, ensure_fraction, quantity_text};
use sat_astro::ephem::CentralBody;
use sat_astro::illumination::body_albedo_irradiance_w_m2;
use sat_astro::timeline::TimelineSample;
use sat_units::typed::{Fraction, Power, Qty};
use serde::{Deserialize, Serialize};

/// 反射光に対するセルの感度の既定値。太陽光と同じとする（「典型的な値」は根拠なしに置かない。使った値は結果の注意に出す）。
pub const DEFAULT_RESPONSE: f64 = 1.0;

/// アルベドの入射の設定。`SolarArray::albedo` にこれがあることがオン（無ければ従来どおり直達だけ）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SolarAlbedo {
    /// 中心天体のアルベド（0〜1）。省略時は中心天体ごとの既定値（既定値を持たない天体は入力を求める）
    #[serde(default)]
    pub value: Option<Fraction>,
    /// 反射光に対するセルの感度（0〜1。太陽光に対する発電に掛ける）。省略時 [`DEFAULT_RESPONSE`]
    #[serde(default)]
    pub response: Option<Fraction>,
}

/// アルベドの値の出どころ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlbedoSource {
    /// 設定に書かれた値
    Written,
    /// 中心天体ごとの既定値
    BodyDefault,
    /// 中心天体が太陽で、反射が無い（0）
    NoReflection,
}

/// 中心天体に合わせて決めたアルベドの入射の値（計算に使う）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlbedoModel {
    pub central: CentralBody,
    pub albedo: f64,
    pub source: AlbedoSource,
    pub response: f64,
    /// 中心天体の半径 [m]（形態係数に使う）
    pub body_radius_m: f64,
}

impl SolarAlbedo {
    /// 値が物理的にありうるかを調べる（アルベドと感度は 0〜1）。
    pub fn validate(&self) -> Result<(), AnalysisError> {
        if let Some(v) = self.value {
            ensure_fraction("Albedo", v.value())?;
        }
        if let Some(v) = self.response {
            ensure_fraction("Cell response to reflected light", v.value())?;
        }
        Ok(())
    }

    /// 中心天体 `central` に合わせて値を決める。太陽は反射が無いので書かれた値を使わず 0。
    /// 既定値を持たない天体で値が書かれていなければ `InvalidInput`。
    pub fn resolve(&self, central: CentralBody) -> Result<AlbedoModel, AnalysisError> {
        self.validate()?;
        let (albedo, source) = match (central, self.value) {
            (CentralBody::Sun, _) => (0.0, AlbedoSource::NoReflection),
            (_, Some(v)) => (v.value(), AlbedoSource::Written),
            (_, None) => {
                let default = central.default_albedo().ok_or_else(|| {
                    AnalysisError::InvalidInput(format!(
                        "No default albedo for central body {central:?}. Set analysis.power.albedo.value"
                    ))
                })?;
                (default, AlbedoSource::BodyDefault)
            }
        };
        Ok(AlbedoModel {
            central,
            albedo,
            source,
            response: self.response.map_or(DEFAULT_RESPONSE, Fraction::value),
            body_radius_m: central.radius_m(),
        })
    }
}

impl SolarArray {
    /// アルベドの入射（[`SolarArray::albedo`]）を中心天体 `central` に合わせて決める。オフなら `None`。
    pub fn albedo_model(&self, central: CentralBody) -> Result<Option<AlbedoModel>, AnalysisError> {
        self.albedo.as_ref().map(|a| a.resolve(central)).transpose()
    }

    /// アルベドの入射の設定を調べる（オフなら何もしない）。
    pub(super) fn validate_albedo(&self) -> Result<(), AnalysisError> {
        self.albedo.as_ref().map_or(Ok(()), SolarAlbedo::validate)
    }

    /// 時系列の 1 点でのパネルごとの、アルベドによる発電（バス側）[W]。`normals` は [`SolarArray::panel_normals`]
    /// （直達と同じ、サンプルの太陽方向まで進めた関節の角度の法線）。
    pub fn sample_albedo_powers(
        &self,
        model: &AlbedoModel,
        normals: &[sat_astro::math::Vec3],
        sample: &TimelineSample,
        life: SolarLife,
    ) -> Vec<Qty<Power>> {
        let flux = self.flux(Some(sample.sun_distance_m)).value();
        let r = sample.to_body(sample.r_eci);
        let sun = sample.sun_dir_body();
        let conv = self.conversion_efficiency();
        self.panels
            .iter()
            .zip(normals)
            .map(|(p, &normal)| {
                let e = body_albedo_irradiance_w_m2(
                    model.response,
                    flux,
                    model.albedo,
                    normal,
                    r,
                    model.body_radius_m,
                    sun,
                );
                p.power(Qty::from_raw(e), 1.0, life) * conv
            })
            .collect()
    }
}

impl AlbedoModel {
    /// 反射する光があるか。感度かアルベドが 0 なら入射はいつも 0（サンプルごとに求めない）。
    pub fn reflects(&self) -> bool {
        self.response > 0.0 && self.albedo > 0.0
    }

    /// 結果の `checks` に載せる情報（`key = "albedo"`）。`direction_cases` は、中心天体を持たない方向だけのケースがあるか
    /// （そのケースにはアルベドを足さない）。
    pub fn check(&self, direction_cases: bool) -> Check {
        self.check_for(direction_cases, None)
    }

    /// [`AlbedoModel::check`] に、この値を使ったケースの名前（中心天体が違うケースで値が分かれるとき）を添えたもの。
    pub fn check_for(&self, direction_cases: bool, cases: Option<&[&str]>) -> Check {
        let origin = match self.source {
            AlbedoSource::Written => "set in the analysis settings",
            AlbedoSource::BodyDefault => "the default of the central body",
            AlbedoSource::NoReflection => {
                "none: the central body is the Sun, so there is no reflected light"
            }
        };
        let fixed = if direction_cases {
            " Cases that give only a Sun direction have no central body and take no albedo."
        } else {
            ""
        };
        let fixed = match cases {
            Some(c) => format!(" Applies to the cases: {}.{fixed}", c.join(", ")),
            None => fixed.to_owned(),
        };
        Check::new(
            "albedo",
            "Albedo",
            Verdict::Ok,
            format!(
                "Sunlight reflected by the central body is added to the direct light: albedo {} ({origin}), cell response to reflected light {}. \
                 The reflected part uses the same cell, packing, EOL and conversion factors as direct light, and is reported separately. \
                 Part shadows and covers are not applied to reflected light, and the Sun's eclipse factor is not applied to it (as in the thermal analysis).{fixed}",
                quantity_text::<Fraction>(self.albedo),
                quantity_text::<Fraction>(self.response),
            ),
        )
    }
}

impl SolarProfile {
    /// パネル `i` の発電に含まれるアルベドのぶんの時系列 [W]。アルベドがオフなら `None`。
    pub fn panel_albedo(&self, i: usize, life: SolarLife) -> Option<Vec<f64>> {
        let k = match life {
            SolarLife::Bol => 1.0,
            SolarLife::Eol => self.eol_factors[i],
        };
        let series = self.panel_albedo_bol.get(i)?;
        // 反射がいつも 0 なら列は空（0 を持たない）。出すときに 0 の列にする
        Some(if series.is_empty() {
            vec![0.0; self.t.len()]
        } else {
            series.iter().map(|p| p * k).collect()
        })
    }

    /// 組全体の発電に含まれるアルベドのぶんの時系列 [W]。アルベドがオフなら `None`。
    pub fn total_albedo(&self, life: SolarLife) -> Option<Vec<f64>> {
        // オフなら時系列ぶんの領域を取らずに返す
        self.albedo?;
        let mut sum = vec![0.0; self.t.len()];
        for i in 0..self.panel_albedo_bol.len() {
            for (a, p) in sum.iter_mut().zip(self.panel_albedo(i, life)?) {
                *a += p;
            }
        }
        Some(sum)
    }
}
