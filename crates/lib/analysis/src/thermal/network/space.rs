//! 外面の「環境に開いている割合」（覆われた面積を除く）と、宇宙への放射の係数。**係数 `Σ ε σ A · 開いている割合` の組み立てはここだけ。**
//! 開いている割合は関節の姿勢で変わる（動かした箱で覆い・向き合いを調べ直した評価器から読む。`Motion::shading`）。
//! 書かれた姿勢の係数は `Compiled::space`、姿勢ごとの係数は [`Compiled::space_at`]。

use super::{Compiled, RadiativeLinks, Surface};
use crate::structure::external_geometry::LitSurfaces;
use crate::thermal::joints::JointPose;
use sat_astro::constants::SIGMA_SB;
use std::rc::Rc;

/// ある姿勢の放射の係数（節点ごとの宇宙への係数、節点間の係数）。
pub(crate) type Radiation<'a> = (&'a [f64], &'a [(usize, usize, f64)]);

impl Surface {
    /// 評価器 `l`（書かれた姿勢か、関節の姿勢へ動かしたもの）での、面が環境に開いている割合。
    /// `surfaced_only` は熱の外面を持つ部品の覆いと向き合いだけで数える（外面を持たない部品は無いものとする）。
    pub(crate) fn exposed_in(&self, l: &LitSurfaces, surfaced_only: bool) -> f64 {
        match (surfaced_only, self.cell) {
            (false, Some(c)) => l.exposed_cell(self.input, c),
            (false, None) => l.exposed(self.input),
            (true, Some(c)) => l.exposed_surfaced_only_cell(self.input, c),
            (true, None) => l.exposed_surfaced_only(self.input),
        }
    }
}

impl Compiled {
    /// 節点ごとの宇宙への放射の係数 [W/K⁴]（面の開いている割合 `exposed(面)` で数える。面の順に足す）。
    pub(super) fn space_with(&self, exposed: impl Fn(&Surface) -> f64) -> Vec<f64> {
        let mut space = vec![0.0; self.len()];
        for s in &self.surfaces {
            space[s.node] += s.eps * SIGMA_SB * s.area_m2 * exposed(s);
        }
        space
    }

    /// 関節の姿勢 `poses` へ動かした箱の評価器。箱を動かさない姿勢（関節が無い・丸めた角度がすべて 0）と、影を数えない網は `None`
    /// （書かれた姿勢の評価器 `shading` をそのまま使う）。**どの姿勢の評価器を使うかの選び方はここだけ**。
    pub(crate) fn pose_shading(&self, poses: &[JointPose]) -> Option<Rc<LitSurfaces>> {
        self.shading
            .as_ref()
            .filter(|_| !self.motion.is_empty())
            .and_then(|s| self.motion.shading(s, poses))
    }

    /// 動かした評価器 `moved` での、節点ごとの宇宙への放射の係数。
    pub(crate) fn space_in(&self, moved: &LitSurfaces) -> Vec<f64> {
        self.space_with(|s| s.exposed_in(moved, false))
    }

    /// 関節の姿勢 `poses` での宇宙への放射の係数。書かれた姿勢のままなら `None`（`Compiled::space` を使う）。
    #[cfg(test)]
    pub(crate) fn space_at(&self, poses: &[JointPose]) -> Option<Vec<f64>> {
        self.pose_shading(poses).map(|l| self.space_in(&l))
    }

    /// 放射の係数を `space`（宇宙へ）・`rad`（節点間）に置き換えた網（定常解析が、サンプルで平均した係数で解くのに使う）。
    /// `None` は書かれた姿勢の係数のまま。
    pub(crate) fn with_radiation(
        &self,
        space: Option<Vec<f64>>,
        rad: Option<RadiativeLinks>,
    ) -> Self {
        let mut net = self.clone();
        net.space = space.unwrap_or(net.space);
        net.rad = rad.unwrap_or(net.rad);
        net
    }

    /// 節点ごとの正味の熱流入 [W]（宇宙への放射の係数と節点間の放射の係数を指定する版。[`Compiled::net_heat`]）。
    pub fn net_heat_with(
        &self,
        (space, rad): Radiation<'_>,
        t: &[f64],
        q: &[f64],
        space_k: f64,
    ) -> Vec<f64> {
        let t_space4 = space_k.powi(4);
        let mut f: Vec<f64> = (0..self.len())
            .map(|i| q[i] - space[i] * (t[i].powi(4) - t_space4))
            .collect();
        for &(i, j, g) in &self.cond {
            let flow = g * (t[j] - t[i]);
            f[i] += flow;
            f[j] -= flow;
        }
        for &(i, j, sr) in rad {
            let flow = sr * (t[j].powi(4) - t[i].powi(4));
            f[i] += flow;
            f[j] -= flow;
        }
        f
    }

    /// 温度の時間微分 [K/s]（放射の係数を指定する版）。
    pub fn derivative_with(
        &self,
        radiation: Radiation<'_>,
        t: &[f64],
        q: &[f64],
        space_k: f64,
    ) -> Vec<f64> {
        let f = self.net_heat_with(radiation, t, q, space_k);
        (0..self.len())
            .map(|i| match self.fixed[i] {
                Some(_) => 0.0,
                None => f[i] / self.capacity[i],
            })
            .collect()
    }
}
