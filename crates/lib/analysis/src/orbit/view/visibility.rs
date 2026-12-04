//! 表示する軌道の期間で可視の解析を実行する。

use crate::comm::{Visibility, VisibilityInput, VisibilityOutput};
use crate::spec::{Analysis, AnalysisError, daily_sampling};
use sat_astro::ground::GroundStation;
use sat_astro::orbit::Trajectory;
use sat_units::typed::Qty;

/// 表示に使った期間での局ごとの可視。探索の刻みは日ごとの可視解析と同じ。
pub fn viewer_visibility(
    orbit: &Trajectory,
    span_s: f64,
    stations: &[GroundStation],
) -> Result<VisibilityOutput, AnalysisError> {
    let mut sampling = daily_sampling(orbit.clone());
    sampling.span = Qty::from_raw(span_s);
    sampling.step = Qty::from_raw(sampling.step.value().min(span_s));
    Visibility::run(&VisibilityInput {
        sampling,
        stations: stations.to_vec(),
    })
}
