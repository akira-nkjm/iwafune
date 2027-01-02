//! 1 つの姿勢則での時系列と集計の文脈（ケース・最長継続時間・モードの並びの評価が共有する）。
//!
//! 発電は姿勢則の時系列（[`SolarProfile`]）から作り、倍率 `scale` をかけて使う（電力収支は 1、
//! `power.sizing` の時系列の逆算は面積の比。発電は面積に比例する）。

use super::{
    EnergyBalanceBattery, EnergyBalanceCase, EnergyBalanceInput, EnergyBalanceLoad, SolarProfile,
};
use crate::joint::JointLaws;
use crate::power::solar::{SolarShading, joint_angle_channels};
use crate::spec::{AnalysisError, Channel, ChannelKind, orbit_ranges};
use sat_astro::attitude::AttitudeLaw;
use sat_astro::orbit::Cycle;
use sat_astro::timeline::{self, TimelineSpec};
use sat_units::typed::Power;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

/// モードの姿勢則（`mode_attitudes`）と関節の則（`mode_joint_laws`）での発電（倍率をかける前）。モードの ID → サンプルごとの発電 [W]。
pub(super) type LawGeneration = BTreeMap<String, Vec<f64>>;

/// 軌道・期間・刻み・β はそのままで姿勢則だけを替えた時系列。
pub(super) fn with_law(input: &EnergyBalanceInput, law: &AttitudeLaw) -> TimelineSpec {
    let mut spec = input.timeline.clone();
    spec.attitude = law.clone();
    spec
}

/// 姿勢則と関節の則ごとの発電の時系列（[`SolarProfile`]）の作り置き。**どちらも同じ時系列は 1 回だけ作る**
/// （時系列は軌道・期間・刻み・β・パネルが同じなら、この 2 つだけで決まる。ケース・モード・並びが使い回す）。
pub(super) struct Profiles<'a> {
    input: &'a EnergyBalanceInput,
    shading: Option<Rc<SolarShading<'a>>>,
    built: RefCell<Vec<(AttitudeLaw, JointLaws, Rc<SolarProfile>)>>,
}

impl<'a> Profiles<'a> {
    pub(super) fn new(input: &'a EnergyBalanceInput) -> Self {
        Self::with_shading(input, input.array.shading().map(Rc::new))
    }

    pub(super) fn with_shading(
        input: &'a EnergyBalanceInput,
        shading: Option<Rc<SolarShading<'a>>>,
    ) -> Self {
        Self {
            input,
            shading,
            built: RefCell::default(),
        }
    }

    /// 姿勢則 `law` と、入力と違う関節の則 `joints` の時系列（作ってあればそれ）。
    pub(super) fn get(
        &self,
        law: &AttitudeLaw,
        joints: &JointLaws,
    ) -> Result<Rc<SolarProfile>, AnalysisError> {
        if let Some((_, _, found)) = self
            .built
            .borrow()
            .iter()
            .find(|(known, laws, _)| known == law && laws == joints)
        {
            return Ok(Rc::clone(found));
        }
        let spec = with_law(self.input, law);
        let albedo = self.input.array.albedo_model(spec.orbit().central())?;
        let threshold = self.input.eclipse_load_threshold().value();
        let samples = timeline::build_for_load(&spec, threshold)?;
        let built = Rc::new(
            SolarProfile::with_shading(
                (&self.input.array, joints),
                &samples,
                self.shading.as_deref(),
                albedo.as_ref(),
            )
            .with_load_threshold(threshold)
            .with_shadows(timeline::caster_windows(spec.orbit(), &samples)),
        );
        self.built
            .borrow_mut()
            .push((law.clone(), joints.clone(), Rc::clone(&built)));
        Ok(built)
    }

    /// 姿勢則か関節の則が上段と違うときの時系列（どちらも同じなら None）。
    fn own(
        &self,
        law: Option<&AttitudeLaw>,
        mode: Option<&str>,
    ) -> Result<Option<Rc<SolarProfile>>, AnalysisError> {
        let joints = mode.and_then(|m| self.input.mode_joint_laws.get(m));
        if law.is_none() && joints.is_none() {
            return Ok(None);
        }
        let law = law.unwrap_or(&self.input.timeline.attitude);
        self.get(law, joints.unwrap_or(&JointLaws::new())).map(Some)
    }

    /// モードに姿勢則か関節の則の上書きがあるときの時系列。
    pub(super) fn mode(&self, mode: &str) -> Result<Option<Rc<SolarProfile>>, AnalysisError> {
        self.own(self.input.mode_attitudes.get(mode), Some(mode))
    }

    /// ケースが姿勢則か関節の則を替えるときの時系列。関節の則は負荷のモードのもの
    /// （日照と日陰でモードが違うケースは、発電のある日照のモードのもの）。
    pub(super) fn case(
        &self,
        case: &EnergyBalanceCase,
    ) -> Result<Option<Rc<SolarProfile>>, AnalysisError> {
        let mode = match &case.load {
            EnergyBalanceLoad::Mode { mode } => Some(mode.as_str()),
            EnergyBalanceLoad::SunlitEclipse { sunlit_mode, .. } => Some(sunlit_mode.as_str()),
            EnergyBalanceLoad::Constant { .. } => None,
        };
        self.own(case.attitude.as_ref(), mode)
    }

