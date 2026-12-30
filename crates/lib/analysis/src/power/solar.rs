//! 太陽電池の発電モデル。**日照時（`power.solar_sunlit`）・軌道上（`power.orbit_generation`）・
//! 収支（`power.energy_balance`）・逆算（`power.sizing`）はこのモデルだけを使う。**
//!
//! パネル 1 枚の発電（バス側）:
//! `P = Φ · A · η_cell · f_pack · η_conv · f_life · max(0, n̂·ŝ) · ν`
//!
//! - Φ: 太陽光の強さ（[`SolarArray::solar_flux`] の上書きが無ければ太陽までの距離から求める）
//! - A: パネル面積、η_cell: セル効率、f_pack: 実装率、η_conv: パネル → バスの変換効率
//! - f_life: BOL なら 1、EOL なら `eol_factor`
//! - n̂: パネルの法線（機体座標系）、ŝ: 太陽方向（機体座標系）、ν: 日照率（入射は `sat_astro::illumination`）
//!
//! **部品どうしの影**: 入力に部品の箱（`SolarArray::shadowing`）があれば、パネルの発電に、そのパネルの面の日照割合
//! （`structure::external_geometry::lit`。ほかの箱が落とす影を引いた割合）をさらに掛ける。影の規則と報告はそちらが持つ。
//! 箱が無い（または影を切った）ときは、掛けない（従来の式のまま）。
//!
//! **関節**（[`joint`]）: パネルが 1 軸の関節で動くとき、サンプルごとの法線は `R(axis, θ)·normal`（θ はそのサンプルの太陽方向から。
//! [`SolarArray::panel_normals`]）。日照率を除く入射は、日照中の `n̂·ŝ` をこの法線で求める。影にも同じ関節角度を使います。
//!
//! **アルベド**（[`albedo`]。任意・既定はオフ）: 時系列の解析では、直達に、中心天体が反射した太陽光による発電を足す。
//! 足したぶんは [`SolarProfile::total_albedo`] などで別に読める。オフなら従来の値のまま。

mod albedo;
mod joint;
mod shading;

pub use crate::joint::{JointLaws, SolarJointLaw, SolarJointRange};
pub use albedo::{AlbedoModel, AlbedoSource, DEFAULT_RESPONSE, SolarAlbedo};
pub use joint::{
    JointAngleSummary, JointState, JointTrace, SolarJoint, SolarJointMotion, joint_angle_channels,
    joint_check,
};

use crate::spec::{
    AnalysisError, SUNLIT_THRESHOLD, ensure_fraction, ensure_non_negative, is_sunlit,
};
use crate::structure::external_geometry::{LitSurfaces, ShadowingInput, ShadowingReport};
use sat_astro::illumination::{solar_flux_or_nominal_w_m2, solar_incidence};
use sat_astro::math::Vec3;
use sat_astro::timeline::{
    CasterWindows, TimelineSample, Window, load_switch_level, shadow_windows,
};
use sat_units::typed::{Area, Fraction, Irradiance, Power, Qty};
use serde::{Deserialize, Serialize};
pub use shading::SolarShading;
pub(crate) use shading::{ShadowSamples, shadow_angle};

/// 太陽電池パネル 1 枚。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SolarPanel {
    /// パネルの ID（部品 ID や面の名前。出力の内訳に使う）
    pub id: String,
    /// セルを貼る面の面積
    pub area: Qty<Area>,
    /// セル効率（0〜1）
    pub cell_efficiency: Fraction,
    /// 実装率（面積のうちセルが占める割合、0〜1）。省略時 1
    #[serde(default)]
    pub packing_factor: Option<Fraction>,
    /// EOL 係数（寿命末期の出力 / 初期の出力、0〜1）。省略時 1（劣化なし）
    #[serde(default)]
    pub eol_factor: Option<Fraction>,
    /// 発電面の外向き法線（機体座標系。長さは問わず、正規化して使う）
    pub normal: Vec3,
}

/// 太陽電池の組（パネルの一覧と、組全体にかかる条件）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SolarArray {
    pub panels: Vec<SolarPanel>,
    /// 太陽光の強さの上書き。省略時は時系列の太陽距離から求め、方向だけ与える場合は 1 AU の太陽定数を使う
    #[serde(default)]
    pub solar_flux: Option<Qty<Irradiance>>,
    /// パネル → バスの変換効率（MPPT・配線など、0〜1）。省略時は 1
    #[serde(default)]
    pub conversion_efficiency: Option<Fraction>,
    /// 部品の箱。あれば、パネルの面の日照割合（ほかの部品の影を引いた割合）を発電に掛ける。省略時は影を数えない
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadowing: Option<ShadowingInput>,
    /// パネルを動かす 1 軸の関節（駆動機構つきのパドル）。省略は動かない。サンプルごとの法線は [`SolarArray::panel_normals`]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<SolarJoint>,
    /// 中心天体のアルベド（反射した太陽光）の入射。あればオン（既定はオフ）。直達に足し、内訳を別に出す（[`albedo`]）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub albedo: Option<SolarAlbedo>,
}

