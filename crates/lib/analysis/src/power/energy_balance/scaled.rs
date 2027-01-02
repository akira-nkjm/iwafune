//! 発電に倍率をかけて、ケースとモードの並びを電力収支と同じ運用で評価し直す入口（`power.sizing` の時系列の逆算が使う）。
//!
//! 姿勢則ごとの発電の時系列は [`ScaledBalance::new`] で 1 回だけ作り、評価のたびに倍率をかける（発電は面積に比例する）。
//! 電池の積分・周回の収支・最長継続時間の最悪の開始・並びの切り替えは、電力収支の評価（`case`・`duration`・`sequence`）を
//! そのまま通す。判定に使う運用（[`EnergyBalanceEvaluation`]）も電力収支と同じ規則で決まる。

use super::context::{Context, LawGeneration, Profiles, law_generation};
use super::duration::DurationAssessment;
use super::{
    EnergyBalanceBattery, EnergyBalanceEvaluation, EnergyBalanceInput, SolarProfile, case,
    duration, sequence,
};
use crate::power::{battery, solar::SolarShading};
use crate::spec::AnalysisError;
use sat_astro::orbit::Cycle;
use std::ops::Range;
use std::rc::Rc;

/// 倍率をかけたときの、判定に使う運用での値。
#[derive(Debug, Clone)]
pub struct ScaledJudgement {
    /// 判定をどの運用で評価したか
    pub evaluation: EnergyBalanceEvaluation,
    /// 判定に使う 1 周あたりのエネルギー余裕 [J]（電池の効率込み、容量の上下限で切る前）。回り切った周回が無ければ None
    pub margin: Option<f64>,
    /// 指定した初期 SOC と DoD 上限を満たす必要容量 [J]。指定しない場合や解が無い場合は None。
    pub required_capacity: Option<f64>,
    /// 最長継続時間の窓を評価できなかった理由。
    pub duration_unavailable: Option<String>,
}

/// 姿勢則ごとの発電を作り置いた電力収支。
pub struct ScaledBalance<'a> {
    input: &'a EnergyBalanceInput,
    battery: EnergyBalanceBattery,
    cycle: Cycle,
    /// 上段の姿勢則（`timeline.attitude`）での時系列
    main: Rc<SolarProfile>,
    /// ケースごとの姿勢則と関節の則での時系列（ケースがどちらかを替えるときだけ）
    own: Vec<Option<Rc<SolarProfile>>>,
    /// 姿勢則ごとの時系列の作り置き（`main`・`own` と同じもの）
    profiles: Profiles<'a>,
    /// 基本のモードと並びのモードの姿勢則と関節の則での発電（倍率をかける前）
    laws: LawGeneration,
    /// 最長継続時間の窓を重ねて調べる時間帯の追加（[`super::timing::start_samples`]）
    search: Option<Range<f64>>,
}

impl<'a> ScaledBalance<'a> {
    /// 入力を検査し、姿勢則ごとの時系列を作る。
    pub fn new(input: &'a EnergyBalanceInput) -> Result<Self, AnalysisError> {
        Self::with_shading(input, input.array.shading().map(Rc::new))
    }

    /// 太陽電池と箱が同じ候補日の間で影の前処理を使い回します。
    pub(crate) fn with_shading(
        input: &'a EnergyBalanceInput,
        shading: Option<Rc<SolarShading<'a>>>,
    ) -> Result<Self, AnalysisError> {
        let battery = EnergyBalanceBattery::combine(&input.batteries)?.battery;
        input.validate_array()?;
        input.validate_load_threshold()?;
        crate::power::mode_load::validate(&input.loads)?;
        sequence::validate(input)?;
        let profiles = Profiles::with_shading(input, shading);
        let own = input
            .cases
            .iter()
            .map(|c| profiles.case(c))
            .collect::<Result<_, _>>()?;
        let mut laws = LawGeneration::new();
        let base = input
            .base_mode
            .iter()
            .chain(input.sequence.first().map(|s| &s.mode));
        for mode in base.chain(input.sequence.iter().map(|s| &s.mode)) {
            if !laws.contains_key(mode)
                && let Some(g) = law_generation(&profiles, mode)?
            {
                laws.insert(mode.clone(), g);
            }
        }
        Ok(Self {
            cycle: input.timeline.orbit().cycle(),
            main: profiles.main()?,
            profiles,
            input,
            battery,
            own,
            laws,
            search: None,
        })
    }

