//! 日照率の平坦な部分にも符号付きの幾何を使い、走査点の間の蝕とその境界を探す。

use super::{ShadowModel, cylinder_margin, disk_angles, occulter_behind_sun, sight_margin_m};
use crate::constants::R_SUN;
use crate::math::{Vec3, bisect, golden_section_max, golden_section_min};
use std::ops::Range;

/// 蝕の境界を二分法で詰める時刻幅 [s]。
pub const SHADOW_EDGE_TOL_S: f64 = 1e-6;
/// 影の走査の既定刻み [s]。
pub const SHADOW_STEP_S: f64 = 5.0;
/// 周期に比例する走査の刻みの分母。
pub const MAX_SHADOW_STEPS_PER_ORBIT: f64 = 1200.0;

/// 周期に合わせた影の走査の刻み [s]。
pub fn shadow_step_s(period_s: f64) -> f64 {
    SHADOW_STEP_S.max(period_s / MAX_SHADOW_STEPS_PER_ORBIT)
}

/// 影の連続区間。時刻は入力と同じ原点からの秒。
#[derive(Debug, Default)]
pub struct ShadowIntervals {
    /// 半影と本影を含む区間。
    pub outer: Vec<Range<f64>>,
    /// 本影だけの区間。
    pub umbra: Vec<Range<f64>>,
}

/// 中心天体または親の天体による外側・内側の接触を探す。
/// `positions` は同じ原点での機体・太陽・遮蔽天体の位置。走査は隣り合う極値を分離できる刻みで行う。
/// 極値を詰めてから境界を探すので、刻みより短い蝕も両側の境界を求められる。
pub fn shadow_intervals(
    times: &[f64],
    radius: f64,
    model: ShadowModel,
    positions: impl Fn(f64) -> (Vec3, Vec3, Vec3),
) -> ShadowIntervals {
    let margins = |t| {
        let (sat_m, sun_m, occ_m) = positions(t);
        // 太陽より奥の天体は日照率と同じく、太陽をさえぎれない（全日照）
        if occulter_behind_sun(sat_m, sun_m, occ_m, radius) {
            return [1.0; 2];
        }
        let (to_sun, to_occ, sat, sun) =
            (sun_m - sat_m, occ_m - sat_m, sat_m - occ_m, sun_m - occ_m);
        if model == ShadowModel::Cylindrical {
            let g = cylinder_margin(sat, sun, radius);
            return [g, g];
        }
        let (d_sun, d_occ) = (to_sun.norm(), to_occ.norm());
        if d_occ <= radius {
            return [-1.0; 2];
        }
        if d_sun <= R_SUN {
            return [1.0; 2];
        }
        let (a, b, c) = disk_angles(to_sun, to_occ, d_sun, d_occ, radius);
        [c - (a + b), c - (b - a)]
    };
    let grid: Vec<_> = times.iter().map(|&t| (t, margins(t))).collect();
    let outer = intervals(&grid, 0, |t| margins(t)[0]);
    let umbra = if model == ShadowModel::Cylindrical {
        outer.clone()
    } else {
        intervals(&grid, 1, |t| margins(t)[1])
    };
    ShadowIntervals { outer, umbra }
}

/// 観測者から目標への線分が球にさえぎられる区間（[`super::occulted_by`] が `true` の間）。
/// `positions` は同じ原点での観測者・目標・遮蔽天体の位置。走査より短い区間の扱いは [`shadow_intervals`] と同じ。
pub fn occultation_intervals(
    times: &[f64],
    radius: f64,
    positions: impl Fn(f64) -> (Vec3, Vec3, Vec3),
) -> Vec<Range<f64>> {
    let margin = |t| {
        let (observer_m, target_m, occ_m) = positions(t);
        sight_margin_m(occ_m, radius, observer_m, target_m)
    };
    let grid: Vec<_> = times.iter().map(|&t| (t, [margin(t); 2])).collect();
    intervals(&grid, 0, margin)
}

