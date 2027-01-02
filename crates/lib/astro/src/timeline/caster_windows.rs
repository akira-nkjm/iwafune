//! 時系列のサンプルから、影を落とした天体ごとの影の区間を取り出す（グラフの影の帯に使う）。

use super::{TimelineSample, UMBRA_LIMIT, Window, windows};
use crate::ephem::CentralBody;
use crate::orbit::Trajectory;
use serde::{Deserialize, Serialize};

/// 天体 1 つが落とした影の区間。端はサンプルの時刻（[`windows`] と同じ）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CasterWindows {
    /// 影を落とした天体
    pub caster: CentralBody,
    /// 軌道の中心天体の影か（偽なら、月の周回の地球や地球の周回の月のような、ほかの天体の影）
    pub central: bool,
    /// 半影と本影を含む区間（この天体による日照率が 1 未満）
    pub outer: Vec<Window>,
    /// 本影の区間（この天体による日照率が [`UMBRA_LIMIT`] 以下）
    pub umbra: Vec<Window>,
}

/// `orbit` の時系列 `samples` の影の区間を、影を落とした天体ごとに求める（中心天体が先）。
/// 期間の中で影を落とさなかった天体は含めない。**時系列に重ねる影の帯はこれだけが作る。**
pub fn caster_windows(orbit: &Trajectory, samples: &[TimelineSample]) -> Vec<CasterWindows> {
    let t: Vec<f64> = samples.iter().map(|s| s.t_s).collect();
    let of = |caster, central, light: fn(&TimelineSample) -> f64| {
        let below = |limit: fn(f64) -> bool| {
            let flags: Vec<bool> = samples.iter().map(|s| limit(light(s))).collect();
            windows(&t, &flags)
        };
        CasterWindows {
            caster,
            central,
            outer: below(|nu| nu < 1.0),
            umbra: below(|nu| nu <= UMBRA_LIMIT),
        }
    };
    let central = of(orbit.central(), true, |s| s.shadow.central);
    let extra = orbit
        .extra_shadow_caster()
        .map(|c| of(c, false, |s| s.shadow.caster));
    std::iter::once(central)
        .chain(extra)
        .filter(|w| !w.outer.is_empty())
        .collect()
}
