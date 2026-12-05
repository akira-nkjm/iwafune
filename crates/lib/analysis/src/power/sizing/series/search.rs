//! 面積の二分法: 1 周の収支 ≥ 0 になる最小の面積。

use super::AREA_TOLERANCE;
use crate::power::energy_balance::{EnergyBalanceEvaluation, ScaledJudgement};
use crate::spec::AnalysisError;

/// 面積の上端を探すとき、初めの見積もり（SMAD の面積）を 2 倍にする回数の上限。
const MAX_DOUBLINGS: u32 = 40;

/// 二分法で見つけた最小の面積。
pub(super) struct Found {
    pub area: f64,
    pub margin: f64,
    pub evaluation: EnergyBalanceEvaluation,
    pub evaluations: u32,
}

/// 1 周の収支 ≥ 0 になる最小の面積 [m²]。`judge(a)` は面積 `a` での判定、`start` は初めの見積もり。
/// 収支は面積に対して増えるので、上端を 2 倍ずつ探してから二分法で詰める。
pub(super) fn minimum_area(
    judge: impl Fn(f64) -> Result<ScaledJudgement, AnalysisError>,
    start: f64,
) -> Result<Result<Found, String>, AnalysisError> {
    const NO_ORBIT: &str =
        "No complete orbit in the analysis span, so the per-orbit balance cannot be judged";
    let mut evaluations = 1;
    let zero = judge(0.0)?;
    if let Some(reason) = zero.duration_unavailable {
        return Ok(Err(reason));
    }
    let Some(m0) = zero.margin else {
        return Ok(Err(NO_ORBIT.into()));
    };
    if m0 >= 0.0 {
        return Ok(Ok(Found {
            area: 0.0,
            margin: m0,
            evaluation: zero.evaluation,
            evaluations,
        }));
    }
    let (mut lo, mut hi) = (0.0, if start > 0.0 { start } else { 1.0 });
    let mut best = loop {
        let j = judge(hi)?;
        evaluations += 1;
        match j.margin {
            None => return Ok(Err(NO_ORBIT.into())),
            Some(m) if m >= 0.0 => break (m, j.evaluation),
            Some(_) if evaluations > MAX_DOUBLINGS => {
                return Ok(Err(
                    "The per-orbit balance does not reach 0 even with more area".into(),
                ));
            }
            Some(_) => (lo, hi) = (hi, hi * 2.0),
        }
    };
    while hi - lo > AREA_TOLERANCE * hi {
        let mid = 0.5 * (lo + hi);
        let j = judge(mid)?;
        evaluations += 1;
        match j.margin {
            Some(m) if m >= 0.0 => (hi, best) = (mid, (m, j.evaluation)),
            _ => lo = mid,
        }
    }
    Ok(Ok(Found {
        area: hi,
        margin: best.0,
        evaluation: best.1,
        evaluations,
    }))
}
