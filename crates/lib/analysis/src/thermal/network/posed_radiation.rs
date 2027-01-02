//! 関節の姿勢での、節点間の放射の係数。**形態係数から出した放射（`view_factors`）を姿勢ごとに求め直すのはここだけ。**
//!
//! 動かした箱を書かれた姿勢の箱のかわりに渡して、書かれた姿勢と同じ手順（`couplings::resolve_with_cells` の優先順位と升への配り方）で
//! 求める。なので、ある角度の値は、その角度で配置を書いた設計の値と同じ。角度は影と同じ丸め（`Motion::snapped`）で、
//! 丸めた角度の組ごとに 1 度だけ求めて使い回す。動いた箱が空洞にかかわらない姿勢（外の展開物など）では求め直さない。
//! 外殻の放射（箱の 6 面のモデル）・明示の値・伝導は姿勢によらない。

use super::{Compiled, RadiativeLinks, ThermalNetwork, couplings, radiative_links, subdivide};
use crate::spec::AnalysisError;
use crate::structure::cavity_views::cavity_members;
use crate::structure::interference::InterferenceBox;
use crate::thermal::joints::{JointPose, Motion};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

/// 姿勢ごとの放射の係数を求め直すための入力と、求めた値。
#[derive(Debug)]
pub(crate) struct PosedRadiation {
    net: ThermalNetwork,
    /// 書かれた姿勢の空洞（容器 → 中の部品）
    written: BTreeMap<String, Vec<String>>,
    /// 丸めた角度の組 → 係数（書かれた姿勢の係数のままなら `None`）
    poses: RefCell<HashMap<Vec<u64>, Option<Rc<RadiativeLinks>>>>,
}

impl PosedRadiation {
    /// 形態係数を使い、関節のある網だけで作る。
    pub(super) fn new(net: &ThermalNetwork) -> Option<Self> {
        let views = net.view_factors.as_ref()?;
        (!net.joints.is_empty()).then(|| Self {
            written: cavity_members(&views.boxes),
            net: net.clone(),
            poses: RefCell::default(),
        })
    }

    fn links(&self, motion: &Motion, poses: &[JointPose]) -> Option<Rc<RadiativeLinks>> {
        let snapped = motion.snapped(poses)?;
        self.poses
            .borrow_mut()
            .entry(Motion::key(&snapped))
            .or_insert_with(|| {
                let boxes = self.moved_boxes(motion, &snapped)?;
                // 入力の誤りは書かれた姿勢の `Compiled::new` が先に断っていて、箱の位置と向きでは増えない
                self.resolve(boxes).ok().map(Rc::new)
            })
            .clone()
    }

    /// 動かした箱。空洞の中の部品も容器も動かず、空洞に入る部品も同じなら `None`。
    fn moved_boxes(&self, motion: &Motion, snapped: &[JointPose]) -> Option<Vec<InterferenceBox>> {
        let mut boxes = self.net.view_factors.as_ref()?.boxes.clone();
        let mut moved = BTreeSet::new();
        for b in &mut boxes {
            let (position, orientation) = motion.moved(&b.id, (b.position, b.orientation), snapped);
            if (position, orientation) != (b.position, b.orientation) {
                (b.position, b.orientation) = (position, orientation);
                moved.insert(b.id.clone());
            }
        }
        let cavities = cavity_members(&boxes);
        let involved = cavities.iter().any(|(container, members)| {
            moved.contains(container) || members.iter().any(|m| moved.contains(m))
        });
        (involved || cavities != self.written).then_some(boxes)
    }

    /// 箱を `boxes` にした網の放射の係数。
    fn resolve(&self, boxes: Vec<InterferenceBox>) -> Result<RadiativeLinks, AnalysisError> {
        let mut net = self.net.clone();
        if let Some(v) = &mut net.view_factors {
            v.boxes = boxes;
        }
        let plan = subdivide::Plan::new(&net.nodes, &net.plates)?;
        let (couplings, cells) = couplings::resolve_with_cells(&net)?;
        radiative_links(&plan, &couplings, &cells, &mut BTreeMap::new())
    }
}

impl Compiled {
    /// 関節の姿勢 `poses` での節点間の放射の係数。書かれた姿勢の係数（`Compiled::rad`）のままなら `None`。
    pub(crate) fn links_at(&self, poses: &[JointPose]) -> Option<Rc<RadiativeLinks>> {
        self.posed.as_ref()?.links(&self.motion, poses)
    }

    /// サンプルごとの係数 `samples`（`None` は書かれた姿勢の係数）の平均。`mean` は時系列を 1 つの値にする線形の平均。
    /// 一定の節点温度なら、放射の平均は係数の平均 × T⁴ の差。どのサンプルも書かれた姿勢のままなら `None`。
    pub(crate) fn mean_links(
        &self,
        samples: &[Option<Rc<RadiativeLinks>>],
        mean: impl Fn(&[f64]) -> f64,
    ) -> Option<RadiativeLinks> {
        if samples.iter().all(Option::is_none) {
            return None;
        }
        let same = |a: &Option<Rc<RadiativeLinks>>, b: &Option<Rc<RadiativeLinks>>| match (a, b) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        let mut distinct: Vec<&Option<Rc<RadiativeLinks>>> = Vec::new();
        for s in samples {
            if !distinct.iter().any(|d| same(d, s)) {
                distinct.push(s);
            }
        }
        let mut sum: BTreeMap<(usize, usize), f64> = BTreeMap::new();
        for pose in distinct {
            let used: Vec<f64> = samples
                .iter()
                .map(|s| if same(s, pose) { 1.0 } else { 0.0 })
                .collect();
            let weight = mean(&used);
            for &(i, j, sr) in pose.as_deref().unwrap_or(&self.rad) {
                *sum.entry((i, j)).or_default() += weight * sr;
            }
        }
        Some(sum.into_iter().map(|((i, j), sr)| (i, j, sr)).collect())
    }
}

#[cfg(test)]
mod tests;
