//! 関節の駆動が機体に及ぼす角運動量と反トルク。
//!
//! 駆動が部品を回すと、部品は機体に対して角運動量 `h` を持つ。外からのトルクではないので系の合計は変わらず、姿勢を保つには
//! ホイールの組が `−h` を持つ。`h` が変わる間、機体は反トルク `−dh/dt`（機体座標系）を受け、ホイールが打ち消す。
//!
//! `h = Σ [I_i·ω_i + m_i (r_i − r_cm) × v_i]`（動く部品の和。`I_i` は部品の重心まわりの慣性、`ω_i`・`v_i` は機体に対する角速度と速度、
//! `r_cm` はその時刻の全体の重心）。重心が機体の中で動く分は `Σ m_i (r_i − r_cm) = 0` なので効かない。
//!
//! - 角度と角速度の上限は電源・熱と同じ関節の則（[`crate::joint`]）。角速度は 1 つ前のサンプルからの平均。
//! - 駆動の加速の時間は入力に無いので、反トルクは時系列の基本の刻み Δt にわたる平均 `−(h(t) − h(t − Δt))/Δt` とする（蝕や周回の境界に
//!   足した短い間隔では割らない）。
//! - 機体の角速度と、角度で変わる慣性との積は含めない（機体の角運動量 I·ω を一定とみなすのと同じ扱い）。

use crate::joint::{JointChain, JointPose, JointRates, JointTargets, ThermalJoint};
use crate::spec::{AnalysisError, Check, Verdict, quantity_text};
use crate::structure::mass_properties::{MassPropertiesItem, mass_properties};
use sat_astro::math::Vec3;
use sat_astro::timeline::TimelineSample;
use sat_units::typed::{AngularMomentum, AngularVelocity, Qty, Time, Torque, TorqueKind};
use serde::{Deserialize, Serialize};

/// 駆動で動く部品の質量と関節。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RwUnloadingJointInput {
    /// 質量を持つ全部品（機体座標系。関節をどれも角度 0 に置いた姿勢）。動かない部品は重心にだけ効く
    pub items: Vec<MassPropertiesItem>,
    /// 部品を動かす関節（`fixed` も含む。部品との対応は `parts`）
    pub joints: Vec<ThermalJoint>,
}

/// 関節の駆動の結果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RwUnloadingJointDrive {
    /// 動く部品の、機体に対する角運動量の大きさの最大。この分をホイールの容量から空けておく
    pub peak_momentum: Qty<AngularMomentum>,
    /// 駆動の反トルクの大きさの最大（時系列の基本の刻み `averaged_over` の平均）
    #[serde(serialize_with = "sat_units::typed::TorqueKind::serialize")]
    pub peak_torque: Qty<Torque>,
    /// 反トルクを平均した時間（時系列の基本の刻み）
    pub averaged_over: Qty<Time>,
    /// 太陽を追う関節ごとの角速度
    pub joints: Vec<RwUnloadingJointRate>,
}

/// 関節 1 つの角速度。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RwUnloadingJointRate {
    /// 関節を持つ部品の ID
    pub id: String,
    /// 角速度の大きさの最大（サンプルの間の平均）
    pub peak_rate: Qty<AngularVelocity>,
    /// 角速度の上限が無いため計算から外した、範囲の反対の端への戻りの回数
    pub jumps: usize,
}

/// サンプルごとの駆動の角運動量と反トルク（機体座標系、SI）。
pub(super) struct DriveTrace {
    /// 動く部品の、機体に対する角運動量 [N·m·s]
    pub(super) momentum: Vec<Vec3>,
    /// 機体が受ける反トルク [N·m]
    pub(super) reaction: Vec<Vec3>,
    joints: Vec<RwUnloadingJointRate>,
    step_s: f64,
}

