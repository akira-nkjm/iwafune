//! モードの並びで回す電力収支: 並び（1 周期分）を繰り返して解析期間を覆い、サンプルごとにその時刻のモードの
//! 負荷（日照中・日陰中、蝕の上書きは `mode_load` の評価のまま）と姿勢則の発電を使って電池を積分する。
//!
//! 時刻 `t` のモードは、並びの先頭からの経過を周期で割った余りが入る区間（`[始め, 終わり)`）のモード。
//! 並びの先頭は解析の開始、または蝕の出入り + オフセット（`sequence_timing.anchor`。最初の出入りに合わせ、以後は周期で繰り返す）。
//! 区間の境目はサンプルの刻みで丸める（刻みの間は線形補間）。刻みより短い区間には警告を出す。

use super::case::{balance, duty_of, mode_loads};
use super::context::mode_generation;
use super::timing::sequence_origin;
use super::{Context, EnergyBalanceCaseResult, EnergyBalanceEvaluation, EnergyBalanceInput};
use crate::power::battery::BatteryTrace;
use crate::spec::{
    AnalysisError, Channel, ChannelKind, Check, Verdict, ensure_positive, masked_time_mean,
    quantity_text, segment_at,
};
use sat_units::typed::{Power, Qty, Time};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// モードの並びの 1 区間。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EnergyBalanceSegment {
    pub mode: String,
    pub duration: Qty<Time>,
}

/// モードの並びで回した電力収支。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EnergyBalanceSequence {
    /// 使った並びの名前（無名の並びは None）
    #[serde(default)]
    pub name: Option<String>,
    /// 並びの 1 周期（区間の長さの合計）
    pub cycle: Qty<Time>,
    /// 並びの先頭の時刻（元期からの経過）。基準が無ければ解析の始め
    pub origin: Qty<Time>,
    /// 並びの区間（入力の順）
    pub segments: Vec<EnergyBalanceSegment>,
    /// 並びに沿って負荷と姿勢則を切り替えた収支（`id` は `sequence`）。
    /// `load_sunlit`・`load_eclipse` は日照中・日陰中のサンプルの平均、判定は並びに沿って回したときのもの
    pub balance: EnergyBalanceCaseResult,
}

/// 並びの ID と表示名。
const SEQUENCE_ID: &str = "sequence";
const SEQUENCE_LABEL: &str = "Mode sequence";
/// 並びの判定の括弧書き。
const SEQUENCE_BASIS: &str = "when run along the mode sequence";

/// モードの (日照中, 日陰中) の負荷と、その姿勢則での発電の合計・内訳。
struct ModeColumns {
    loads: (Qty<Power>, Qty<Power>),
    generation: Vec<f64>,
    channels: Vec<Channel>,
}

/// 区間の長さを検査し、1 周期の長さを返す。
pub(super) fn validate(input: &EnergyBalanceInput) -> Result<f64, AnalysisError> {
    let mut cycle = 0.0;
    for s in &input.sequence {
        ensure_positive("Mode sequence interval length", s.duration.value())?;
        cycle += s.duration.value();
    }
    Ok(cycle)
}

/// 並びで回す（並びが空なら None）。電池の積分（`trace`）も返す（時系列の逆算が刻みごとの増分を使う）。
pub(super) fn evaluate(
    ctx: &Context,
    average: bool,
) -> Result<Option<(EnergyBalanceSequence, BatteryTrace)>, AnalysisError> {
    let input = ctx.input;
    if input.sequence.is_empty() {
        return Ok(None);
    }
    let cycle = validate(input)?;
    let mut checks = Vec::new();
    let (origin, anchor_note) = sequence_origin(
        &ctx.profile.t,
        &ctx.profile.lit,
        input.sequence_timing.anchor.as_ref(),
    );
    if let Some(note) = anchor_note {
        checks.push(Check::new(
            "sequence_anchor",
            "Sequence anchor",
            Verdict::Warning,
            note,
        ));
    }
    let modes = mode_columns(ctx, &mut checks)?;
    let columns: Vec<&ModeColumns> = input
        .sequence
        .iter()
        .map(|s| &modes[s.mode.as_str()])
        .collect();
    let (load, generation, channels) = if average {
        averaged_samples(ctx, &columns, cycle)
    } else {
        sequence_samples(ctx, &columns, (origin, cycle), &mut checks)
    };
    let means = (lit_mean(ctx, &load, true), lit_mean(ctx, &load, false));
    let mixed = ctx.with_generation(generation);
    let (mut result, trace) = balance(
        &mixed,
        (SEQUENCE_ID, SEQUENCE_LABEL),
        means,
        load,
        checks,
        if average {
            "with firing and resting power averaged by duty"
        } else {
            SEQUENCE_BASIS
        },
        channels,
    );
    result.evaluation = EnergyBalanceEvaluation::Sequence;
    result.duty = duty_of(input, input.sequence.iter().map(|s| s.mode.as_str()));
    let sequence = EnergyBalanceSequence {
        name: input.sequence_timing.name.clone(),
        cycle: Qty::from_raw(cycle),
        origin: Qty::from_raw(origin),
        segments: input.sequence.clone(),
        balance: result,
    };
    Ok(Some((sequence, trace)))
}

