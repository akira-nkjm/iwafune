//! 2 つの物の相対の位置が複数の関節で決まる組を、関節を同時に動かして調べる（干渉と円錐の遮りが共有する）。
//!
//! 関節ごとの走査は、ほかの関節を書かれた姿勢に置く。ここは、組の相対の位置を変える関節の角度をすべて組み合わせる。
//!
//! - **組ごとの関節**: 2 つの物を両方とも動かす関節は、相対の位置を変えない（取付の連鎖で必ず外側にある）ので除く。残りが
//!   1 つ以下の組は、関節ごとの走査がそのまま答えなので調べない。
//! - **連鎖**: 物を動かす関節は、内側（物に近いほう）から並べ、子の運動に親の運動を重ねる（[`RigidMotion::under`]）。
//! - **角度**: 関節ごとの走査と同じ格子。`fixed` の関節は書かれた角度だけ。直積が [`MAX_COMBINATIONS`] を超える組は、
//!   角度を間引き、見つかった最悪の姿勢から関節を 1 つずつ元の格子の全角度へ動かして探し直す。

use super::joint_range::{
    JointAngle, MAX_COMBINATIONS, SweptJoint, combination_step_text, thinned, thinning,
};
use sat_astro::math::Vec3;
use sat_astro::math::joint::RigidMotion;
use sat_units::typed::{Angle, Qty};
use serde::{Deserialize, Serialize};

/// 良くなったとみなす相対の幅（丸め誤差で最悪の角度が動かないように）。
const TIE: f64 = 1e-12;

/// 探し直しの繰り返しの上限（ふつうは数回で止まる）。
const MAX_PASSES: usize = 20;

/// 複数の関節を同時に動かした走査の概要（出力に残す）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JointPairCombination {
    /// 組の相対の位置が 2 つ以上の関節で決まり、互いに届きうる組の数
    pub pairs: u32,
    /// 判定した姿勢の数（全組の合計）
    pub samples: u32,
    /// 組み合わせの格子の刻み（最も粗い組）
    pub angle_step: Qty<Angle>,
    /// 関節が多すぎて、組み合わせを調べなかった組の数
    pub unsearched_pairs: u32,
}

impl JointPairCombination {
    /// 判定文の後半（調べた範囲と刻み）。`what` は比べた組の名前（英文）。
    pub fn text(&self, what: &str) -> String {
        let mut out = if self.pairs == 0 {
            format!("No {what} that can meet depends on more than one joint")
        } else {
            format!(
                "The {} {what} that can meet and depend on more than one joint were judged with their joints moved together, in {} poses. {}",
                self.pairs,
                self.samples,
                combination_step_text(self.angle_step.value())
            )
        };
        if self.unsearched_pairs > 0 {
            out.push_str(&format!(
                ". {} more depend on too many joints and were judged one joint at a time only",
                self.unsearched_pairs
            ));
        }
        out
    }
}

/// 組の 2 つの物を動かす関節の並び（内側から。共通の関節は除く）。
type Chains = [Vec<usize>; 2];

/// 組 1 つの最悪の姿勢。
pub(super) struct Worst<T> {
    pub value: T,
    pub angles: Vec<JointAngle>,
}

/// 走査する関節（値が不正で角度を作れない関節は、関節ごとの走査が報告するので、ここでは書かれた姿勢のままにする）。
pub(super) struct JointPairs<'a> {
    joints: Vec<(&'a SweptJoint, Vec<f64>)>,
    summary: JointPairCombination,
}

/// 物の姿勢 1 つ: 関節ごとの角度の添字（連鎖の順）と、動かした物。
struct State<S> {
    at: Vec<usize>,
    shape: S,
}

impl<'a> JointPairs<'a> {
    pub fn new(joints: &'a [SweptJoint]) -> Self {
        Self {
            joints: joints
                .iter()
                .filter_map(|j| Some((j, j.samples().ok()??.angles)))
                .collect(),
            summary: JointPairCombination {
                pairs: 0,
                samples: 0,
                angle_step: Qty::from_raw(0.0),
                unsearched_pairs: 0,
            },
        }
    }

