//! 関節の駆動の時間・電力と寿命（`power.joint_drive`）。
//!
//! 姿勢則を持つモードごとに、太陽を追う関節（`[joint]`）が 1 日に回る量を軌道の時系列から求める。角度の則と角速度の上限は
//! 電源・熱と同じ（[`crate::joint`]）。
//!
//! - **駆動の電力は、関節を持つ部品のモードの状態で書く**（状態 [`DRIVING_STATE`] の消費電力と、モードでその状態にある時間の割合）。
//!   電力収支と熱はその状態をほかの機器と同じに数えるので、この解析は電力を足さない。書かれた時間の割合が、駆動が回るのに
//!   要る割合に足りるかだけを確かめる。
//! - 要る割合は `回った角度 / (max_rate × 時間)`（回っている間は `max_rate` で回るとみなす。`max_rate` が無ければ分からない）。
//! - ミッションの総回転数は `1 日の回転数 × ミッション期間`。基本のモード（`analysis.power.base_mode`）があればそのモードで、
//!   無ければ最もよく回るモードで期間のすべてを過ごすとする。定格（`rated_revolutions`）があれば余裕を判定する。
//! - 往復する関節は、行きと戻りの両方を回った角度に数える。`range` の反対の端への戻りも数える。

mod checks;

use crate::joint::{JointChain, JointLaws, ThermalJoint, check_law_ids};
use crate::modes::{ModeDef, StateValues, find_mode};
use crate::spec::{
    Analysis, AnalysisArea, AnalysisError, AnalysisKind, Check, System, is_sunlit, orbit_ranges,
    ratio_margin, time_fraction,
};
use sat_astro::constants::SECONDS_PER_DAY;
use sat_astro::timeline::{self, TimelineSpec};
use sat_units::typed::{Dimensionless, Fraction, Power, Qty, Time};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

/// 駆動が回っている状態の名前。sat-analysis は fune-model を見られないので値を持ち、`fune_model::builtin::STATE_JOINT_DRIVING` と
/// 一致することを projection のテストで確かめる。
pub const DRIVING_STATE: &str = "driving";

/// 関節の駆動の入力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointDriveInput {
    /// 関節（軸・向ける方向は、有効な形態の機体座標系。則はモードによらないもの）
    pub joints: Vec<ThermalJoint>,
    /// 関節を持つ部品の駆動の値（関節の無い ID は誤り。行の無い関節は値なし）
    pub drives: Vec<JointDrivePart>,
    /// 姿勢則を持つモード
    pub cases: Vec<JointDriveCase>,
    /// 状態の割り当て（関節を持つ部品の分だけでよい）
    pub modes: Vec<ModeDef>,
    /// ミッション期間を過ごすモード（省略・`cases` に無ければ最もよく回るモード）
    #[serde(default)]
    pub base_mode: Option<String>,
    /// ミッション期間（省略なら総回転数を出さない）
    #[serde(default)]
    pub mission_duration: Option<Qty<Time>>,
}

/// 関節を持つ部品の駆動の値。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointDrivePart {
    /// 関節を持つ部品
    pub id: String,
    /// 状態ごとの消費電力（書かれていなければ `None`）
    #[serde(default)]
    pub power: Option<StateValues<Power>>,
    /// 寿命の間に回れる総回転数の定格
    #[serde(default)]
    pub rated_revolutions: Option<Qty<Dimensionless>>,
}

/// 評価するモード 1 つ。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointDriveCase {
    /// モードの ID
    pub mode: String,
    pub timeline: TimelineSpec,
    /// このモードで `joints` と違う関節の則
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub joint_laws: JointLaws,
}

/// 関節の駆動の出力。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointDriveOutput {
    /// 関節ごとの総回転数と定格
    pub joints: Vec<JointDriveLife>,
    /// モードと関節ごとの、回る量と駆動の時間
    pub by_mode: Vec<JointDriveUse>,
    pub checks: Vec<Check>,
}

/// 関節 1 つの総回転数。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointDriveLife {
    /// 関節を持つ部品
    pub id: String,
    /// ミッション期間を過ごすとしたモード
    pub mode: String,
    /// そのモードでの 1 日の回転数
    pub revolutions_per_day: Qty<Dimensionless>,
    /// ミッション期間の総回転数（期間が無ければ `None`）
    pub mission_revolutions: Option<Qty<Dimensionless>>,
    pub rated_revolutions: Option<Qty<Dimensionless>>,
    /// 定格に対する余裕（定格か期間が無い、または回らなければ `None`）
    pub revolutions_margin: Option<Fraction>,
}