    /// 上段の姿勢則（`timeline.attitude`）と `array` の関節の則の時系列。
    pub(super) fn main(&self) -> Result<Rc<SolarProfile>, AnalysisError> {
        self.get(&self.input.timeline.attitude, &JointLaws::new())
    }
}

/// モード `mode` の姿勢則と関節の則での発電（倍率をかける前）。どちらの上書きも無いモードは None。
pub(super) fn law_generation(
    profiles: &Profiles,
    mode: &str,
) -> Result<Option<Vec<f64>>, AnalysisError> {
    Ok(profiles.mode(mode)?.map(|p| p.total(profiles.input.life())))
}

/// モードの姿勢則と関節の則での発電（倍率込み）。どちらの上書きも無いモードは `ctx` の発電のまま。
/// 作り置き（`laws`）があればそれを使い、無ければその場で時系列を作る。
pub(super) fn mode_generation(ctx: &Context, mode: &str) -> Result<Vec<f64>, AnalysisError> {
    let cached = ctx.laws.and_then(|l| l.get(mode));
    let unscaled = match cached {
        Some(g) => Some(g.clone()),
        None => law_generation(ctx.profiles, mode)?,
    };
    Ok(match unscaled {
        None => ctx.generation.clone(),
        Some(g) => g.into_iter().map(|p| p * ctx.scale).collect(),
    })
}

/// 1 つの姿勢則での時系列と集計（ケースが姿勢則を替えなければ全ケースで共通）。
pub(super) struct Context<'a> {
    pub(super) input: &'a EnergyBalanceInput,
    pub(super) battery: &'a EnergyBalanceBattery,
    pub(super) profile: &'a SolarProfile,
    /// 姿勢則ごとの時系列の作り置き
    pub(super) profiles: &'a Profiles<'a>,
    /// 発電（倍率込み）[W]
    pub(super) generation: Vec<f64>,
    pub(super) ranges: Vec<Range<usize>>,
    /// 繰り返しの長さ（周期、または 1 回限りの期間。長さは [`Context::period_s`]）
    pub(super) cycle: Cycle,
    /// モードの姿勢則での発電の作り置き（無ければその場で作る）
    laws: Option<&'a LawGeneration>,
    /// 発電の倍率
    scale: f64,
    /// 最長継続時間の窓を重ねて調べる時間帯の追加 [s]（[`super::timing::start_samples`]）
    pub(super) search: Option<Range<f64>>,
}

impl<'a> Context<'a> {
    /// 繰り返しの長さ [s]（周回の区切り・1 周あたりの量に使う）。
    pub(super) fn period_s(&self) -> f64 {
        self.cycle.length_s()
    }

    pub(super) fn new(
        input: &'a EnergyBalanceInput,
        battery: &'a EnergyBalanceBattery,
        profile: &'a SolarProfile,
        profiles: &'a Profiles<'a>,
        cycle: Cycle,
    ) -> Self {
        Self {
            generation: profile.total(input.life()),
            ranges: orbit_ranges(&profile.t, cycle),
            input,
            battery,
            profile,
            profiles,
            cycle,
            laws: None,
            scale: 1.0,
            search: None,
        }
    }

    /// 発電に倍率 `scale` をかけ、モードの姿勢則での発電は作り置き `laws` から取る文脈。
    pub(super) fn scaled(mut self, scale: f64, laws: &'a LawGeneration) -> Self {
        for g in &mut self.generation {
            *g *= scale;
        }
        self.scale = scale;
        self.laws = Some(laws);
        self
    }

    /// 各パネルの発電（倍率込み）と各関節の角度。
    pub(super) fn generation_channels(&self, profile: &SolarProfile) -> Vec<Channel> {
        self.input
            .array
            .panels
            .iter()
            .enumerate()
            .map(|(i, panel)| {
                let mut powers = profile.panel(i, self.input.life());
                for power in &mut powers {
                    *power *= self.scale;
                }
                Channel::of::<Power>(
                    format!("panel:{}", panel.id),
                    ChannelKind::PanelGeneration,
                    powers,
                )
                .about(&panel.id)
            })
            .chain(joint_angle_channels(&profile.joints))
            .collect()
    }

    /// 時刻・日照・周回はそのままで、発電だけを替えた文脈（モードの並びで姿勢則が切り替わるとき）。
    pub(super) fn with_generation(&self, generation: Vec<f64>) -> Self {
        Self {
            input: self.input,
            battery: self.battery,
            profile: self.profile,
            profiles: self.profiles,
            generation,
            ranges: self.ranges.clone(),
            cycle: self.cycle,
            laws: self.laws,
            scale: self.scale,
            search: self.search.clone(),
        }
    }
}
