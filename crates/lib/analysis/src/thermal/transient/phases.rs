//! 内部発熱の区間（モードなど）を節点ごとの配列にし、時刻から引く。サーモスタットが働くかも区間ごと（モードごと）に決める。

use super::{DEFAULT_PHASE_DURATION_S, ThermalHeatPhase};
use crate::spec::{AnalysisError, Check, segment_at};
use crate::thermal::network::{Compiled, ThermalHeater, unit_counts};

/// 内部発熱の区間を節点ごとの配列にしたもの。
pub(super) struct Phases {
    /// (区間の終わり（周期の中の時刻）[s], 節点ごとの発熱 [W])
    pub(super) steps: Vec<(f64, Vec<f64>)>,
    /// 区間ごとの、ヒータの通電台数（0 はサーモスタットを切っている。`steps` と同じ順）
    units: Vec<Vec<u32>>,
    cycle_s: f64,
    zero: Vec<f64>,
    /// 発熱の区間が無いときの通電台数（全台）
    all_units: Vec<u32>,
    pub(super) checks: Vec<Check>,
}

impl Phases {
    pub(super) fn new(
        net: &Compiled,
        phases: &[ThermalHeatPhase],
        heaters: &[ThermalHeater],
    ) -> Result<Self, AnalysisError> {
        let mut steps = Vec::with_capacity(phases.len());
        let mut units = Vec::with_capacity(phases.len());
        let mut end = 0.0;
        let mut checks = Vec::new();
        for (i, p) in phases.iter().enumerate() {
            let duration = p.duration.map_or(DEFAULT_PHASE_DURATION_S, |d| d.value());
            if duration.is_nan() || duration <= 0.0 {
                return Err(AnalysisError::InvalidInput(format!(
                    "Heat interval {} must have a positive length",
                    p.label
                )));
            }
            end += duration;
            let mut loads = p.loads.clone();
            if let Some(mode) = &p.mode_loads {
                let (mode_loads, warnings) = mode.evaluate()?;
                loads.extend(mode_loads);
                checks.extend(warnings.into_iter().map(|mut check| {
                    check.key = format!("phase:{i}:{}", check.key);
                    check
                }));
            }
            steps.push((end, net.loads(&loads)?));
            units.push(unit_counts(
                heaters,
                p.mode_loads.as_ref().map(|l| &l.mode),
            )?);
        }
        Ok(Self {
            steps,
            units,
            checks,
            cycle_s: end,
            zero: vec![0.0; net.len()],
            all_units: heaters.iter().map(|h| h.count).collect(),
        })
    }

    /// 時刻 `t_s` の区間の添字（区間が無ければ `None`）。
    fn index_at(&self, t_s: f64) -> Option<usize> {
        if self.steps.is_empty() {
            return None;
        }
        segment_at(self.steps.iter().map(|(end, _)| *end), self.cycle_s, t_s)
    }

    /// 時刻 `t_s` の発熱。
    pub(super) fn at(&self, t_s: f64) -> &[f64] {
        self.index_at(t_s).map_or(&self.zero, |i| &self.steps[i].1)
    }

    /// 時刻 `t_s` のヒータの通電台数（0 はサーモスタットを切っている）。
    pub(super) fn units_at(&self, t_s: f64) -> &[u32] {
        self.index_at(t_s)
            .map_or(&self.all_units, |i| &self.units[i])
    }

    /// 区間 `(a, b)` の中にある、発熱の区間の切り替わりの時刻（昇順）。区間が 1 つ以下なら切り替わりは無い。
    pub(super) fn boundaries(&self, a: f64, b: f64) -> Vec<f64> {
        // 区間が 1 つなら周期の境界でも発熱は変わらない（極小の周期で境界を際限なく数えない）
        if self.steps.len() < 2 {
            return Vec::new();
        }
        let (first, last) = ((a / self.cycle_s).floor(), (b / self.cycle_s).floor());
        let mut out = Vec::new();
        let mut k = first;
        while k <= last {
            out.extend(
                self.steps
                    .iter()
                    .map(|(end, _)| k * self.cycle_s + end)
                    .filter(|t| *t > a && *t < b),
            );
            k += 1.0;
        }
        out
    }

    /// 周期で平均した発熱。
    pub(super) fn mean(&self) -> Vec<f64> {
        let mut out = self.zero.clone();
        let mut start = 0.0;
        for (end, q) in &self.steps {
            for (o, x) in out.iter_mut().zip(q) {
                *o += x * (end - start) / self.cycle_s;
            }
            start = *end;
        }
        out
    }
}
