//! 解析ケースの文脈: 設計・解決済みの値・ケースと、どの解析でも使う入力（軌道・地上局・姿勢則・モード）の組み立て。

mod configuration;
mod entities;
mod inputs_only;
mod joint;
mod law;
mod orbit;
mod orbit_source;
mod propagation;
mod settings;

pub use crate::orbit_central::central_body;
pub use inputs_only::Cruises;
pub(crate) use joint::JointInEffect;
pub use law::{IncompleteLaw, law_of};

use crate::missing::MissingInputs;
use crate::propagation::{PropagationLog, PropagationReport};
use crate::quantity::{setting, setting_opt};
use crate::reads::ReadLog;
use crate::unread;
use fune_model::Target;
use fune_model::design::setting_dims as dims;
use fune_model::design::{AnalysisSystem, AttitudeLawSetting, Case, Design, Mode, Phase};
use fune_model::design::{BudgetKind, Criterion, RequirementInput};
use fune_model::path::SettingPath;
use fune_model::resolve::Resolved;
use fune_model::value::{Quaternion, Vector3};
use sat_analysis::modes::{ModeDef, StateAssignment};
use sat_astro::attitude::AttitudeLaw;
use sat_astro::ground::GroundStation;
use sat_astro::math::{Quat, Vec3};
use sat_units::typed::{Qty, Time};
use std::collections::BTreeMap;

/// 射影の文脈。部品の属性・設定・モード・ケースの読み出しは、読んだものを記録できるよう文脈の入口（部品の属性は
/// `parts` の `Context::attr`・`scalar`・`vec3`、設定は `setting`、ほかは `orbit`・`modes` など。記録は `note`）を通す。
pub struct Context<'a> {
    pub design: &'a Design,
    pub resolved: &'a Resolved,
    /// 形態を切り替えるときの基準の解決結果。
    base: &'a Resolved,
    configuration: Option<(&'a str, crate::configuration_policy::ConfigurationSource)>,
    /// 形態を選んだ解析が打ち上げ向けか（選択元が変わる。[`Context::in_phase`] が同じ方針で選び直す）。
    launch_analysis: bool,
    /// 選んだ解析ケース（無ければケース未選択）
    pub case: Option<&'a Case>,
    /// 読んだものの記録先（無ければ記録しない）
    reads: Option<&'a ReadLog>,
    /// 軌道の伝播をどう扱ったかの記録先（無ければ記録しない。`propagator = "numerical"` の軌道を解析が数値・解析的のどちらで扱ったか）
    propagation: Option<&'a PropagationLog>,
    /// 効いているフェーズの指定（[`Context::in_phase`]。あればケースのフェーズより優先する）
    phase_override: Option<&'a Phase>,
    /// 関節の則を引くモードの指定（[`Context::with_joint_mode`]。無ければケースのモード）
    joint_mode: Option<Option<&'a Mode>>,
    /// 入力の誤りだけを調べる文脈なら、使い回す巡航の軌道（[`Context::inputs_only`]）
    inputs_only: Option<&'a Cruises>,
}

impl<'a> Context<'a> {
    /// ケースを選ばない文脈。
    pub fn bare(design: &'a Design, resolved: &'a Resolved) -> Self {
        Self {
            design,
            resolved,
            base: resolved,
            configuration: None,
            launch_analysis: false,
            case: None,
            reads: None,
            propagation: None,
            phase_override: None,
            joint_mode: None,
            inputs_only: None,
        }
    }

    /// フェーズ `phase` が効いている文脈（ケース・記録先はそのまま。軌道・姿勢則はケースのフェーズの代わりにこのフェーズのものを読む）。
    /// ケースを持たずにフェーズごとの軌道を並べる解析（`orbit.geometry`）が使う。**ケースを介さずフェーズを指定する入口はここだけ。**
    /// 形態も同じ方針で選び直す（実行時に明示した形態はそのまま、打ち上げ向けの解析は打ち上げ条件、それ以外はこのフェーズの形態）。
    pub fn in_phase(&self, phase: &'a Phase) -> Self {
        let explicit = self.explicit_configuration();
        Self {
            phase_override: Some(phase),
            ..*self
        }
        .select_configuration(self.launch_analysis, explicit)
    }

    /// 読んだものを `reads` に記録する文脈にする。
    pub fn with_reads(mut self, reads: Option<&'a ReadLog>) -> Self {
        self.reads = reads;
        // 記録先が付く前に決まった形態の選択も、読んだものとして残す
        self.note_configuration_choice();
        self
    }