/// 1 つのモードでの関節 1 つの回る量と駆動の時間。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointDriveUse {
    pub mode: String,
    /// 関節を持つ部品
    pub joint: String,
    /// 1 日の回転数（往復の両方を数える）
    pub revolutions_per_day: Qty<Dimensionless>,
    /// 駆動が回っていなければならない時間の割合（`max_rate` が無く、回るなら `None`）
    pub drive_time_needed: Option<Fraction>,
    /// モードで状態 `driving` に書かれた時間の割合（蝕の上書きは日照の割合で重み付けする。割り当てが無ければ `None`）
    pub drive_time_written: Option<Fraction>,
    /// 書かれた時間の割合での、駆動の平均の消費電力（`driving` の値が無ければ `None`）
    pub mean_drive_power: Option<Qty<Power>>,
}

/// 関節の駆動の時間・電力と寿命。
pub struct JointDrive;

impl Analysis for JointDrive {
    const ID: &'static str = "power.joint_drive";
    const TITLE: &'static str = "関節の駆動の時間と寿命";
    const TITLE_EN: &'static str = "Joint drive time and life";
    const AREA: AnalysisArea = AnalysisArea::System(System::Power);
    const KIND: AnalysisKind = AnalysisKind::Steady;
    const DESCRIPTION: &'static str =
        "太陽を追う関節の、モードごとの回転数と駆動の時間、ミッション期間の総回転数と定格の比較";
    const DESCRIPTION_EN: &'static str = "Turns and drive time of the Sun-tracking joints per mode, and the turns over the mission against the rating";

    type Input = JointDriveInput;
    type Output = JointDriveOutput;

    fn run(input: &Self::Input) -> Result<Self::Output, AnalysisError> {
        validate(input)?;
        let mut by_mode = Vec::new();
        for case in &input.cases {
            by_mode.extend(uses(input, case)?);
        }
        let joints = driven(input)
            .into_iter()
            .filter_map(|id| life(input, id, &by_mode))
            .collect::<Vec<_>>();
        let checks = checks::all(input, &joints, &by_mode);
        Ok(JointDriveOutput {
            joints,
            by_mode,
            checks,
        })
    }
}

fn validate(input: &JointDriveInput) -> Result<(), AnalysisError> {
    let bad = |what: String| Err(AnalysisError::InvalidInput(what));
    let ids: BTreeSet<&str> = input.joints.iter().map(|j| j.id.as_str()).collect();
    let mut seen = BTreeSet::new();
    for d in &input.drives {
        if !ids.contains(d.id.as_str()) {
            return bad(format!("Joint drive {} has no joint", d.id));
        }
        if !seen.insert(&d.id) {
            return bad(format!("Duplicate joint drive {}", d.id));
        }
        let positive = |x: f64| x.is_finite() && x > 0.0;
        if d.rated_revolutions.is_some_and(|r| !positive(r.value())) {
            return bad(format!(
                "Joint drive {}: rated_revolutions must be positive",
                d.id
            ));
        }
    }
    if input
        .mission_duration
        .is_some_and(|d| !(d.value().is_finite() && d.value() > 0.0))
    {
        return bad("Mission duration must be positive".to_owned());
    }
    Ok(())
}

/// モード `case` で有効な則にした関節。
fn joints_in(input: &JointDriveInput, case: &JointDriveCase) -> Vec<ThermalJoint> {
    let law_of = |j: &ThermalJoint| case.joint_laws.get(&j.id).unwrap_or(&j.law).clone();
    input
        .joints
        .iter()
        .map(|j| ThermalJoint {
            law: law_of(j),
            ..j.clone()
        })
        .collect()
}

/// どれかのモードで太陽を追う関節（入力の順）。
fn driven(input: &JointDriveInput) -> Vec<&str> {
    let per_case: Vec<_> = input.cases.iter().map(|c| joints_in(input, c)).collect();
    input
        .joints
        .iter()
        .enumerate()
        .filter(|(i, _)| per_case.iter().any(|joints| joints[*i].is_driven()))
        .map(|(_, j)| j.id.as_str())
        .collect()
}