/// 走査点の極値の両隣と、期間の両端の区間を詰める。符号が戻る区間を分けてから二分法を使う。
fn intervals(
    grid: &[(f64, [f64; 2])],
    index: usize,
    margin: impl Fn(f64) -> f64,
) -> Vec<Range<f64>> {
    let mut points: Vec<_> = grid.iter().map(|&(t, g)| (t, g[index])).collect();
    let Some((first, rest)) = grid.split_first() else {
        return Vec::new();
    };
    let mut refine = |a, b, min| {
        points.push(if min {
            golden_section_min(&margin, a, b, SHADOW_EDGE_TOL_S, 100)
        } else {
            golden_section_max(&margin, a, b, SHADOW_EDGE_TOL_S, 100)
        });
    };
    if let Some(second) = rest.first() {
        refine(first.0, second.0, first.1[index] >= 0.0);
    }
    for w in grid.windows(3) {
        let [a, b, c] = [w[0].1[index], w[1].1[index], w[2].1[index]];
        if b <= a && b <= c && (b < a || b < c) {
            refine(w[0].0, w[2].0, true);
        } else if b >= a && b >= c && (b > a || b > c) {
            refine(w[0].0, w[2].0, false);
        }
    }
    if let [.., a, b] = grid {
        refine(a.0, b.0, b.1[index] >= 0.0);
    }
    points.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut start = (first.1[index] < 0.0).then_some(first.0);
    let mut out = Vec::new();
    for w in points.windows(2) {
        let [(a, ga), (b, gb)] = [w[0], w[1]];
        if (ga < 0.0) != (gb < 0.0)
            && let Some(t) = bisect(&margin, a, b, SHADOW_EDGE_TOL_S, 100)
        {
            if gb < 0.0 {
                start = Some(t);
            } else if let Some(s) = start.take() {
                out.extend((s < t).then_some(s..t));
            }
        }
    }
    if let (Some(s), Some(&(t, _))) = (start, points.last()) {
        out.extend((s < t).then_some(s..t));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_both_contacts_between_two_sunlit_scan_points() {
        // 円柱を速度 10 で直交する。半径 1 の円柱の中にいる時間は 2/10。
        let span = [0.0, 10.0];
        let result = shadow_intervals(&span, 1.0, ShadowModel::Cylindrical, |t| {
            (Vec3::new(-10.0, 10.0 * (t - 4.0), 0.0), Vec3::X, Vec3::ZERO)
        });
        assert_eq!(result.outer.len(), 1);
        let r = &result.outer[0];
        assert!((r.start - 3.9).abs() <= SHADOW_EDGE_TOL_S / 2.0);
        assert!((r.end - 4.1).abs() <= SHADOW_EDGE_TOL_S / 2.0);
        assert_eq!(result.outer, result.umbra);
    }

    /// 観測者は x = −10、目標は x = +20 で、どちらも原点の半径 1 の球の横を y 方向に速度 0.5 で通る（線分は x 軸に平行なまま動く）。
    /// さえぎられるのは |y| < 1 の間、つまり t = 30 ± 2（走査の刻み 20 より短い）。目標が球の手前（x = −5）なら、さえぎられない。
    #[test]
    fn a_sight_line_is_blocked_only_while_it_crosses_the_sphere() {
        let times = [0.0, 20.0, 40.0, 60.0];
        let at = |target_x: f64| {
            occultation_intervals(&times, 1.0, |t| {
                let y = 0.5 * (t - 30.0);
                (
                    Vec3::new(-10.0, y, 0.0),
                    Vec3::new(target_x, y, 0.0),
                    Vec3::ZERO,
                )
            })
        };
        let blocked = at(20.0);
        assert_eq!(blocked.len(), 1);
        assert!((blocked[0].start - 28.0).abs() <= SHADOW_EDGE_TOL_S);
        assert!((blocked[0].end - 32.0).abs() <= SHADOW_EDGE_TOL_S);
        assert!(at(-5.0).is_empty());
    }

    /// 太陽より奥の天体（衛星から見て、天体の手前の縁でも太陽までの距離以上）は、日照率と同じく蝕を作らない。
    /// 衛星は原点、太陽は +x の 1e11 m、半径 7e8 m の天体は +x の 2e11 m（太陽の奥）。天体の円盤は太陽を覆う向きにあるが、
    /// 手前の天体の場合（x = 5e10 m）は本影になる。
    #[test]
    fn a_body_behind_the_sun_makes_no_eclipse_interval() {
        let times = [0.0, 1.0];
        for model in [ShadowModel::Conical, ShadowModel::Cylindrical] {
            let at = |x: f64| {
                shadow_intervals(&times, 7.0e8, model, |_| {
                    (
                        Vec3::ZERO,
                        Vec3::new(1.0e11, 0.0, 0.0),
                        Vec3::new(x, 0.0, 0.0),
                    )
                })
            };
            let behind = at(2.0e11);
            assert!(
                behind.outer.is_empty() && behind.umbra.is_empty(),
                "{model:?}"
            );
            assert!(!at(5.0e10).outer.is_empty(), "{model:?}");
        }
    }
}