    /// 走査の概要。
    pub fn into_summary(self) -> JointPairCombination {
        self.summary
    }

    /// 物 `id` を動かす関節（内側から）。外側の関節は内側の関節を持つ部品も動かす。
    fn chain(&self, id: &str) -> Vec<usize> {
        let mut out: Vec<usize> = (0..self.joints.len())
            .filter(|&k| self.joints[k].0.moves_part(id))
            .collect();
        let depth = |k: &usize| {
            let inner = &self.joints[*k].0.id;
            out_movers(&self.joints, inner)
        };
        out.sort_by_key(|k| std::cmp::Reverse(depth(k)));
        out
    }

    /// 物 `a` と `b` の相対の位置を変える関節。合わせて 2 つ以上なければ `None`。
    pub fn chains(&self, a: &str, b: &str) -> Option<Chains> {
        let (ca, cb) = (self.chain(a), self.chain(b));
        let only = |x: &[usize], y: &[usize]| -> Vec<usize> {
            x.iter().copied().filter(|k| !y.contains(k)).collect()
        };
        let out = [only(&ca, &cb), only(&cb, &ca)];
        (out[0].len() + out[1].len() > 1).then_some(out)
    }

    /// 物を包む球が、連鎖の関節で動いて届く全域を包む球。
    pub fn reach(&self, chain: &[usize], ball: (Vec3, f64)) -> (Vec3, f64) {
        reach(chain.iter().map(|&k| self.joints[k].0), ball)
    }

    /// 角度の添字の組での運動（内側から重ねる）。
    fn motion(&self, chain: &[usize], at: &[usize]) -> Option<RigidMotion> {
        chain
            .iter()
            .zip(at)
            .map(|(&k, &i)| self.joints[k].0.motion(self.joints[k].1[i]))
            .reduce(|child, parent| child.under(parent))
    }

    /// 連鎖の角度のすべての組み合わせに置いた物。
    fn states<S>(
        &self,
        chain: &[usize],
        stride: usize,
        place: &impl Fn(Option<&RigidMotion>) -> S,
    ) -> Vec<State<S>> {
        let mut all = vec![Vec::new()];
        for &k in chain {
            let angles = thinned(self.joints[k].1.len(), stride);
            all = all
                .iter()
                .flat_map(|at: &Vec<usize>| {
                    angles
                        .iter()
                        .map(|&i| at.iter().copied().chain([i]).collect())
                })
                .collect();
        }
        all.into_iter()
            .map(|at| State {
                shape: place(self.motion(chain, &at).as_ref()),
                at,
            })
            .collect()
    }