/// 1 つのモードの、どれかのモードで太陽を追う関節ごとの行。
fn uses(
    input: &JointDriveInput,
    case: &JointDriveCase,
) -> Result<Vec<JointDriveUse>, AnalysisError> {
    check_law_ids(
        &case.joint_laws,
        input.joints.iter().map(|j| j.id.as_str()),
        "Drive",
    )?;
    let mode = find_mode(&input.modes, &case.mode)?;
    let chain = JointChain::new("Drive", &joints_in(input, case), std::iter::empty())?;
    let samples = timeline::build_at_orbit_boundaries(&case.timeline)?;
    let suns = samples.iter().map(|s| (s.t_s, s.sun_dir_body()));
    let poses = chain.over(suns);
    let t: Vec<f64> = samples.iter().map(|s| s.t_s).collect();
    let lit: Vec<bool> = samples.iter().map(is_sunlit).collect();
    let ranges = orbit_ranges(&t, case.timeline.orbit().cycle());
    let sunlit = time_fraction(&t, &lit, &ranges).value();
    let span_s = t.last().zip(t.first()).map_or(0.0, |(b, a)| b - a);
    if span_s <= 0.0 {
        return Err(AnalysisError::InvalidInput(format!(
            "The time series of mode {} has no duration",
            case.mode
        )));
    }
    let travel = chain.travel(&poses);
    let mut rows = Vec::new();
    for id in driven(input) {
        let Some((joint, &turned)) = chain.joints().iter().zip(&travel).find(|(j, _)| j.id == id)
        else {
            continue;
        };
        let part = input.drives.iter().find(|d| d.id == id);
        let written = driving_fraction(mode, id, sunlit)?;
        let power = part
            .and_then(|d| d.power.as_ref())
            .and_then(|p| p.get(DRIVING_STATE));
        rows.push(JointDriveUse {
            mode: case.mode.clone(),
            joint: id.to_owned(),
            revolutions_per_day: Qty::from_raw(turned / TAU * SECONDS_PER_DAY / span_s),
            drive_time_needed: match joint.max_rate {
                _ if turned == 0.0 => Some(Fraction::new(0.0)),
                Some(rate) => Some(Fraction::new((turned / (rate.value() * span_s)).min(1.0))),
                None => None,
            },
            drive_time_written: written.map(Fraction::new),
            mean_drive_power: written
                .zip(power)
                .map(|(f, p)| Qty::from_raw(f * p.value())),
        });
    }
    Ok(rows)
}

/// モードで部品 `part` が状態 [`DRIVING_STATE`] にある時間の割合。蝕の上書きは、日照の割合 `sunlit` で重み付けする。
fn driving_fraction(mode: &ModeDef, part: &str, sunlit: f64) -> Result<Option<f64>, AnalysisError> {
    let in_state = |m: &ModeDef| -> Result<Option<f64>, AnalysisError> {
        let Some(a) = m.assignment(part) else {
            return Ok(None);
        };
        let fractions = a.fractions()?;
        let driving = fractions.iter().filter(|(s, _)| s == DRIVING_STATE);
        Ok(Some(driving.map(|(_, f)| f).sum()))
    };
    let (day, night) = (in_state(mode)?, in_state(&mode.in_eclipse())?);
    Ok(day
        .zip(night)
        .map(|(day, night)| day * sunlit + night * (1.0 - sunlit)))
}

/// 関節 `id` の総回転数と定格の余裕。基本のモードがあればその行、無ければ最もよく回る行（同じなら先のモード）を使う。
fn life(input: &JointDriveInput, id: &str, by_mode: &[JointDriveUse]) -> Option<JointDriveLife> {
    let rows = || by_mode.iter().filter(|u| u.joint == id);
    let base = rows().find(|u| input.base_mode.as_ref() == Some(&u.mode));
    let used = base.or_else(|| {
        rows().reduce(|a, b| {
            if b.revolutions_per_day.value() > a.revolutions_per_day.value() {
                b
            } else {
                a
            }
        })
    })?;
    let per_day = used.revolutions_per_day;
    let mission = input
        .mission_duration
        .map(|d| per_day.value() * d.value() / SECONDS_PER_DAY);
    let rated = input
        .drives
        .iter()
        .find(|d| d.id == id)
        .and_then(|d| d.rated_revolutions);
    Some(JointDriveLife {
        id: id.to_owned(),
        mode: used.mode.clone(),
        revolutions_per_day: per_day,
        mission_revolutions: mission.map(Qty::from_raw),
        rated_revolutions: rated,
        revolutions_margin: rated
            .zip(mission)
            .and_then(|(rated, used)| ratio_margin(rated.value(), used)),
    })
}

#[cfg(test)]
mod tests;