impl DriveTrace {
    pub(super) fn build(
        input: &RwUnloadingJointInput,
        samples: &[TimelineSample],
        step: Qty<Time>,
    ) -> Result<Self, AnalysisError> {
        let chain = JointChain::new("Drive", &input.joints, std::iter::empty())?;
        let targets: Vec<(f64, JointTargets)> = samples.iter().map(|s| (s.t_s, s.into())).collect();
        let poses = chain.over(targets.iter().copied());
        let rates = chain.rates(&targets, &poses);
        // 質量と外形の誤りはここで報告する。全体の質量は角度によらない
        let total = mass_properties(&input.items)?.total_mass.value();
        let momentum: Vec<Vec3> = poses
            .iter()
            .enumerate()
            .map(|(k, poses)| momentum_at(&input.items, total, &chain, poses, &rates, k))
            .collect();
        let step_s = step.value();
        let reaction = targets
            .iter()
            .zip(&momentum)
            .map(|((t, _), &h)| (momentum_before(&targets, &momentum, t - step_s) - h) / step_s)
            .collect();
        let joints = chain
            .joints()
            .iter()
            .zip(&rates)
            .filter(|(j, _)| j.is_driven())
            .map(|(j, r)| RwUnloadingJointRate {
                id: j.id.clone(),
                peak_rate: Qty::from_raw(r.rate.iter().map(|x| x.abs()).fold(0.0, f64::max)),
                jumps: r.jumps,
            })
            .collect();
        Ok(Self {
            momentum,
            reaction,
            joints,
            step_s,
        })
    }

    pub(super) fn summary(&self) -> RwUnloadingJointDrive {
        let peak = |v: &[Vec3]| v.iter().map(|x| x.norm()).fold(0.0, f64::max);
        RwUnloadingJointDrive {
            peak_momentum: Qty::from_raw(peak(&self.momentum)),
            peak_torque: Qty::from_raw(peak(&self.reaction)),
            averaged_over: Qty::from_raw(self.step_s),
            joints: self.joints.clone(),
        }
    }
}

/// 時刻 `t` [s] の角運動量（サンプルの間は線形補間、最初のサンプルより前は最初の値）。
fn momentum_before(samples: &[(f64, JointTargets)], momentum: &[Vec3], t: f64) -> Vec3 {
    match samples.partition_point(|(at, _)| *at <= t) {
        0 => momentum[0],
        next if next == samples.len() => momentum[next - 1],
        next => {
            let (from, to) = (samples[next - 1].0, samples[next].0);
            let (a, b) = (momentum[next - 1], momentum[next]);
            a + (b - a) * ((t - from) / (to - from))
        }
    }
}

/// サンプル `k` の、動く部品の機体に対する角運動量 [N·m·s]（全体の重心まわり、機体座標系）。
fn momentum_at(
    items: &[MassPropertiesItem],
    total_mass: f64,
    chain: &JointChain,
    poses: &[JointPose],
    rates: &[JointRates],
    k: usize,
) -> Vec3 {
    let posed: Vec<(Option<usize>, MassPropertiesItem)> = items
        .iter()
        .map(|it| {
            let joint = chain.joint_of(&it.id);
            (
                joint,
                joint.map_or_else(|| it.clone(), |j| it.moved(&poses[j].motion)),
            )
        })
        .collect();
    let com = posed.iter().fold(Vec3::ZERO, |sum, (_, it)| {
        sum + it.position * it.total_mass()
    }) / total_mass;
    posed
        .iter()
        .filter_map(|(joint, it)| Some(((*joint)?, it)))
        .fold(Vec3::ZERO, |h, (j, it)| {
            let velocity = chain.velocity(j, poses, |i| rates[i].rate[k]);
            let spin = it.inertia_about(it.position).mul_vec(velocity.angular);
            let orbit = (it.position - com).cross(velocity.at(it.position)) * it.total_mass();
            h + spin + orbit
        })
}

/// 駆動の扱いの注意（`key = "joint_drive"`）。
pub(super) fn check(d: &RwUnloadingJointDrive) -> Check {
    let joints: Vec<String> = d
        .joints
        .iter()
        .map(|j| {
            format!(
                "{} (up to {})",
                j.id,
                quantity_text::<AngularVelocity>(j.peak_rate.value())
            )
        })
        .collect();
    let mut detail = format!(
        "The wheels also carry the momentum of the parts that the joint drives turn: {}. It takes up to {} of momentum and {} of torque (averaged over the time step, {})",
        joints.join(", "),
        quantity_text::<AngularMomentum>(d.peak_momentum.value()),
        quantity_text::<TorqueKind>(d.peak_torque.value()),
        quantity_text::<Time>(d.averaged_over.value()),
    );
    let jumping: Vec<&str> = d
        .joints
        .iter()
        .filter(|j| j.jumps > 0)
        .map(|j| j.id.as_str())
        .collect();
    if !jumping.is_empty() {
        detail.push_str(&format!(
            ". Sudden turns of {} (the return to the other end of its range, or the turn to a ground station that comes into view) are not counted, because without a max_rate their speed is unknown",
            jumping.join(", ")
        ));
    }
    Check::new("joint_drive", "Joint drive reaction", Verdict::Ok, detail)
}

#[cfg(test)]
mod tests;
