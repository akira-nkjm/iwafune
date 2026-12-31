//! 複数の関節を同時に動かしたときの、重心と慣性の最大・最小（[`joint_combination`]）。
//!
//! 関節ごとの走査（[`super::joint_sweep`]）は、ほかの関節を書かれた姿勢に置く。ここは角度の組み合わせも評価し、
//! 書かれた姿勢・関節ごとの走査の標本・組み合わせの格子のすべてを候補にするので、結果は関節ごとの走査より狭くならない。
//!
//! - **一緒に動く部品をまとめる**: 同じ関節の並びに動かされる部品は互いに動かないので、1 つの剛体にまとめ、組み合わせごとに
//!   まとまりだけを動かす。質量特性の式は [`mass_properties`] だけを使う。
//! - **連鎖**: 部品の `moved_by` は近い関節から並ぶ。子の運動に親の運動を重ねる（[`RigidMotion::under`]）。
//! - **格子**: 関節ごとの走査と同じ角度（刻み [`MAX_STEP`] 以下）の直積。数が [`MAX_COMBINATIONS`] を超えるなら、すべての関節の
//!   角度を同じ間引きで粗くして、上限に収める。
//! - **探し直し**: 間引いたときは、量ごとに、見つかった最悪の姿勢から、関節を 1 つずつ細かい角度の全部に動かして、
//!   良くならなくなるまで繰り返す。間引いた格子の点の間にある別の山は見落としうる。

use super::joint_sweep::{MassPropertiesJoint, TIE, diagonal, spread};
use super::{MassPropertiesItem, MassPropertiesSummary, mass_properties};
use crate::spec::{AnalysisError, Check, Verdict, quantity_text};
use crate::structure::joint_range::{
    MAX_COMBINATIONS, MAX_STEP, combination_step_text, grid, thinned, thinning, travel,
};
use sat_astro::math::joint::RigidMotion;
use sat_astro::math::{Mat3, Vec3};
use sat_units::typed::{Angle, Length, MomentOfInertia, Qty};
use serde::{Deserialize, Serialize};

/// 探し直しの繰り返しの上限（ふつうは数回で止まる）。
const MAX_PASSES: usize = 20;

/// 探す量の数: 重心の 3 成分と慣性の対角 3 成分の最小・最大と、主慣性モーメントの差の最大。
const QUANTITIES: usize = 13;
const SPREAD: usize = QUANTITIES - 1;

/// 1 つの量（3 成分）の最小・最大と、それが出た関節の角度（[`MassPropertiesCombination::joints`] の順）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MassPropertiesCombinedRange {
    pub min: Vec3,
    pub max: Vec3,
    /// 成分（x, y, z）ごとの、最小が出た関節の角度
    pub min_angles: [Vec<Qty<Angle>>; 3],
    /// 成分（x, y, z）ごとの、最大が出た関節の角度
    pub max_angles: [Vec<Qty<Angle>>; 3],
}

/// 主慣性モーメントの差（最大 − 最小）が最も大きい組み合わせ。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MassPropertiesCombinedSpread {
    pub spread: Qty<MomentOfInertia>,
    /// そのときの関節の角度（[`MassPropertiesCombination::joints`] の順）
    pub angles: Vec<Qty<Angle>>,
    /// そのときの重心まわりの慣性テンソル（機体座標系）[kg·m²]
    pub inertia: Mat3,
}

/// 複数の関節を同時に動かした結果。書かれた姿勢（角度 0）と、関節を 1 つずつ動かした姿勢も入っている。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MassPropertiesCombination {
    /// 組み合わせた関節（関節を持つ部品の ID）
    pub joints: Vec<String>,
    /// 評価した姿勢の数
    pub samples: u32,
    /// 組み合わせの格子の刻み（関節のうち最大）
    pub angle_step: Qty<Angle>,
    /// 重心（機体座標系）[m]
    pub center_of_mass: MassPropertiesCombinedRange,
    /// 重心まわりの慣性テンソルの対角成分（機体座標系）[kg·m²]
    pub inertia_diagonal: MassPropertiesCombinedRange,
    pub largest_principal_spread: MassPropertiesCombinedSpread,
}

/// 走査する角度の列（0 を含む）と、それぞれの運動。
struct Axis {
    angles: Vec<f64>,
    motions: Vec<RigidMotion>,
    /// 角度 0 の添字
    written: usize,
}

impl Axis {
    fn new(joint: &MassPropertiesJoint) -> Result<Self, AnalysisError> {
        let [lo, hi] = travel(&joint.id, joint.range)?;
        let (mut angles, _) = grid(&joint.id, lo, hi, MAX_STEP)?;
        // 全周の格子の中央は、割り算の丸めで 0 からわずかにずれうる
        let near = |a: &f64| a.abs() < 1e-12;
        let written = angles.iter().position(near).unwrap_or_else(|| {
            let at = angles.partition_point(|a| *a < 0.0);
            angles.insert(at, 0.0);
            at
        });
        angles[written] = 0.0;
        let motions = angles
            .iter()
            .map(|a| RigidMotion::about(joint.axis, *a, joint.pivot))
            .collect();
        Ok(Self {
            angles,
            motions,
            written,
        })
    }