/// 寿命のどの時点で評価するか。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SolarLife {
    /// 初期（Beginning of Life）
    Bol,
    /// 寿命末期（End of Life）。`eol_factor` を掛ける
    #[default]
    Eol,
}

impl SolarPanel {
    /// 実装率（省略時 1）。
    pub fn packing(&self) -> f64 {
        self.packing_factor.map_or(1.0, Fraction::value)
    }

    /// EOL 係数（省略時 1）。
    pub fn eol(&self) -> f64 {
        self.eol_factor.map_or(1.0, Fraction::value)
    }

    fn validate(&self) -> Result<(), AnalysisError> {
        let name = |what: &str| format!("Solar panel {} {what}", self.id);
        ensure_non_negative(&name("area"), self.area.value())?;
        ensure_fraction(&name("cell efficiency"), self.cell_efficiency.value())?;
        ensure_fraction(&name("packing factor"), self.packing())?;
        ensure_fraction(&name("EOL factor"), self.eol())?;
        if self.normal.normalized().is_none() {
            return Err(AnalysisError::InvalidInput(name("normal is a zero vector")));
        }
        Ok(())
    }

    /// 太陽光の強さ `flux`、入射係数 `incidence`（cos と日照率の積）での発電 [W]（変換効率は含まない）。
    fn power(&self, flux: Qty<Irradiance>, incidence: f64, life: SolarLife) -> Qty<Power> {
        let life_factor = match life {
            SolarLife::Bol => 1.0,
            SolarLife::Eol => self.eol(),
        };
        flux * self.area * (self.cell_efficiency.value() * self.packing() * life_factor * incidence)
    }
}

impl SolarArray {
    /// パネルの値が物理的にありうるかを調べる（パネルが 0 枚でもよい。その場合の発電は 0）。
    pub fn validate(&self) -> Result<(), AnalysisError> {
        ensure_fraction("Conversion efficiency", self.conversion_efficiency())?;
        if let Some(flux) = self.solar_flux {
            ensure_non_negative("Solar flux", flux.value())?;
        }
        for (i, p) in self.panels.iter().enumerate() {
            p.validate()?;
            if self.panels[..i].iter().any(|q| q.id == p.id) {
                return Err(AnalysisError::InvalidInput(format!(
                    "Solar panel ID {} is duplicated",
                    p.id
                )));
            }
        }
        self.validate_albedo()?;
        self.validate_joints()
    }

    /// パネル → バスの変換効率（省略時 1）。
    pub fn conversion_efficiency(&self) -> f64 {
        self.conversion_efficiency.map_or(1.0, Fraction::value)
    }

    /// 太陽光の強さ。上書きがあればそれ、無ければ太陽までの距離 [m] から、距離も無ければ 1 AU の太陽定数。
    pub fn flux(&self, sun_distance_m: Option<f64>) -> Qty<Irradiance> {
        self.solar_flux
            .unwrap_or_else(|| Qty::from_raw(solar_flux_or_nominal_w_m2(sun_distance_m)))
    }

