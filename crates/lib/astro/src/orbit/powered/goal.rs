//! 推力つき伝播の目標量と、制御の刻みの中での到達判定。

use crate::math::Vec3;
use crate::state::OrbitState;
use core::f64::consts::PI;

/// どの量で目標に着いたかを見るか。
#[derive(Clone, Copy)]
pub(super) enum Goal {
    SemiMajorAxis(f64),
    Inclination(f64),
}

impl Goal {
    /// 制御の刻み内で目標に達した時刻を、刻みに対する割合で返す。
    pub(super) fn arrival_fraction(
        self,
        before: OrbitState,
        after: OrbitState,
        value: f64,
        next: f64,
        rising: bool,
    ) -> Option<f64> {
        let target = match self {
            Self::SemiMajorAxis(target) | Self::Inclination(target) => target,
        };
        if matches!(self, Self::Inclination(i) if i == 0.0 || i == PI) {
            return equatorial_arrival(
                before,
                after,
                (value - target).abs(),
                (next - target).abs(),
            );
        }
        let crossed = if rising {
            next >= target
        } else {
            next <= target
        };
        crossed.then(|| ((target - value) / (next - value)).clamp(0.0, 1.0))
    }
}

/// 傾斜角は赤道面を越えても同じ側へ戻る。面法線が 1 刻みで動いた角度を到達の分解能とし、
/// その範囲に入ったら水平成分を線形に内挿して、赤道面に最も近い時刻を選ぶ。
fn equatorial_arrival(
    before: OrbitState,
    after: OrbitState,
    distance: f64,
    next_distance: f64,
) -> Option<f64> {
    let a = before.orbit_normal();
    let b = after.orbit_normal();
    if distance.min(next_distance) > a.angle_to(b) {
        return None;
    }
    let horizontal = Vec3::new(a.x, a.y, 0.0);
    let change = Vec3::new(b.x - a.x, b.y - a.y, 0.0);
    let norm_sq = change.norm_squared();
    if norm_sq == 0.0 {
        return Some(1.0);
    }
    Some((-horizontal.dot(change) / norm_sq).clamp(0.0, 1.0))
}