    /// 同じ文脈で、読んだものを `log` にだけ記録するもの（`malformed` が射影 1 回の読み出しを集めるのに使う）。
    pub(crate) fn reading_into<'b>(&'b self, log: &'b ReadLog) -> Context<'b> {
        let ctx: Context<'b> = Context { ..*self };
        ctx.with_reads(Some(log))
    }

    /// 軌道の伝播の扱いを `propagation` に記録する文脈にする。
    pub fn with_propagation(mut self, propagation: Option<&'a PropagationLog>) -> Self {
        self.propagation = propagation;
        self
    }

    /// 軌道の伝播の扱いを記録する（記録先が無ければ何もしない）。
    pub(crate) fn record_propagation(&self, report: PropagationReport) {
        if let Some(log) = self.propagation {
            log.record(report);
        }
    }

    /// 記録先（同じ記録先で別のケースの文脈を作るとき）。
    pub fn reads(&self) -> Option<&'a ReadLog> {
        self.reads
    }

    /// 読んだ対象を記録する。**読み出しの記録はすべてここを通る。**
    pub fn note(&self, target: impl Into<Target>) {
        self.note_read(target.into(), true);
    }

    /// 別の記録先（[`Context::reading_into`]）に集めた読み出しを、この文脈の記録先に写す。`required` は [`ReadLog`]。
    pub(crate) fn note_read(&self, target: Target, required: bool) {
        if let Some(log) = self.reads {
            log.push(target, required);
        }
    }

    /// 設定の値を読む（`path` を記録して `value` をそのまま返す）。
    pub fn setting<T>(&self, path: SettingPath, value: T) -> T {
        self.note(path);
        value
    }

    /// バジェットの上限（`verify.budget` がこの種類の要求のうち最も厳しいもの）。決めた要求を読んだものとして記録する。
    pub fn budget_limit(&self, kind: BudgetKind) -> Option<Criterion> {
        self.note_files(&self.design.unread_budget_limits(kind));
        self.criterion_read(self.design.budget_limit(kind))
    }

    /// 解析 `analysis` の判定 `key` の基準（それを決めた要求を読んだものとして記録する）。基準を持つ要求が無ければ `None`。
    /// **解析の入力に入れる基準は、設定ではなくここから引く。**
    pub fn criterion(&self, analysis: &str, key: &str) -> Option<Criterion> {
        self.note_files(&self.design.unread_criteria(analysis, key));
        self.criterion_read(self.design.criterion(analysis, key))
    }

    /// ミッション期間（`input = "mission_duration"` の要求の値。それを決めた要求を読んだものとして記録する）。
    /// 無ければ `None`（要るかどうかは読む解析が決める）。
    pub fn mission_duration(&self) -> Option<Qty<Time>> {
        let input = RequirementInput::MissionDuration;
        self.note_files(&self.design.unread_inputs(input));
        let c = self.criterion_read(self.design.requirement_input(input))?;
        Some(Qty::from_raw(c.si))
    }

    /// ミッション期間が必要な解析のために、無いときの不足入力の対象（`requirement[input/mission_duration]`）。
    pub fn mission_duration_target() -> Target {
        Target::criterion("input/mission_duration")
    }

    fn criterion_read(&self, c: Option<Criterion>) -> Option<Criterion> {
        if let Some(c) = &c {
            self.note(Target::requirement(
                c.requirement.as_str(),
                Some("constraint.value"),
            ));
        }
        c
    }

    /// ケースの ID から文脈を作る。ケースが無ければ不足入力。
    pub fn new(
        design: &'a Design,
        resolved: &'a Resolved,
        case: Option<&str>,
    ) -> Result<Self, MissingInputs> {
        let case = match case {
            None => None,
            Some(id) => match design.cases.get(id) {
                Some(c) => Some(c),
                None => {
                    let case = Target::case(id, None);
                    let reason = "The specified analysis case does not exist";
                    return Err(unread::absent(design, &case, case.clone(), reason));
                }
            },
        };
        let mut ctx = Self::bare(design, resolved);
        ctx.case = case;
        Ok(ctx.select_configuration(false, None))
    }

    fn select_configuration(mut self, launch: bool, explicit: Option<&'a str>) -> Self {
        let (id, source) =
            crate::configuration_policy::select(self.design, launch, || self.phase(), explicit);
        self.configuration = id.zip(source);
        self.launch_analysis = launch;
        self.resolved = self.base.in_configuration(id);
        self.note_configuration_choice();
        self
    }

    /// ケースが指すモード（無ければ None）。
    pub fn case_mode(&self) -> Option<&'a Mode> {
        let case = self.case?;
        let id = case.mode.as_ref()?;
        self.note(Target::case(case.id.as_str(), Some("mode")));
        self.mode(id.as_str())
    }

    /// ケースが書いたモードが設計に無ければ不足入力（存在しないモードを「モード未指定」として扱わない。検査は `ref.mode` で誤りにする）。
    pub(crate) fn require_case_mode(&self) -> Result<(), MissingInputs> {
        let Some(case) = self.case else {
            return Ok(());
        };
        match case.mode.as_ref() {
            Some(id) if !self.design.modes.contains_key(id.as_str()) => {
                let selected_by = Target::case(case.id.as_str(), Some("mode"));
                let reason = "The specified mode does not exist";
                let mode = Target::mode(id.as_str(), None);
                Err(unread::absent(self.design, &mode, selected_by, reason))
            }
            _ => Ok(()),
        }
    }

    /// 全モードを解析の形に。
    pub fn modes(&self) -> Vec<ModeDef> {
        self.ordered_modes().into_iter().map(mode_def).collect()
    }

    /// 通信の解析が使う地上局（`analysis/comm.toml` の `stations`。書かれていなければ全局）。
    pub fn comm_stations(&self, m: &mut MissingInputs) -> Vec<GroundStation> {
        let ids = self.comm_settings().map(|s| s.stations.as_slice());
        self.stations(ids.unwrap_or_default(), m)
    }

    /// 地上局（`ids` が空なら全局）。
    pub fn stations(&self, ids: &[String], m: &mut MissingInputs) -> Vec<GroundStation> {
        let ground = if ids.is_empty() {
            self.all_stations()
        } else {
            &self.design.conditions.ground
        };
        if ground.is_empty() {
            m.push(
                SettingPath::conditions(&["ground"]),
                "Ground station (conditions/ground/<id>.toml)",
            );
        }
        let chosen: Vec<&String> = if ids.is_empty() {
            ground.keys().collect()
        } else {
            ids.iter().collect()
        };
        chosen
            .into_iter()
            .filter_map(|id| {
                self.note(SettingPath::conditions(&["ground", id]));
                let Some(g) = ground.get(id) else {
                    let target = SettingPath::conditions(&["ground", id]);
                    m.push(target, "No ground station settings");
                    return None;
                };
                let at = [id.as_str()];
                // 緯度と経度の不足は同じ実行ですべて返す（`?` で最初の不足で抜けない）
                let latitude = setting(
                    &dims::GROUND_LATITUDE,
                    &at,
                    g.latitude.as_ref(),
                    "Latitude",
                    m,
                );
                let longitude = setting(
                    &dims::GROUND_LONGITUDE,
                    &at,
                    g.longitude.as_ref(),
                    "Longitude",
                    m,
                );
                // 標高と最低仰角は書かれていなければ None（慣例の値は `GroundStation::with_defaults`）。
                let altitude = setting_opt(&dims::GROUND_ALTITUDE, &at, g.altitude.as_ref(), m);
                let min_elevation = setting_opt(
                    &dims::GROUND_MIN_ELEVATION,
                    &at,
                    g.min_elevation.as_ref(),
                    m,
                );
                Some(GroundStation::with_defaults(
                    id.clone(),
                    latitude?,
                    longitude?,
                    altitude,
                    min_elevation,
                ))
            })
            .collect()
    }

    /// 効いている姿勢則の表（モード ID → 姿勢則）: 設計の `analysis.aocs.law` に、ケースのフェーズの `[law.<モード>]` を
    /// モードごとに重ねたもの（そのモードの姿勢則をフェーズの値が置き換える）。**姿勢則の表を読むのはここだけ。**
    pub fn laws(&self) -> BTreeMap<&'a str, &'a AttitudeLawSetting> {
        let design = self.aocs_settings().into_iter().flat_map(|a| a.law.iter());
        let phase = self.phase().into_iter().flat_map(|p| p.law.iter());
        design.chain(phase).map(|(k, v)| (k.as_str(), v)).collect()
    }

    /// モード `mode` に効いている姿勢則（フェーズの上書きがあればその値で、設計のファイルは読まない）。
    pub fn law(&self, mode: &str) -> Option<&'a AttitudeLawSetting> {
        let phase = self.phase().and_then(|p| p.law.get(mode));
        phase.or_else(|| self.aocs_settings()?.law.get(mode))
    }

    /// 効いている姿勢則が 1 つでもあるか（フェーズの上書きがあれば、設計のファイルは読まない）。
    pub fn has_law(&self) -> bool {
        self.phase().is_some_and(|p| !p.law.is_empty())
            || self.aocs_settings().is_some_and(|a| !a.law.is_empty())
    }

    /// モードの姿勢則の欄の対象（フェーズが上書きしていれば `phases.<ID>.law.<モード>`、なければ `analysis.aocs.law.<モード>`）。
    pub fn law_target(&self, mode: &str) -> Target {
        match self.phase().filter(|p| p.law.contains_key(mode)) {
            Some(p) => Target::phase(p.id.as_str(), Some(&format!("law.{mode}"))),
            None => AnalysisSystem::Aocs
                .setting_path()
                .child(&["law", mode])
                .into(),
        }
    }

    /// モードの姿勢則の 1 つの欄（`key`）の対象（`law_target` の下）。
    pub fn law_key_target(&self, mode: &str, key: &str) -> Target {
        match self.phase().filter(|p| p.law.contains_key(mode)) {
            Some(p) => Target::phase(p.id.as_str(), Some(&format!("law.{mode}.{key}"))),
            None => AnalysisSystem::Aocs
                .setting_path()
                .child(&["law", mode, key])
                .into(),
        }
    }

    /// 指定モードの姿勢則。モード未指定なら唯一の姿勢則だけを使い、選べなければ不足入力。
    pub fn attitude_law(&self, mode: Option<&str>, m: &mut MissingInputs) -> Option<AttitudeLaw> {
        let (key, found) = match mode {
            Some(id) => (Some(id), self.law(id)),
            None => {
                let laws = self.laws();
                let only = laws.iter().next().filter(|_| laws.len() == 1);
                (only.map(|(id, _)| *id), only.map(|(_, law)| *law))
            }
        };
        let table = AnalysisSystem::Aocs.setting_path().child(&["law"]);
        self.note(key.map_or_else(|| table.clone().into(), |id| self.law_target(id)));
        let Some(setting) = found else {
            // モード未指定なら姿勢則の表を、指定済みならそのモードの欄を示す。
            let target = mode.map_or_else(|| table.clone().into(), |id| self.law_target(id));
            m.push(
                target,
                "Cannot pick the attitude law of the mode uniquely. Specify the attitude law of the target mode",
            );
            return None;
        };
        self.complete_law(key.unwrap_or_default(), setting, m)
    }

    /// 姿勢則の設定 → 姿勢則。足りない向け先は、モードと欄の名前を示す不足入力にする（黙って別の姿勢則にしない）。
    pub fn complete_law(
        &self,
        mode: &str,
        setting: &AttitudeLawSetting,
        m: &mut MissingInputs,
    ) -> Option<AttitudeLaw> {
        match law_of(setting) {
            Ok(law) => Some(law),
            Err(incomplete) => {
                let field = incomplete.key();
                m.push(
                    self.law_key_target(mode, field),
                    format!("The attitude law needs `{field}`"),
                );
                None
            }
        }
    }
}

/// 設計のベクトル（数値そのまま）→ `Vec3`。単位付きは呼び出し側で SI にする。
pub fn vec3(v: &Vector3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

/// 設計のクォータニオン → `Quat`。
pub fn quat(q: &Quaternion) -> Quat {
    Quat {
        w: q.w,
        x: q.x,
        y: q.y,
        z: q.z,
    }
}

/// 設計のモード → 解析のモード。
pub fn mode_def(mode: &Mode) -> ModeDef {
    let assignments = |rows: &std::collections::BTreeMap<_, fune_model::design::StateAssign>| {
        rows.iter()
            .map(
                |(part, a): (&fune_model::id::Id<fune_model::design::Part>, _)| StateAssignment {
                    part: part.to_string(),
                    state: a.state.clone(),
                    duty: a.duty.clone(),
                    active: a.active,
                    spare_state: a.spare_state.clone(),
                },
            )
            .collect()
    };
    ModeDef {
        id: mode.id.to_string(),
        label: fune_model::display_name::name_or_id(mode.label.as_deref(), mode.id.as_str()),
        assignments: assignments(&mode.states),
        eclipse: assignments(&mode.eclipse),
    }
}
