//! 窓を含む正味電力と電池の積分。

use super::BaseMode;
use crate::power::battery::{self, BatteryTrace};
use sat_astro::timeline::cumulative_trapezoid;

/// 共通の時刻格子での結果と、窓の境界を含めた電池の増分と最小エネルギー。
pub(super) struct WindowTrace {
    pub(super) trace: BatteryTrace,
    pub(super) net_energy: Vec<f64>,
    pub(super) increments: Vec<[f64; 2]>,
    pub(super) minimum: f64,
    pub(super) minimum_over_span: f64,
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
        let start_index = indices[k - from];
        let minimum = integrated.minimum_from(start_index);
        let depleted = integrated.depleted_from(start_index);
        let minimum_over_span = integrated.minimum_from(0);
        let net_energy = cumulative_trapezoid(&times, &net);
        let trace = BatteryTrace {
            energy: indices.iter().map(|&i| integrated.energy[i]).collect(),
            delta_unclamped: indices
                .windows(2)
                .map(|w| integrated.delta_unclamped[w[0]..w[1]].iter().sum())
                .collect(),
            depleted,
            ..BatteryTrace::default()
        };
        WindowTrace {
            trace,
            net_energy: indices.iter().map(|&i| net_energy[i]).collect(),
            increments: integrated.step_increments,
            minimum,
            minimum_over_span,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::battery::EnergyBalanceBattery;
    use sat_units::typed::{Fraction, Qty};

    fn small_battery() -> EnergyBalanceBattery {
        EnergyBalanceBattery {
            capacity: Qty::from_raw(30.0),
            voltage: Qty::from_raw(8.0),
            charge_efficiency: None,
            discharge_efficiency: None,
            initial_soc: Some(0.5),
            dod_limit: Fraction::new(0.5),
            max_charge_power: None,
        }
    }

    fn window<'a>(base: &'a BaseMode, base_net: Vec<f64>, mode_net: Vec<f64>) -> Window<'a> {
        Window {
            base_net,
            mode_net,
            base,
            mode_load: &[0.0; 3],
            duration: 10.0,
        }
    }

    fn quiet_base() -> BaseMode {
        BaseMode {
            id: "BASE".to_owned(),
            load: vec![0.0; 3],
            generation: vec![0.0; 3],
        }
    }

    #[test]
    fn depletion_before_the_start_is_not_reported() {
        // 開始前の 20 s で -4 → +4 W: 15 J が刻みの中で空になるが、開始（20 s）より前
        let base = quiet_base();
        let w = window(&base, vec![-4.0, 4.0, 4.0], vec![4.0; 3]);
        let out = w.trace(&small_battery(), &[0.0, 20.0, 40.0], (0, 1));
        assert!(!out.trace.depleted);
    }

    #[test]
    fn depletion_after_the_start_is_reported() {
        // 開始までに満充電（30 J）になり、窓の 10 s に -10 W で空になる
        let base = quiet_base();
        let w = window(&base, vec![4.0; 3], vec![-10.0; 3]);
        let out = w.trace(&small_battery(), &[0.0, 20.0, 40.0], (0, 1));
        assert!(out.trace.depleted);
    }

    #[test]
    fn window_minimum_excludes_the_sample_before_start() {
        let battery = EnergyBalanceBattery {
            capacity: Qty::from_raw(100.0),
            voltage: Qty::from_raw(8.0),
            charge_efficiency: None,
            discharge_efficiency: None,
            initial_soc: Some(0.2),
            dod_limit: Fraction::new(0.5),
            max_charge_power: None,
        };
        let base = BaseMode {
            id: "BASE".to_owned(),
            load: vec![0.0; 3],
            generation: vec![2.0; 3],
        };
        let w = Window {
            base_net: vec![2.0; 3],
            mode_net: vec![-1.0; 3],
            base: &base,
            mode_load: &[1.0; 3],
            duration: 10.0,
        };
        let out = w.trace(&battery, &[0.0, 10.0, 20.0], (0, 1));
        // 開始までに 20 J 充電し、開始から 10 J 放電するので、開始以降の最小値は 30 J。
        assert!((out.minimum - 30.0).abs() < 1e-12, "{}", out.minimum);
    }
}
