//! 関節の角度の時系列から出す角速度と、動かされる部品の速度。

use super::{JointChain, JointPose, JointTargets, ThermalJoint};
use sat_astro::math::Vec3;
use sat_astro::math::joint::{RigidMotion, align_angle, wrap_half_turn};

/// 範囲の反対の端への飛びを見分けるときの、角度の丸めの余裕 [rad]。
const JUMP_TOLERANCE: f64 = 1e-9;

/// 1 刻みの回転をこれ以下なら回っていないとみなす、角度の丸めの余裕 [rad]。
const STILL: f64 = 1e-9;

/// 関節 1 つの、サンプルごとの角速度。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct JointRates {
    /// 1 つ前のサンプルからの平均の角速度 [rad/s]（最初のサンプルは次と同じ値。サンプルが 1 つなら 0）
    pub(crate) rate: Vec<f64>,
    /// 範囲の反対の端へ飛んだ回数と、地上局を捉えて（または局を替えて）向き直した回数。飛びの速さは `max_rate` が無いと決まらないので、その刻みの `rate` は 0 にする
    pub(crate) jumps: usize,
}

/// 機体に対する部品の動き（角速度 [rad/s] と、点 `at` の速度の式の定数項）。
#[derive(Debug, Clone, Copy)]
pub(crate) struct PartVelocity {
    pub(crate) angular: Vec3,
    /// 機体座標の原点を部品と一緒に動く点とみなしたときの速度 [m/s]
    origin: Vec3,
}

impl PartVelocity {
    /// 部品と一緒に動く点 `p`（機体座標）の、機体に対する速度 [m/s]。
    pub(crate) fn at(&self, p: Vec3) -> Vec3 {
        self.origin + self.angular.cross(p)
    }
}

impl JointChain {
    /// 関節ごとの角速度。`samples` は（時刻 [s]、向ける相手）、`poses` は同じ列から [`JointChain::over`] が作った姿勢。
    pub(crate) fn rates(
        &self,
        samples: &[(f64, JointTargets)],
        poses: &[Vec<JointPose>],
    ) -> Vec<JointRates> {
        (0..self.joints.len())
            .map(|i| self.rates_of(i, samples, poses))
            .collect()
    }

    fn rates_of(
        &self,
        i: usize,
        samples: &[(f64, JointTargets)],
        poses: &[Vec<JointPose>],
    ) -> JointRates {
        let joint = &self.joints[i];
        let aims: Vec<_> = samples.iter().map(|(_, at)| at.aim(&joint.law)).collect();
        let ideal: Vec<Option<f64>> = aims
            .iter()
            .zip(poses)
            .map(|(aim, poses)| {
                let parent = self.parent_motion(i, poses);
                let aim = parent.rotation.rotate_inverse(aim.as_ref()?.direction);
                align_angle(joint.axis, joint.law.track()?, aim)
            })
            .collect();
        // 地上局を捉えた・替えた刻み。`max_rate` が無ければ向き直す速さは決まらない
        let acquired = |k: usize| {
            let station = |k: usize| aims[k].and_then(|a| a.station);
            joint.max_rate.is_none() && station(k).is_some() && station(k) != station(k - 1)
        };
        let mut out = JointRates {
            rate: vec![0.0; poses.len()],
            jumps: 0,
        };
        for k in 1..poses.len() {
            let dt = samples[k].0 - samples[k - 1].0;
            let turned = turned(joint, poses[k - 1][i].angle, poses[k][i].angle);
            let reacquired = acquired(k) && turned.abs() > STILL;
            if reacquired || jumped(joint, turned, ideal[k - 1], ideal[k]) {
                out.jumps += 1;
            } else if dt > 0.0 {
                out.rate[k] = turned / dt;
            }
        }
        if let Some(&second) = out.rate.get(1) {
            out.rate[0] = second;
        }
        out
    }

    /// 関節ごとの、姿勢の列 `poses`（[`JointChain::over`] の結果）の間に回った角度の大きさの合計 [rad]。往復は両方を、
    /// 範囲の反対の端への戻りも数える。1 刻みに [`STILL`] 以下の動きは丸めなので数えない（太陽を向いた機体の関節は 0）。
    pub(crate) fn travel(&self, poses: &[Vec<JointPose>]) -> Vec<f64> {
        let turned_by = |i: usize, joint: &ThermalJoint| -> f64 {
            poses
                .windows(2)
                .map(|w| turned(joint, w[0][i].angle, w[1][i].angle).abs())
                .filter(|&angle| angle > STILL)
                .sum()
        };
        let joints = self.joints.iter().enumerate();
        joints.map(|(i, j)| turned_by(i, j)).collect()
    }