    /// 影を数えるための、パネルの面の日照割合の評価器（[`SolarArray::shadowing`] があって使える箱があるときだけ）。
    /// 時系列では 1 度だけ作って使い回す（向きごとの結果の使い回しを持つ）。
    pub fn shading(&self) -> Option<SolarShading<'_>> {
        SolarShading::new(self)
    }

    /// パネルごとの発電（バス側）[W]。`sun_dir_body` は機体座標系の太陽方向（正規化して使う）、`sunlit` は日照率。
    /// 部品どうしの影は数えない（[`SolarArray::panel_powers_shaded`] に `None` を渡したものと同じ）。
    pub fn panel_powers(
        &self,
        sun_dir_body: Vec3,
        sunlit: f64,
        flux: Qty<Irradiance>,
        life: SolarLife,
    ) -> Vec<Qty<Power>> {
        self.panel_powers_shaded(None, sun_dir_body, sunlit, flux, life)
    }

    /// [`SolarArray::panel_powers`] に、`shading`（[`SolarArray::shading`]）の日照割合を掛けたもの。`None` なら影を数えない。
    /// 太陽方向 1 つだけの評価なので、関節は最初の角度から太陽方向へ 1 回進めた角度で動く（太陽が軸の方向なら最初の角度）。
    pub fn panel_powers_shaded(
        &self,
        shading: Option<&SolarShading<'_>>,
        sun_dir_body: Vec3,
        sunlit: f64,
        flux: Qty<Irradiance>,
        life: SolarLife,
    ) -> Vec<Qty<Power>> {
        let mut state = self.joint_state();
        self.advance_joints(&mut state, sun_dir_body);
        let normals = self.panel_normals(&state);
        let pose = shading.map(|s| s.at(&state));
        self.panel_powers_at(pose.as_deref(), &normals, sun_dir_body, sunlit, flux, life)
    }

    /// パネルごとの発電（バス側）[W]。法線 `normals`（[`SolarArray::panel_normals`]。パネルの順）で入射を求める。
    pub fn panel_powers_at(
        &self,
        shading: Option<&LitSurfaces>,
        normals: &[Vec3],
        sun_dir_body: Vec3,
        sunlit: f64,
        flux: Qty<Irradiance>,
        life: SolarLife,
    ) -> Vec<Qty<Power>> {
        let Some(sun) = sun_dir_body.normalized() else {
            return vec![Qty::ZERO; self.panels.len()];
        };
        let conv = self.conversion_efficiency();
        self.panels
            .iter()
            .zip(normals)
            .enumerate()
            .map(|(i, (p, normal))| {
                let normal = normal.normalized().unwrap_or(Vec3::ZERO);
                let mut incidence = solar_incidence(normal, sun, sunlit);
                if incidence > 0.0
                    && let Some(shading) = shading
                {
                    incidence *= shading.lit(i, sun);
                }
                p.power(flux, incidence, life) * conv
            })
            .collect()
    }

    /// 全パネルに真上から当たるときの発電の合計（バス側）[W]。姿勢による実効の入射係数の基準。
    pub fn normal_incidence_power(&self, flux: Qty<Irradiance>, life: SolarLife) -> Qty<Power> {
        let conv = self.conversion_efficiency();
        self.panels
            .iter()
            .fold(Qty::ZERO, |sum, p| sum + p.power(flux, 1.0, life) * conv)
    }

    /// 時系列の 1 点でのパネルごとの発電（バス側）[W]。太陽方向・日照率・太陽距離はサンプルから取る。影は `shading` で数え、
    /// 法線 `normals` は [`SolarArray::panel_normals`]（サンプルの太陽方向まで進めた関節の角度で）。
    pub fn sample_powers(
        &self,
        shading: Option<&LitSurfaces>,
        normals: &[Vec3],
        sample: &TimelineSample,
        life: SolarLife,
    ) -> Vec<Qty<Power>> {
        let flux = self.flux(Some(sample.sun_distance_m));
        self.panel_powers_at(
            shading,
            normals,
            sample.sun_dir_body(),
            sample.sunlit,
            flux,
            life,
        )
    }
}

/// 電力の合計。
pub fn total(powers: &[Qty<Power>]) -> Qty<Power> {
    powers.iter().fold(Qty::ZERO, |sum, &p| sum + p)
}

/// 時系列に沿った発電（軌道上の発電と電力収支で共有する）。値は SI の生の f64 [W]（時系列の内側）。
#[derive(Debug, Clone)]
pub struct SolarProfile {
    /// 共通の影の判定による蝕区間。
    pub eclipses: Vec<Window>,
    /// 影を落とした天体ごとの影の区間（[`SolarProfile::with_shadows`] で付ける。グラフの帯に使う）
    pub shadows: Vec<CasterWindows>,
    /// 元期からの経過 [s]
    pub t: Vec<f64>,
    /// 日照率
    pub sunlit: Vec<f64>,
    /// 日照中か（`crate::spec::is_sunlit`）
    pub lit: Vec<bool>,
    /// 日照の負荷をかけるか（[`SolarProfile::with_load_threshold`]。既定は `lit` と同じ）
    pub load_lit: Vec<bool>,
    /// `panel_bol[i][k]`: パネル `i` のサンプル `k` での発電（BOL、バス側）[W]。アルベドを足したときはそのぶんも含む
    pub panel_bol: Vec<Vec<f64>>,
    /// 影を数えたときの、パネルの面の日照割合の報告（日照中のサンプルの太陽方向について）。数えなければ `None`
    pub shadowing: Option<ShadowingReport>,
    /// 関節ごとの角度 [rad] の時系列（[`SolarArray::joints`] の順。関節が無ければ空）
    pub joints: Vec<JointTrace>,
    /// アルベドを足したときの、その値の決め方（オフなら `None`。このとき `panel_bol` は直達だけ）
    pub albedo: Option<AlbedoModel>,
    /// `panel_albedo_bol[i][k]`: `panel_bol` に含まれるアルベドのぶん（BOL、バス側）[W]。オフなら空。
    /// 反射がいつも 0（[`AlbedoModel::reflects`] が偽）のときは、パネルごとに空の列（出すとき [`SolarProfile::panel_albedo`] が 0 の列にする）
    pub panel_albedo_bol: Vec<Vec<f64>>,
    eol_factors: Vec<f64>,
}

