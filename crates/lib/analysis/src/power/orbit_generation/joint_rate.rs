//! 関節の駆動の角速度の上限のために太陽に追い付けない時間の割合と、そのための発電の減少。
//! 減少は、上限の無い（いつも追い付く）同じ関節で計算し直した軌道平均との差。

use super::OrbitGenerationInput;
use crate::power::solar::{SolarLife, SolarProfile};
use crate::spec::{orbit_mean, time_fraction};
use sat_astro::timeline::TimelineSample;
use sat_units::typed::{Angle, AngularVelocity, Fraction, Power, Qty};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// 追い付いていないとみなす、則の求める角度との差 [rad]（丸め誤差を数えないための値）。
const LAG_EPSILON: f64 = 1e-9;

/// 角速度の上限のある関節の、追い付けない時間と発電の減少。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OrbitGenerationJointRate {
    /// 上限が無いときの軌道平均の発電（`life`）
    pub unlimited_orbit_average: Qty<Power>,
    /// 上限による軌道平均の発電の減少（`life`。上限が無いとき − 上限があるとき）
    pub orbit_average_loss: Qty<Power>,
    /// 上限が無いときの軌道平均に対する減少の割合
    pub loss_fraction: Fraction,
    /// 上限のある太陽追尾の関節ごと
    pub by_joint: Vec<OrbitGenerationJointLag>,
}

/// 関節 1 つの、追い付けない時間。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OrbitGenerationJointLag {
    /// 関節を持つ部品の ID
    pub id: String,
    /// 駆動の角速度の上限
    pub max_rate: Qty<AngularVelocity>,
    /// 追い付いていない時間の割合（0〜1、回り切った周回。蝕の間も数える）
    pub lagging_fraction: Fraction,
    /// 則の求める角度までの差の最大（全サンプル）
    pub max_lag: Qty<Angle>,
}

/// 上限のある太陽追尾の関節が無ければ `None`。どの関節も遅れなければ、計算し直さずに減少を 0 とする。
pub(super) fn report(
    input: &OrbitGenerationInput,
    samples: &[TimelineSample],
    profile: &SolarProfile,
    ranges: &[Range<usize>],
    life: SolarLife,
    orbit_average: f64,
) -> Option<OrbitGenerationJointRate> {
    let by_joint: Vec<OrbitGenerationJointLag> = input
        .array
        .joints
        .iter()
        .zip(&profile.joints)
        .filter_map(|(joint, trace)| {
            let lagging: Vec<bool> = trace.lag.iter().map(|&l| l > LAG_EPSILON).collect();
            Some(OrbitGenerationJointLag {
                id: joint.id.clone(),
                max_rate: joint.tracking_rate()?,
                lagging_fraction: time_fraction(&profile.t, &lagging, ranges),
                max_lag: Qty::from_raw(trace.lag.iter().copied().fold(0.0, f64::max)),
            })
        })
        .collect();
    if by_joint.is_empty() {
        return None;
    }
    let unlimited = if by_joint.iter().all(|j| j.max_lag.value() <= LAG_EPSILON) {
        orbit_average
    } else {
        let ideal = SolarProfile::build(
            &input.array.without_rate_limits(),
            samples,
            profile.albedo.as_ref(),
        );
        orbit_mean(&ideal.t, &ideal.total(life), ranges)
    };
    let loss = unlimited - orbit_average;
    Some(OrbitGenerationJointRate {
        unlimited_orbit_average: Qty::from_raw(unlimited),
        orbit_average_loss: Qty::from_raw(loss),
        loss_fraction: Fraction::new(if unlimited > 0.0 {
            loss / unlimited
        } else {
            0.0
        }),
        by_joint,
    })
}