    fn parent_motion(&self, i: usize, poses: &[JointPose]) -> RigidMotion {
        self.parents[i].map_or(RigidMotion::IDENTITY, |p| poses[p].motion)
    }

    /// 関節 `i` に付いた部品の、機体に対する動き。`rate_of` は関節の番号からその時刻の角速度を引く（取付の連鎖の親の動きも足す）。
    pub(crate) fn velocity(
        &self,
        i: usize,
        poses: &[JointPose],
        rate_of: impl Fn(usize) -> f64,
    ) -> PartVelocity {
        let mut sum = PartVelocity {
            angular: Vec3::ZERO,
            origin: Vec3::ZERO,
        };
        let mut next = Some(i);
        while let Some(j) = next {
            let (joint, parent) = (&self.joints[j], self.parent_motion(j, poses));
            // 軸は `JointChain::new` が零でないことを確かめている
            let axis = joint.axis.normalized().unwrap_or(Vec3::ZERO);
            let angular = parent.rotation.rotate(axis) * rate_of(j);
            sum.angular += angular;
            sum.origin -= angular.cross(parent.point(joint.pivot));
            next = self.parents[j];
        }
        sum
    }
}

/// 1 刻みに回った角度 [rad]。範囲があればその中だけを通り、無ければ近いほうの向き（[`SolarJointLaw::step`] と同じ）。
fn turned(joint: &ThermalJoint, from: f64, to: f64) -> f64 {
    match joint.range {
        Some(_) => to - from,
        None => wrap_half_turn(to - from),
    }
}

/// 角速度の上限が無い関節が、太陽の動きより大きく回ったか（範囲の端に止まっていて、反対の端へ飛んだ）。
/// 範囲に収めるだけなら、角度の変化は範囲が無いときの変化を超えない。
fn jumped(joint: &ThermalJoint, turned: f64, from: Option<f64>, to: Option<f64>) -> bool {
    let (None, Some(_), Some(from), Some(to)) = (joint.max_rate, joint.range, from, to) else {
        return false;
    };
    turned.abs() > wrap_half_turn(to - from).abs() + JUMP_TOLERANCE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::joint::SolarJointLaw;

    /// 90° に固定した腕の先で太陽を追う関節: 部品の点の速度が、姿勢から求めた位置の差分（中央差分）に一致する。
    #[test]
    fn the_velocity_of_a_chained_part_matches_its_displacement() {
        let joint = |id: &str, parent: Option<&str>, pivot, axis, law| ThermalJoint {
            id: id.to_owned(),
            parent: parent.map(str::to_owned),
            pivot,
            axis,
            law,
            range: None,
            max_rate: None,
            parts: vec![id.to_owned()],
        };
        let track = SolarJointLaw::SunTracking { track: Vec3::X };
        let joints = [
            joint(
                "ARM",
                None,
                Vec3::new(0.1, 0.0, 0.2),
                Vec3::Z,
                track.clone(),
            ),
            joint("TIP", Some("ARM"), Vec3::new(0.5, 0.3, 0.2), Vec3::Y, track),
        ];
        let chain = JointChain::new("Test", &joints, std::iter::empty()).unwrap();
        // 太陽を z まわりに 1 mrad/s で回しながら持ち上げる
        let samples: Vec<(f64, JointTargets)> = (0..3)
            .map(|k| {
                let t = f64::from(k);
                (
                    t,
                    Vec3::from_spherical(0.7 + 1e-3 * t, 0.3 + 5e-4 * t).into(),
                )
            })
            .collect();
        let poses = chain.over(samples.iter().copied());
        let rates = chain.rates(&samples, &poses);
        let written = Vec3::new(0.9, 0.4, -0.1);
        let at = |k: usize| poses[k][1].motion.point(written);
        let moved = (at(2) - at(0)) / 2.0;
        let velocity = chain
            .velocity(1, &poses[1], |i| {
                (rates[i].rate[1] + rates[i].rate[2]) / 2.0
            })
            .at(at(1));
        assert!(moved.norm() > 1e-4);
        assert!((moved - velocity).norm() < 1e-8, "{moved:?} {velocity:?}");
        assert!((rates[0].rate[1] - 1e-3).abs() < 1e-12);
        assert_eq!(rates[0].rate[0], rates[0].rate[1]);
    }
}