impl SolarProfile {
    /// 時系列のサンプルから作る。**パネルの法線の動き（関節）はここで 1 回だけ進める**（太陽が軸の方向のサンプルは 1 つ前の角度を保つ）。
    /// `albedo` は中心天体に合わせて決めたアルベドの入射（[`SolarArray::albedo_model`]。オフなら `None`）。
    pub fn build(
        array: &SolarArray,
        samples: &[TimelineSample],
        albedo: Option<&AlbedoModel>,
    ) -> Self {
        Self::with_shading(
            (array, &JointLaws::new()),
            samples,
            array.shading().as_ref(),
            albedo,
        )
    }

    /// 同じ太陽電池の組について、姿勢則や関節の則（`laws`。[`SolarArray::joint_state_with`]）を変えても影の前処理を使い回します。
    pub(crate) fn with_shading(
        (array, laws): (&SolarArray, &JointLaws),
        samples: &[TimelineSample],
        shading: Option<&SolarShading<'_>>,
        albedo: Option<&AlbedoModel>,
    ) -> Self {
        let mut panel_bol = vec![Vec::with_capacity(samples.len()); array.panels.len()];
        let mut panel_albedo = vec![Vec::new(); albedo.map_or(0, |_| array.panels.len())];
        // 反射がいつも 0 の入射（感度 0・アルベド 0）は、サンプルごとの 0 を作って持たない（`panel_albedo` が出すとき 0 の列にする）
        let reflects = albedo.filter(|m| m.reflects());
        let mut angles = vec![Vec::with_capacity(samples.len()); array.joints.len()];
        let mut shadow_samples = ShadowSamples::new();
        let mut state = array.joint_state_with(laws);
        for s in samples {
            let sun = s.sun_dir_body();
            array.advance_joints(&mut state, sun);
            let normals = array.panel_normals(&state);
            let pose = shading.filter(|_| s.sunlit > 0.0).map(|sh| sh.at(&state));
            let direct = array.sample_powers(pose.as_deref(), &normals, s, SolarLife::Bol);
            let reflected =
                reflects.map(|m| array.sample_albedo_powers(m, &normals, s, SolarLife::Bol));
            for (i, p) in direct.iter().enumerate() {
                match &reflected {
                    None => panel_bol[i].push(p.value()),
                    Some(a) => {
                        panel_bol[i].push((*p + a[i]).value());
                        panel_albedo[i].push(a[i].value());
                    }
                }
            }
            if is_sunlit(s)
                && let Some(pose) = pose
            {
                shadow_samples.push((pose, sun));
            }
            for (trace, &a) in angles.iter_mut().zip(state.angles()) {
                trace.push(a);
            }
        }
        let joints = array
            .joints
            .iter()
            .zip(angles)
            .map(|(j, angle)| JointTrace {
                id: j.id.clone(),
                angle,
            })
            .collect();
        Self {
            shadowing: shading.map(|s| s.summary(&shadow_samples)),
            eclipses: eclipses(samples),
            shadows: Vec::new(),
            t: samples.iter().map(|s| s.t_s).collect(),
            sunlit: samples.iter().map(|s| s.sunlit).collect(),
            lit: samples.iter().map(is_sunlit).collect(),
            load_lit: samples.iter().map(is_sunlit).collect(),
            panel_bol,
            joints,
            albedo: albedo.copied(),
            panel_albedo_bol: panel_albedo,
            eol_factors: array.panels.iter().map(SolarPanel::eol).collect(),
        }
    }

    /// 蝕の負荷に切り替える日照率のしきい値を決める。日照率が `threshold`（端では [`load_switch_level`]）を下回れば蝕の負荷。
    pub(crate) fn with_load_threshold(mut self, threshold: f64) -> Self {
        let level = load_switch_level(threshold);
        self.load_lit = self.sunlit.iter().map(|&nu| nu >= level).collect();
        self
    }