    /// 最長継続時間の開始を、期間の終わりの近くの 1 周に加えて、窓が時間帯 `search` [s] に重なるものも調べる。
    pub(crate) fn searching(mut self, search: Option<Range<f64>>) -> Self {
        self.search = search;
        self
    }

    /// ケースの数（`input.cases` と同じ並び）。
    pub fn case_count(&self) -> usize {
        self.input.cases.len()
    }

    /// 発電を `scale` 倍にして、ケース `index` を電力収支の判定と同じ運用で評価する。
    pub fn case(
        &self,
        index: usize,
        scale: f64,
        capacity_limits: Option<(f64, f64)>,
    ) -> Result<ScaledJudgement, AnalysisError> {
        let c =
            self.input.cases.get(index).ok_or_else(|| {
                AnalysisError::InvalidInput(format!("Case {index} does not exist"))
            })?;
        let main = self.context(&self.main, scale);
        let own = self
            .own
            .get(index)
            .and_then(Option::as_ref)
            .map(|p| self.context(p, scale));
        let ctx = own.as_ref().unwrap_or(&main);
        let base = duration::BaseMode::new(&main)?;
        let (mut result, trace) = case::evaluate_case(ctx, c)?;
        let judged = duration::apply(ctx, c, base.as_ref(), &mut result, capacity_limits)?;
        Ok(match judged {
            DurationAssessment::Unavailable(note) => ScaledJudgement {
                evaluation: result.evaluation,
                duration_unavailable: Some(note),
                margin: None,
                required_capacity: None,
            },
            DurationAssessment::Evaluated { required_capacity } => ScaledJudgement {
                evaluation: result.evaluation,
                duration_unavailable: None,
                margin: result
                    .by_max_duration
                    .and_then(|d| d.energy_margin_per_orbit)
                    .map(|m| m.value()),
                required_capacity,
            },
            DurationAssessment::Continuous => ScaledJudgement {
                evaluation: result.evaluation,
                duration_unavailable: None,
                margin: result.energy_margin_per_orbit.map(|m| m.value()),
                required_capacity: capacity_limits.and_then(|(soc, dod)| {
                    battery::required_capacity(trace.step_increments.iter().flatten(), soc, dod)
                }),
            },
        })
    }

    /// 発電を `scale` 倍にして、モードの並びで回す（並びが無ければ None）。
    pub fn sequence(
        &self,
        scale: f64,
        capacity_limits: Option<(f64, f64)>,
    ) -> Result<Option<ScaledJudgement>, AnalysisError> {
        let main = self.context(&self.main, scale);
        Ok(
            sequence::evaluate(&main, false)?.map(|(s, trace)| ScaledJudgement {
                evaluation: s.balance.evaluation,
                duration_unavailable: None,
                margin: s.balance.energy_margin_per_orbit.map(|m| m.value()),
                required_capacity: capacity_limits.and_then(|(soc, dod)| {
                    battery::required_capacity(trace.step_increments.iter().flatten(), soc, dod)
                }),
            }),
        )
    }

    fn context<'s>(&'s self, profile: &'s SolarProfile, scale: f64) -> Context<'s> {
        let mut ctx = Context::new(
            self.input,
            &self.battery,
            profile,
            &self.profiles,
            self.cycle,
        )
        .scaled(scale, &self.laws);
        ctx.search = self.search.clone();
        ctx
    }
}