    /// 組 1 つを、関節を同時に動かして判定し、最悪の姿勢を返す（どの姿勢でも当たらなければ `None`）。
    /// `place` は物を運動で動かし（`None` は書かれた姿勢）、`judge` は当たれば（悪いほど大きい値, 結果）を返す。
    pub fn worst<A, B, T>(
        &mut self,
        [a, b]: &Chains,
        place_a: impl Fn(Option<&RigidMotion>) -> A,
        place_b: impl Fn(Option<&RigidMotion>) -> B,
        judge: impl Fn(&A, &B) -> Option<(f64, T)>,
    ) -> Option<Worst<T>> {
        let lens: Vec<usize> = a.iter().chain(b).map(|&k| self.joints[k].1.len()).collect();
        let Some(stride) = thinning(&lens, MAX_COMBINATIONS) else {
            self.summary.unsearched_pairs += 1;
            return None;
        };
        let mut best: Option<(f64, T, Vec<usize>, Vec<usize>)> = None;
        let mut samples = 0_u32;
        let mut visit = |sa: &State<A>, sb: &State<B>, best: &mut Option<_>| {
            samples = samples.saturating_add(1);
            let Some((score, value)) = judge(&sa.shape, &sb.shape) else {
                return;
            };
            let better = |b: &(f64, T, Vec<usize>, Vec<usize>)| {
                score > b.0 + TIE * (score.abs() + b.0.abs())
            };
            if best.as_ref().is_none_or(better) {
                *best = Some((score, value, sa.at.clone(), sb.at.clone()));
            }
        };
        let (states_a, states_b) = (
            self.states(a, stride, &place_a),
            self.states(b, stride, &place_b),
        );
        for sa in &states_a {
            for sb in &states_b {
                visit(sa, sb, &mut best);
            }
        }
        for _ in 0..MAX_PASSES {
            let Some(before) = best.as_ref().map(|b| (b.2.clone(), b.3.clone())) else {
                break;
            };
            if stride == 1 {
                break;
            }
            for (side, chain) in [a, b].into_iter().enumerate() {
                for (slot, &k) in chain.iter().enumerate() {
                    for i in 0..self.joints[k].1.len() {
                        let Some((_, _, at_a, at_b)) = best.as_ref() else {
                            break;
                        };
                        let mut at = [at_a.clone(), at_b.clone()];
                        at[side][slot] = i;
                        let [at_a, at_b] = at;
                        let sa = State {
                            shape: place_a(self.motion(a, &at_a).as_ref()),
                            at: at_a,
                        };
                        let sb = State {
                            shape: place_b(self.motion(b, &at_b).as_ref()),
                            at: at_b,
                        };
                        visit(&sa, &sb, &mut best);
                    }
                }
            }
            if best
                .as_ref()
                .is_some_and(|b| (&b.2, &b.3) == (&before.0, &before.1))
            {
                break;
            }
        }
        self.record(&[a, b], stride, samples);
        let (_, value, at_a, at_b) = best?;
        let angles = a.iter().zip(&at_a).chain(b.iter().zip(&at_b));
        Some(Worst {
            value,
            angles: angles
                .map(|(&k, &i)| JointAngle {
                    joint: self.joints[k].0.id.clone(),
                    angle: Qty::from_raw(self.joints[k].1[i]),
                })
                .collect(),
        })
    }

    /// 判定した組の数・姿勢の数・刻みを概要に足す。
    fn record(&mut self, chains: &[&Vec<usize>], stride: usize, samples: u32) {
        let step = chains
            .iter()
            .flat_map(|c| c.iter())
            .flat_map(|&k| {
                let angles = &self.joints[k].1;
                let at = thinned(angles.len(), stride);
                at.windows(2)
                    .map(|w| angles[w[1]] - angles[w[0]])
                    .collect::<Vec<_>>()
            })
            .fold(self.summary.angle_step.value(), f64::max);
        self.summary.angle_step = Qty::from_raw(step);
        self.summary.pairs = self.summary.pairs.saturating_add(1);
        self.summary.samples = self.summary.samples.saturating_add(samples);
    }
}

/// 部品 `id` を動かす関節の数（取付の連鎖での深さ）。
fn out_movers(joints: &[(&SweptJoint, Vec<f64>)], id: &str) -> usize {
    joints.iter().filter(|(j, _)| j.moves_part(id)).count()
}

/// 物を包む球（中心・半径）が、関節の並び `chain`（内側から）で動いて届く全域を包む球。
fn reach<'j>(chain: impl Iterator<Item = &'j SweptJoint>, ball: (Vec3, f64)) -> (Vec3, f64) {
    chain.fold(ball, |(c, r), joint| {
        (joint.pivot, (c - joint.pivot).norm() + r)
    })
}

/// 物 `id` を包む球が、`joints` のうち物を動かすものすべてで動いて届く全域を包む球。関節の値の正しさは問わない。
/// 動かす関節が無ければ、そのままの球。
pub(super) fn reach_of(joints: &[&SweptJoint], id: &str, ball: (Vec3, f64)) -> (Vec3, f64) {
    let mut chain: Vec<&SweptJoint> = joints
        .iter()
        .copied()
        .filter(|j| j.moves_part(id))
        .collect();
    let depth = |j: &SweptJoint| joints.iter().filter(|o| o.moves_part(&j.id)).count();
    chain.sort_by_key(|j| std::cmp::Reverse(depth(j)));
    reach(chain.into_iter(), ball)
}

/// 2 つの球が離れているか。
pub(super) fn apart(a: (Vec3, f64), b: (Vec3, f64)) -> bool {
    (a.0 - b.0).norm() > a.1 + b.1
}