    /// 影を落とした天体ごとの影の区間（`sat_astro::timeline::caster_windows`）を付ける。
    pub(crate) fn with_shadows(mut self, shadows: Vec<CasterWindows>) -> Self {
        self.shadows = shadows;
        self
    }

    /// パネル `i` の発電の時系列 [W]。
    pub fn panel(&self, i: usize, life: SolarLife) -> Vec<f64> {
        let k = match life {
            SolarLife::Bol => 1.0,
            SolarLife::Eol => self.eol_factors[i],
        };
        self.panel_bol[i].iter().map(|p| p * k).collect()
    }

    /// 組全体の発電の時系列 [W]。
    pub fn total(&self, life: SolarLife) -> Vec<f64> {
        let mut sum = vec![0.0; self.t.len()];
        for i in 0..self.panel_bol.len() {
            for (a, p) in sum.iter_mut().zip(self.panel(i, life)) {
                *a += p;
            }
        }
        sum
    }
}

/// 日陰の区間（日照率が [`SUNLIT_THRESHOLD`] を下回るサンプルの連続区間。`sat_astro::timeline::shadow_windows`）。
pub fn eclipses(samples: &[TimelineSample]) -> Vec<Window> {
    shadow_windows(samples, SUNLIT_THRESHOLD)
}

#[cfg(test)]
mod albedo_tests;
#[cfg(test)]
mod joint_tests;
#[cfg(test)]
mod shading_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(id: &str, normal: Vec3) -> SolarPanel {
        SolarPanel {
            id: id.to_owned(),
            area: Qty::from_raw(1.0),
            cell_efficiency: Fraction::new(0.3),
            packing_factor: Some(Fraction::new(1.0)),
            eol_factor: Some(Fraction::new(0.8)),
            normal,
        }
    }

    fn array(panels: Vec<SolarPanel>) -> SolarArray {
        SolarArray {
            panels,
            solar_flux: None,
            conversion_efficiency: None,
            shadowing: None,
            joints: Vec::new(),
            albedo: None,
        }
    }

    #[test]
    fn one_square_metre_normal_incidence() {
        // 1 m² × 30 % × 1361 W/m² = 408.3 W（BOL）、EOL は ×0.8 = 326.64 W
        let a = array(vec![panel("PZ", Vec3::Z)]);
        a.validate().unwrap();
        let flux = a.flux(None);
        let bol = a.panel_powers(Vec3::Z, 1.0, flux, SolarLife::Bol);
        assert!((bol[0].value() - 408.3).abs() < 1e-9);
        let eol = a.panel_powers(Vec3::Z, 1.0, flux, SolarLife::Eol);
        assert!((eol[0].value() - 326.64).abs() < 1e-9);
    }

    #[test]
    fn cosine_shadow_and_back_side() {
        // 60° 傾いた面は cos 60° = 0.5 倍、裏面は 0、半影 0.5 で半分
        let a = array(vec![
            panel("PX", Vec3::X),
            panel("MZ", Vec3::new(0.0, 0.0, -2.0)),
        ]);
        let sun = Vec3::new(60f64.to_radians().cos(), 0.0, 60f64.to_radians().sin());
        let p = a.panel_powers(sun, 1.0, Qty::from_raw(1361.0), SolarLife::Bol);
        assert!((p[0].value() - 204.15).abs() < 1e-9);
        assert_eq!(p[1].value(), 0.0);
        let half = a.panel_powers(Vec3::X, 0.5, Qty::from_raw(1361.0), SolarLife::Bol);
        assert!((total(&half).value() - 204.15).abs() < 1e-9);
    }

    #[test]
    fn conversion_and_flux_override() {
        let mut a = array(vec![panel("PZ", Vec3::Z)]);
        a.conversion_efficiency = Some(Fraction::new(0.9));
        a.solar_flux = Some(Qty::from_raw(1322.0));
        let p = a.panel_powers(Vec3::Z, 1.0, a.flux(Some(1.0e11)), SolarLife::Bol);
        assert!((p[0].value() - 1322.0 * 0.3 * 0.9).abs() < 1e-9);
    }

    #[test]
    fn validation_rejects_bad_panels() {
        let mut p = panel("PZ", Vec3::Z);
        p.cell_efficiency = Fraction::new(1.5);
        assert!(array(vec![p]).validate().is_err());
        assert!(array(vec![panel("A", Vec3::ZERO)]).validate().is_err());
        assert!(
            array(vec![panel("A", Vec3::Z), panel("A", Vec3::X)])
                .validate()
                .is_err()
        );
    }
}
