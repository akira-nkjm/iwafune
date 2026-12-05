//! 向きごとの影の多角形（`FaceOccluders` の続き）。影は向きで変わるが、接地面と覆いは向きによらないので、
//! どの影も面に面積を持たない向きでは日照割合が定数になる（`lit_fraction` はそれを 1 度だけ求める）。

use super::dark::{DarkShapes, FixedDark};
use super::{FaceOccluders, GRAZING_COS, Occluder};
use sat_astro::math::Vec3;
use sat_astro::math::planar::ConvexPolygon;

impl FaceOccluders {
    /// 光源の向き `direction` で面が光を受けるときの、影のずれ `(d·u, d·v) / (n·d)`。受けなければ（向きが零か非有限、裏面）`None`。
    pub(super) fn light_shift(&self, direction: Vec3) -> Option<(f64, f64)> {
        let d = direction.normalized().filter(|d| d.x.is_finite())?;
        let cos = self.normal.dot(d);
        if cos <= GRAZING_COS {
            return None;
        }
        Some((d.dot(self.u) / cos, d.dot(self.v) / cos))
    }

    /// 部品自身の接地面だけをその影から除く。ほかの部品の影は接地面の下にも落ちる。
    pub(super) fn shadow_regions(
        &self,
        occluder: &Occluder,
        shift: (f64, f64),
    ) -> impl Iterator<Item = ConvexPolygon> {
        let shadow = self.shadow(occluder, shift);
        let (pieces, plain) = match &occluder.footprint {
            Some(footprint) => (shadow.difference(footprint), None),
            None => (Vec::new(), Some(shadow).filter(|p| p.area() > 0.0)),
        };
        pieces.into_iter().chain(plain)
    }

    /// `keep(箱の番号)` が真の箱の影。
    fn shadows(&self, shift: (f64, f64), keep: &dyn Fn(usize) -> bool) -> Vec<ConvexPolygon> {
        self.occluders
            .iter()
            .filter(|o| keep(o.part))
            .flat_map(|o| self.shadow_regions(o, shift))
            .collect()
    }

    /// 影と覆いのうち、指定された箱が作る部分。
    pub(super) fn dark_shapes(
        &self,
        direction: Vec3,
        keep: &dyn Fn(usize) -> bool,
    ) -> Option<DarkShapes> {
        let shift = self.light_shift(direction)?;
        let mut polygons = self.shadows(shift, keep);
        polygons.extend(
            self.covers
                .iter()
                .filter(|c| keep(c.part))
                .map(|c| c.region.clone()),
        );
        Some(DarkShapes::new(polygons))
    }

    /// すべての箱を数えた日照割合。向きによらない覆いの前処理を使い回す。
    pub(super) fn lit_fraction_all(&self, direction: Vec3) -> f64 {
        let Some(shift) = self.light_shift(direction) else {
            return 0.0;
        };
        let fixed = self.fixed_dark.get_or_init(|| {
            let covers: Vec<ConvexPolygon> = self.covers.iter().map(|c| c.region.clone()).collect();
            FixedDark::new(&covers, self.area)
        });
        fixed.lit(&self.shadows(shift, &|_| true))
    }
}