/// 同じモードが複数の区間にあっても、負荷と発電の列は共有する。
fn mode_columns<'a>(
    ctx: &Context<'a>,
    checks: &mut Vec<Check>,
) -> Result<BTreeMap<&'a str, ModeColumns>, AnalysisError> {
    let mut modes = BTreeMap::new();
    for segment in &ctx.input.sequence {
        let mode = segment.mode.as_str();
        if let std::collections::btree_map::Entry::Vacant(entry) = modes.entry(mode) {
            let profile = ctx.profiles.mode(mode)?;
            entry.insert(ModeColumns {
                loads: mode_loads(ctx.input, mode, checks)?,
                generation: mode_generation(ctx, mode)?,
                channels: ctx.generation_channels(profile.as_deref().unwrap_or(ctx.profile)),
            });
        }
    }
    Ok(modes)
}

/// サンプルごとに区間を選び、その区間の負荷・発電・関節角を使う。
fn sequence_samples(
    ctx: &Context,
    columns: &[&ModeColumns],
    (origin, cycle): (f64, f64),
    checks: &mut Vec<Check>,
) -> (Vec<f64>, Vec<f64>, Vec<Channel>) {
    let step = ctx.input.timeline.sampling.step.value();
    for s in ctx
        .input
        .sequence
        .iter()
        .filter(|s| s.duration.value() < step)
    {
        checks.push(Check::new(
            "sequence_resolution",
            "Mode sequence resolution",
            Verdict::Warning,
            format!(
                "The {} interval ({}) is shorter than the analysis step ({}) and may be missed",
                s.mode,
                quantity_text::<Time>(s.duration.value()),
                quantity_text::<Time>(step),
            ),
        ));
    }
    let ends: Vec<f64> = ctx
        .input
        .sequence
        .iter()
        .scan(0.0, |end, s| {
            *end += s.duration.value();
            Some(*end)
        })
        .collect();
    let t = &ctx.profile.t;
    let selected: Vec<_> = t
        .iter()
        .filter_map(|tk| {
            segment_at(ends.iter().copied(), cycle, tk - origin).map(|index| columns[index])
        })
        .collect();
    let load = selected
        .iter()
        .zip(&ctx.profile.load_lit)
        .map(|(mode, &lit)| {
            if lit {
                mode.loads.0.value()
            } else {
                mode.loads.1.value()
            }
        })
        .collect();
    let generation = selected
        .iter()
        .enumerate()
        .map(|(k, mode)| mode.generation[k])
        .collect();
    let channels = columns[0]
        .channels
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, mut channel)| {
            channel.values = selected
                .iter()
                .enumerate()
                .map(|(k, mode)| mode.channels[i].values[k])
                .collect();
            channel
        })
        .collect();
    (load, generation, channels)
}

/// 噴射のデューティを各サンプルにかける。平均の運用には一つの関節角を割り当てられない。
fn averaged_samples(
    ctx: &Context,
    columns: &[&ModeColumns],
    cycle: f64,
) -> (Vec<f64>, Vec<f64>, Vec<Channel>) {
    let weighted: Vec<_> = ctx
        .input
        .sequence
        .iter()
        .zip(columns)
        .map(|(s, &mode)| (s.duration.value() / cycle, mode))
        .collect();
    let load = ctx
        .profile
        .load_lit
        .iter()
        .map(|&lit| {
            weighted
                .iter()
                .map(|(weight, mode)| {
                    weight
                        * if lit {
                            mode.loads.0.value()
                        } else {
                            mode.loads.1.value()
                        }
                })
                .sum()
        })
        .collect();
    let generation = (0..ctx.profile.t.len())
        .map(|k| {
            weighted
                .iter()
                .map(|(weight, mode)| weight * mode.generation[k])
                .sum()
        })
        .collect();
    let channels = columns[0]
        .channels
        .iter()
        .cloned()
        .enumerate()
        .filter(|(_, c)| c.kind == ChannelKind::PanelGeneration)
        .map(|(i, mut channel)| {
            channel.values = (0..ctx.profile.t.len())
                .map(|k| {
                    weighted
                        .iter()
                        .map(|(weight, mode)| weight * mode.channels[i].values[k])
                        .sum()
                })
                .collect();
            channel
        })
        .collect();
    (load, generation, channels)
}

/// 日照の負荷（`lit`）か蝕の負荷をかけている間の、負荷の時間平均（台形則、`crate::spec::masked_time_mean`。その時間が無ければ 0）。
fn lit_mean(ctx: &Context, load: &[f64], lit: bool) -> Qty<Power> {
    let mask: Vec<bool> = ctx.profile.load_lit.iter().map(|&l| l == lit).collect();
    Qty::from_raw(masked_time_mean(&ctx.profile.t, load, &mask).unwrap_or(0.0))
}