    fn widest_gap(&self, thinned: &[usize]) -> f64 {
        thinned
            .windows(2)
            .map(|w| self.angles[w[1]] - self.angles[w[0]])
            .fold(0.0, f64::max)
    }
}

/// 一緒に動く部品のまとまり。`chain` は動かす関節の添字（近い関節から）。
struct Group {
    chain: Vec<usize>,
    body: MassPropertiesItem,
}

/// 同じ関節の並びに動かされる部品を 1 つの剛体にまとめる（質量の無いまとまりは除く）。
fn groups(
    items: &[MassPropertiesItem],
    joints: &[&MassPropertiesJoint],
) -> Result<Vec<Group>, AnalysisError> {
    let mut members: Vec<(Vec<usize>, Vec<MassPropertiesItem>)> = Vec::new();
    for it in items.iter().filter(|it| it.total_mass() != 0.0) {
        let chain: Vec<usize> = it
            .moved_by
            .iter()
            .filter_map(|id| joints.iter().position(|j| &j.id == id))
            .collect();
        match members.iter_mut().find(|(c, _)| *c == chain) {
            Some((_, list)) => list.push(it.clone()),
            None => members.push((chain, vec![it.clone()])),
        }
    }
    members
        .into_iter()
        .map(|(chain, list)| {
            let s = mass_properties(&list)?;
            Ok(Group {
                chain,
                body: MassPropertiesItem {
                    id: String::new(),
                    mass: s.total_mass,
                    count: 1,
                    position: s.center_of_mass,
                    size: None,
                    shape: Default::default(),
                    orientation: None,
                    inertia: Some(s.inertia),
                    moved_by: Vec::new(),
                },
            })
        })
        .collect()
}

/// 量 `k` の値（大きいほど極端。最小を探す量は符号を反す）。
fn extreme(k: usize, s: &MassPropertiesSummary) -> f64 {
    if k == SPREAD {
        return spread(s.principal_moments);
    }
    let v = if k < 6 {
        s.center_of_mass
    } else {
        diagonal(&s.inertia)
    };
    let x = [v.x, v.y, v.z][k % 3];
    if (k / 3).is_multiple_of(2) { -x } else { x }
}

struct Best {
    value: f64,
    state: Vec<usize>,
    inertia: Mat3,
}

struct Search<'a> {
    axes: &'a [Axis],
    groups: &'a [Group],
    best: Vec<Best>,
    samples: u32,
}

impl Search<'_> {
    /// 角度の組 `state`（関節ごとの添字）を評価し、量ごとの最大を直す。
    fn visit(&mut self, state: &[usize]) -> Result<(), AnalysisError> {
        let placed: Vec<MassPropertiesItem> = self
            .groups
            .iter()
            .map(|g| {
                g.chain
                    .iter()
                    .map(|&j| self.axes[j].motions[state[j]])
                    .reduce(|child, parent| child.under(parent))
                    .map_or_else(|| g.body.clone(), |motion| g.body.moved(&motion))
            })
            .collect();
        let s = mass_properties(&placed)?;
        self.samples = self.samples.saturating_add(1);
        for k in 0..QUANTITIES {
            let value = extreme(k, &s);
            let better = self
                .best
                .get(k)
                .is_none_or(|b| value > b.value + TIE * (value.abs() + b.value.abs()));
            if !better {
                continue;
            }
            let new = Best {
                value,
                state: state.to_vec(),
                inertia: s.inertia,
            };
            match self.best.get_mut(k) {
                Some(b) => *b = new,
                None => self.best.push(new),
            }
        }
        Ok(())
    }

    /// `state` から、関節 1 つだけをすべての角度に動かす。
    fn visit_along(&mut self, mut state: Vec<usize>, joint: usize) -> Result<(), AnalysisError> {
        for i in 0..self.axes[joint].angles.len() {
            state[joint] = i;
            self.visit(&state)?;
        }
        Ok(())
    }

    /// 関節ごとの角度の列の直積をすべて評価する。
    fn visit_product(&mut self, lists: &[Vec<usize>]) -> Result<(), AnalysisError> {
        let mut at = vec![0; lists.len()];
        loop {
            let state: Vec<usize> = at.iter().zip(lists).map(|(&i, l)| l[i]).collect();
            self.visit(&state)?;
            let Some(j) = (0..lists.len()).find(|&j| at[j] + 1 < lists[j].len()) else {
                return Ok(());
            };
            at[j] += 1;
            at[..j].fill(0);
        }
    }

    /// 量 `k` の最悪の姿勢から、良くならなくなるまで関節を 1 つずつ動かす。
    fn refine(&mut self, k: usize) -> Result<(), AnalysisError> {
        for _ in 0..MAX_PASSES {
            let before = self.best[k].state.clone();
            for joint in 0..self.axes.len() {
                self.visit_along(self.best[k].state.clone(), joint)?;
            }
            if self.best[k].state == before {
                break;
            }
        }
        Ok(())
    }

    fn angles(&self, k: usize) -> Vec<Qty<Angle>> {
        let state = &self.best[k].state;
        let angle = |(&i, axis): (&usize, &Axis)| Qty::from_raw(axis.angles[i]);
        state.iter().zip(self.axes).map(angle).collect()
    }

    /// 量 `first` から 3 つが最小、続く 3 つが最大の範囲。
    fn range(&self, first: usize) -> MassPropertiesCombinedRange {
        let v = |k: usize| self.best[first + k].value;
        let a = |k: usize| self.angles(first + k);
        MassPropertiesCombinedRange {
            min: Vec3::new(-v(0), -v(1), -v(2)),
            max: Vec3::new(v(3), v(4), v(5)),
            min_angles: [a(0), a(1), a(2)],
            max_angles: [a(3), a(4), a(5)],
        }
    }
}

