//! 面の暗い範囲の多角形（影・接地面・覆い）から日照割合を出す。面全体も升の長方形も同じ関数（`FaceOccluders` が多角形を作り、ここが面積に直す）。

use super::super::cells::FaceCell;
use sat_astro::math::planar::{ConvexPolygon, StaticUnion, union_measure};

// 日照割合を 0 か 1 に丸める相対の幅は親の `LIT_SNAP`
use super::LIT_SNAP;

/// 暗い範囲の多角形（影と覆い）と、それぞれの外接長方形。
pub(super) struct DarkShapes(Vec<(ConvexPolygon, [f64; 4])>);

/// 多角形の軸に平行な外接の長方形 `[u 下限, v 下限, u 上限, v 上限]`（頂点が無ければ空の長方形）。
fn bounds_of(p: &ConvexPolygon) -> [f64; 4] {
    p.vertices().iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, v| {
            [
                b[0].min(v[0]),
                b[1].min(v[1]),
                b[2].max(v[0]),
                b[3].max(v[1]),
            ]
        },
    )
}

impl DarkShapes {
    pub(super) fn new(polygons: Vec<ConvexPolygon>) -> Self {
        Self(
            polygons
                .into_iter()
                .map(|p| {
                    let bounds = bounds_of(&p);
                    (p, bounds)
                })
                .collect(),
        )
    }

    /// 日照割合（`region` が `Some` ならその升の長方形で切り、面積 `area` で割る。`None` なら面全体）。
    pub(super) fn lit(&self, region: Option<&FaceCell>, area: f64) -> f64 {
        let clip = region.map(FaceCell::polygon);
        let cell_bounds = clip.as_ref().map(bounds_of);
        let polygons: Vec<ConvexPolygon> = self
            .0
            .iter()
            .filter(|(_, b)| {
                cell_bounds.is_none_or(|c| b[0] < c[2] && c[0] < b[2] && b[1] < c[3] && c[1] < b[3])
            })
            .map(|(p, _)| clipped(p, clip.as_ref()))
            .collect();
        lit_of(union_measure(&polygons).area, area)
    }
}

/// 暗い面積 `covered` から日照割合を出す（1e-12 以内は 0 か 1 に丸める）。
fn lit_of(covered: f64, area: f64) -> f64 {
    let lit = 1.0 - covered / area;
    if lit <= LIT_SNAP {
        0.0
    } else if lit >= 1.0 - LIT_SNAP {
        1.0
    } else {
        lit
    }
}

/// 面全体の覆い（向きによらない）の和集合を前処理したもの。
#[derive(Debug, Clone)]
pub(super) struct FixedDark {
    covers: StaticUnion,
    unshadowed: f64,
    area: f64,
}

impl FixedDark {
    pub(super) fn new(covers: &[ConvexPolygon], area: f64) -> Self {
        let covers = StaticUnion::new(&[], covers);
        let unshadowed = lit_of(covers.measure(&[], &[]).area, area);
        Self {
            covers,
            unshadowed,
            area,
        }
    }

    /// 影と覆いの和集合から日照割合を求める。
    pub(super) fn lit(&self, shadows: &[ConvexPolygon]) -> f64 {
        if shadows.is_empty() {
            self.unshadowed
        } else {
            lit_of(self.covers.measure(shadows, &[]).area, self.area)
        }
    }
}

/// 多角形を升の長方形 `clip` で切る（`None` ならそのまま。面全体の計算は切らない）。
pub(super) fn clipped(polygon: &ConvexPolygon, clip: Option<&ConvexPolygon>) -> ConvexPolygon {
    match clip {
        Some(c) => polygon.intersection(c),
        None => polygon.clone(),
    }
}
