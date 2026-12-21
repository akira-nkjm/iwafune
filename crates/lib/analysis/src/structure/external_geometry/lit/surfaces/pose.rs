//! 関節の姿勢へ影の箱と受光面を動かす。覆い・向き合う面も動かした箱で調べ直す（規則は `lit` の `covers`。ここへ写さない）。

use super::cells::CoverFigures;
use super::{FaceOccluders, LitSurfaces};
use crate::structure::external_geometry::{ExternalGeometry, PartBox};
use crate::structure::interference::obb::OrientedBox;
use sat_astro::math::Vec3;
use std::collections::BTreeSet;

/// 面 1 枚の、覆い・向き合いの報告（測ったサンプルの姿勢での平均と、覆う・向き合う部品の ID）。
pub(super) struct CoverReport {
    pub covered: f64,
    pub facing: f64,
    pub exposed: f64,
    pub covered_by: BTreeSet<String>,
    pub facing_by: BTreeSet<String>,
}

impl CoverReport {
    /// 報告しない評価器の、使われない値（集計しない）。
    pub(super) fn unused() -> Self {
        Self {
            covered: 0.0,
            facing: 0.0,
            exposed: 1.0,
            covered_by: BTreeSet::new(),
            facing_by: BTreeSet::new(),
        }
    }
}

#[cfg(test)]
thread_local! {
    /// テスト用: この系統で `cover_over` を呼んだ回数（使わない集計を走らせていないことの確認）。
    pub(in crate::structure::external_geometry) static COVER_PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl LitSurfaces {
    /// 箱を動かした姿勢の日照評価器（太陽方向に依らない。電源の `SolarShading` と同じく、影を作る箱はすべて数える）。
    /// 覆いを調べる評価器（熱の外面）は、覆い・向き合う面と、そこから出る環境に開いている割合（升ごとのものも）も動かした箱で求め直す。
    /// 升の長方形は面の座標なので、箱を剛体で動かしても変わらない（元の升をそのまま使う）。
    pub(crate) fn at_pose(&self, move_box: impl Fn(&str, OrientedBox) -> OrientedBox) -> Self {
        let parts: Vec<_> = self
            .parts
            .iter()
            .map(|p| PartBox {
                id: p.id.clone(),
                shape: move_box(&p.id, p.shape),
            })
            .collect();
        let geometry = self
            .reports_covers
            .then(|| ExternalGeometry::new(parts.clone()));
        let faces: Vec<Option<FaceOccluders>> = self
            .faces
            .iter()
            .enumerate()
            .map(|(i, written)| {
                let written = written.as_ref()?;
                let owner = parts.iter().position(|p| p.id == self.ids[i])?;
                let face = parts[owner].shape.faces().into_iter().find(|f| {
                    f.axis == written.face().axis && f.positive == written.face().positive
                })?;
                let credited = self.reports_covers.then_some(self.credited[i].as_slice());
                let moved = FaceOccluders::from_parts(&parts, owner, &face, credited);
                Some(match &geometry {
                    Some(g) => moved.with_covers(g, owner, &face, &self.credited[i]),
                    None => moved,
                })
            })
            .collect();
        let figures = if self.reports_covers {
            CoverFigures::of(&faces, &self.cells, &self.surfaced)
        } else {
            CoverFigures {
                covered: self.covered.clone(),
                exposed: self.exposed.clone(),
                exposed_cells: self.exposed_cells.clone(),
                exposed_surfaced_cells: self.exposed_surfaced_cells.clone(),
            }
        };
        // 使わない値（覆い・使い回しの表）まで複製しないよう、引き継ぐ欄だけを複製する
        Self {
            ids: self.ids.clone(),
            part_ids: self.part_ids.clone(),
            credited: self.credited.clone(),
            reports_covers: self.reports_covers,
            surfaced: self.surfaced.clone(),
            cells: self.cells.clone(),
            faces,
            parts,
            covered: figures.covered,
            exposed: figures.exposed,
            exposed_cells: figures.exposed_cells,
            exposed_surfaced_cells: figures.exposed_surfaced_cells,
            cache: Default::default(),
            cache_surfaced: Default::default(),
            cache_cells: Default::default(),
            cache_cells_surfaced: Default::default(),
            last_cells: Default::default(),
        }
    }

    /// 面 `i`（書かれた姿勢の評価器 `face`）の覆い・向き合いを、サンプルの姿勢で集計する。値は測ったサンプルの平均
    /// （姿勢が書かれた姿勢と同じなら書かれた値のまま）、部品の ID は書かれた姿勢とどれかのサンプルの姿勢で挙げたものの和。
    pub(super) fn cover_over<'a>(
        &self,
        i: usize,
        face: &FaceOccluders,
        samples: &(impl Iterator<Item = (&'a Self, Vec3)> + Clone),
    ) -> CoverReport {
        #[cfg(test)]
        COVER_PASSES.with(|c| c.set(c.get() + 1));
        let mean = |of: &dyn Fn(&Self) -> f64, written: f64| -> f64 {
            let v: Vec<f64> = samples.clone().map(|(p, _)| of(p)).collect();
            if v.iter().all(|x| x.to_bits() == written.to_bits()) {
                written
            } else {
                v.iter().sum::<f64>() / v.len() as f64
            }
        };
        let facing_of = |f: &FaceOccluders| f.facing_fraction_among(&|_| true);
        let posed = || {
            std::iter::once((self, face)).chain(
                samples
                    .clone()
                    .filter_map(|(p, _)| Some((p, p.faces[i].as_ref()?))),
            )
        };
        let ids = |of: &dyn Fn(&FaceOccluders) -> Vec<usize>| -> BTreeSet<String> {
            posed()
                .flat_map(|(p, f)| of(f).into_iter().map(|j| p.part_ids[j].clone()))
                .collect()
        };
        CoverReport {
            covered: mean(&|p| p.covered[i], self.covered[i]),
            facing: mean(
                &|p| p.faces[i].as_ref().map_or(0.0, facing_of),
                facing_of(face),
            ),
            exposed: mean(&|p| p.exposed[i], self.exposed[i]),
            covered_by: ids(&FaceOccluders::coverers),
            facing_by: ids(&FaceOccluders::facers),
        }
    }
}