/// 質量を動かす関節が 2 つ以上あるとき、角度の組み合わせから重心と慣性の最大・最小を探す。1 つ以下なら `None`
/// （関節ごとの走査がそのまま答え）。
pub fn joint_combination(
    items: &[MassPropertiesItem],
    joints: &[MassPropertiesJoint],
) -> Result<Option<MassPropertiesCombination>, AnalysisError> {
    search(items, joints, MAX_COMBINATIONS)
}

fn search(
    items: &[MassPropertiesItem],
    joints: &[MassPropertiesJoint],
    limit: usize,
) -> Result<Option<MassPropertiesCombination>, AnalysisError> {
    let moving: Vec<&MassPropertiesJoint> = joints
        .iter()
        .filter(|j| items.iter().any(|it| it.moved_by.contains(&j.id)))
        .collect();
    if moving.len() < 2 {
        return Ok(None);
    }
    let axes: Vec<Axis> = moving
        .iter()
        .map(|j| Axis::new(j))
        .collect::<Result<_, _>>()?;
    let groups = groups(items, &moving)?;
    let mut s = Search {
        axes: &axes,
        groups: &groups,
        best: Vec::with_capacity(QUANTITIES),
        samples: 0,
    };
    let written: Vec<usize> = axes.iter().map(|a| a.written).collect();
    s.visit(&written)?;
    for joint in 0..axes.len() {
        s.visit_along(written.clone(), joint)?;
    }
    let lens: Vec<usize> = axes.iter().map(|a| a.angles.len()).collect();
    let lists =
        |stride: usize| -> Vec<Vec<usize>> { lens.iter().map(|n| thinned(*n, stride)).collect() };
    let stride = thinning(&lens, limit);
    if let Some(stride) = stride {
        s.visit_product(&lists(stride))?;
    }
    // 両端だけの格子も置けないほど関節が多いときは、全範囲を 1 刻みとみなす
    let lists = lists(stride.unwrap_or(usize::MAX));
    let step = axes
        .iter()
        .zip(&lists)
        .map(|(a, l)| a.widest_gap(l))
        .fold(0.0, f64::max);
    if axes
        .iter()
        .zip(&lists)
        .any(|(a, l)| l.len() < a.angles.len())
    {
        for k in 0..QUANTITIES {
            s.refine(k)?;
        }
    }
    Ok(Some(MassPropertiesCombination {
        joints: moving.iter().map(|j| j.id.clone()).collect(),
        samples: s.samples,
        angle_step: Qty::from_raw(step),
        center_of_mass: s.range(0),
        inertia_diagonal: s.range(6),
        largest_principal_spread: MassPropertiesCombinedSpread {
            spread: Qty::from_raw(s.best[SPREAD].value),
            angles: s.angles(SPREAD),
            inertia: s.best[SPREAD].inertia,
        },
    }))
}

/// 組み合わせの走査の判定文。`state` は推進系の状態名（積んだ・使った後）。
pub fn combination_check(c: &MassPropertiesCombination, state: Option<&str>) -> Check {
    let (suffix, label) = state.map_or((String::new(), String::new()), |s| {
        (format!("_{s}"), format!(" ({s})"))
    });
    Check::new(
        &format!("joint_envelope_combined{suffix}"),
        &format!("Mass properties with the joints combined{label}"),
        Verdict::Ok,
        combination_text(c),
    )
}

/// 組み合わせの走査の文: 関節・評価した姿勢の数・格子の刻み・書かれた姿勢からの広がり。
fn combination_text(c: &MassPropertiesCombination) -> String {
    let com = c.center_of_mass.max - c.center_of_mass.min;
    format!(
        "Joints {} moved together in {} poses: the centre of mass moves by up to {} in one coordinate, and the principal moments differ by up to {}. {}",
        c.joints
            .iter()
            .map(|j| format!("`{j}`"))
            .collect::<Vec<_>>()
            .join(", "),
        c.samples,
        quantity_text::<Length>(com.x.max(com.y).max(com.z)),
        quantity_text::<MomentOfInertia>(c.largest_principal_spread.spread.value()),
        combination_step_text(c.angle_step.value()),
    )
}

#[cfg(test)]
mod tests;
