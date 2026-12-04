//! 関節の姿勢へ影の箱と受光面を動かす。覆いの多角形は書かれた姿勢の面の座標のまま使う。

use super::{FaceOccluders, LitSurfaces};
use crate::structure::external_geometry::PartBox;
use crate::structure::interference::obb::OrientedBox;
use sat_astro::math::Vec3;

impl LitSurfaces {
    /// 指定の太陽方向に対する、動かした箱と面の日照評価器。覆い・向き合う面の報告は元の評価器が持つ。
    pub(crate) fn at_pose(
        &self,
        sun: Vec3,
        move_box: impl Fn(&str, OrientedBox) -> OrientedBox,
    ) -> Self {
        let parts: Vec<_> = self
            .parts
            .iter()
            .map(|p| PartBox {
                id: p.id.clone(),
                shape: move_box(&p.id, p.shape),
            })
            .collect();
        let faces = self
            .faces
            .iter()
            .enumerate()
            .map(|(i, written)| {
                let written = written.as_ref()?;
                let owner = parts.iter().position(|p| p.id == self.ids[i])?;
                let face = parts[owner].shape.faces().into_iter().find(|f| {
                    f.axis == written.face().axis && f.positive == written.face().positive
                })?;
                let blockers = if face.normal.dot(sun) > 0.0 {
                    &parts[..]
                } else {
                    &[]
                };
                let credited = self.reports_covers.then_some(self.credited[i].as_slice());
                let mut moved = FaceOccluders::from_parts(blockers, owner, &face, credited);
                moved.covers.clone_from(&written.covers);
                Some(moved)
            })
            .collect();
        Self {
            faces,
            cache: Default::default(),
            cache_surfaced: Default::default(),
            cache_cells: Default::default(),
            cache_cells_surfaced: Default::default(),
            last_cells: Default::default(),
            ..self.clone()
        }
    }

    /// 動いた面のうち光を受ける面の日照割合と、その面へ影を落とす部品。
    pub(crate) fn posed_lit(
        &self,
        sun: Vec3,
        casters: &mut std::collections::BTreeSet<String>,
    ) -> Vec<Option<f64>> {
        self.faces
            .iter()
            .enumerate()
            .filter_map(move |(i, face)| {
                let face = face.as_ref()?;
                casters.extend(
                    face.casters(sun)
                        .into_iter()
                        .map(|j| self.part_ids[j].clone()),
                );
                Some(face.receives_light(sun).then(|| self.lit(i, sun)))
            })
            .collect()
    }
}
