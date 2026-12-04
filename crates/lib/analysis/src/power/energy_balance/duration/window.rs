//! 窓を含む正味電力と電池の積分。

use super::BaseMode;
use crate::power::battery::{self, BatteryTrace};
use sat_astro::timeline::cumulative_trapezoid;

/// 共通の時刻格子での結果と、窓の境界を含めた電池の増分と最小エネルギー。
pub(super) struct WindowTrace {
    pub(super) trace: BatteryTrace,
    pub(super) net_energy: Vec<f64>,
    pub(super) increments: Vec<f64>,
    pub(super) minimum: f64,
}

/// 正味電力の列（基本のモードと窓の中のモード）と、窓。
pub(super) struct Window<'a> {
    pub(super) base_net: Vec<f64>,
    pub(super) mode_net: Vec<f64>,
    pub(super) base: &'a BaseMode,
    pub(super) mode_load: &'a [f64],
    pub(super) duration: f64,
}

impl Window<'_> {
    /// 開始 `k` の窓にサンプル `j` が入るか。
    fn contains(&self, t: &[f64], k: usize, j: usize) -> bool {
        j >= k && t[j] < t[k] + self.duration
    }

    /// 窓の切り替え点を左右の電力で評価する。積分後に増分を共通の格子に戻す。
    pub(super) fn trace(
        &self,
        battery: &battery::EnergyBalanceBattery,
        t: &[f64],
        (from, k): (usize, usize),
    ) -> WindowTrace {
        let start = t[k];
        let end = start + self.duration;
        let mut times = Vec::with_capacity(t.len() - from + 3);
        let mut net = Vec::with_capacity(times.capacity());
        let mut indices = Vec::with_capacity(t.len() - from);
        for j in from..t.len() {
            let tj = t[j];
            if j == k {
                times.push(start);
                net.push(self.base_net[j]);
            }
            if j > k && t[j - 1] < end && tj >= end {
                let a = j - 1;
                let w = (end - t[a]) / (tj - t[a]);
                let at_end = |p: &[f64]| p[a] + (p[j] - p[a]) * w;
                times.extend([end, end]);
                net.extend([at_end(&self.mode_net), at_end(&self.base_net)]);
            }
            indices.push(times.len());
            times.push(tj);
            net.push(if self.contains(t, k, j) {
                self.mode_net[j]
            } else {
                self.base_net[j]
            });
        }
        let integrated = battery::simulate(battery, &times, &net);
        let minimum = integrated
            .energy
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min);
        let net_energy = cumulative_trapezoid(&times, &net);
        let trace = BatteryTrace {
            energy: indices.iter().map(|&i| integrated.energy[i]).collect(),
            delta_unclamped: indices
                .windows(2)
                .map(|w| integrated.delta_unclamped[w[0]..w[1]].iter().sum())
                .collect(),
            depleted: integrated.depleted,
            ..BatteryTrace::default()
        };
        WindowTrace {
            trace,
            net_energy: indices.iter().map(|&i| net_energy[i]).collect(),
            increments: integrated.delta_unclamped,
            minimum,
        }
    }

    pub(super) fn load(&self, t: &[f64], k: usize, j: usize) -> f64 {
        if self.contains(t, k, j) {
            self.mode_load[j]
        } else {
            self.base.load[j]
        }
    }
}
