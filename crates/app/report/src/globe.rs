//! 天体のまわりの軌道を、決まった向きから見た平行投影（画面の右・上・手前の 3 軸）。軌道の点を平面の点にし、天体の後ろに
//! 隠れる部分を分ける。向きは画面の軌道ビューアの初めの向きに合わせる。

use crate::plot::Pt;

/// 空間の点（中心の天体の中心から。z が北）。
pub type P3 = [f64; 3];

/// 見る向き（原点から目へ。長さは問わない）。
const EYE: P3 = [2.2, -2.6, 1.6];
/// 球面の格子線の間隔 [deg] と、1 本の点の数。
const GRID_DEG: i32 = 30;
const CIRCLE_POINTS: i32 = 72;
/// 見え方が変わる点を詰める二分法の回数（倍精度で 2 点の間を使い切る）。
const EDGE_STEPS: u32 = 52;

/// 投影した線を、見える部分と、天体に隠れる部分に分けたもの。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Split {
    pub visible: Vec<Vec<Pt>>,
    pub hidden: Vec<Vec<Pt>>,
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// 点を（右, 上, 手前）の座標にする。
fn camera(p: P3) -> P3 {
    let flat = EYE[0].hypot(EYE[1]);
    let n = flat.hypot(EYE[2]);
    let right = [-EYE[1] / flat, EYE[0] / flat, 0.0];
    let up = [
        -EYE[0] * EYE[2] / (flat * n),
        -EYE[1] * EYE[2] / (flat * n),
        flat / n,
    ];
    [dot(p, right), dot(p, up), dot(p, EYE) / n]
}

/// 点 1 つを投影する（隠れるかどうかは見ない。有限でなければ `None`）。
pub fn point(p: P3) -> Option<Pt> {
    let [x, y, _] = camera(p);
    (x.is_finite() && y.is_finite()).then_some([x, y])
}

/// 投影した点（右, 上, 手前）が、半径 `radius` の球の後ろにあるか。
fn is_behind([x, y, depth]: P3, radius: f64) -> bool {
    depth < 0.0 && x.hypot(y) < radius
}

/// 見え方の違う 2 点 `a`・`b`（投影した座標）の間で、見え方が変わる点。
fn edge(a: P3, b: P3, radius: f64) -> Pt {
    let at = |k: f64| -> P3 { std::array::from_fn(|i| a[i] + k * (b[i] - a[i])) };
    let from = is_behind(a, radius);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..EDGE_STEPS {
        let mid = 0.5 * (lo + hi);
        if is_behind(at(mid), radius) == from {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let [x, y, _] = at(0.5 * (lo + hi));
    [x, y]
}

/// 折れ線を投影する。半径 `radius` の球の後ろにある部分は `hidden` に入る。見え方が変わる所では、2 点の間の境の点で分け、
/// その点を両方の線が共有する（線が途切れず、隠れる部分に実線が入らないように）。
pub fn project(line: &[P3], radius: f64) -> Split {
    let mut out = Split::default();
    let mut current: Vec<Pt> = Vec::new();
    let mut was_hidden = false;
    let mut last: Option<P3> = None;
    for &p in line {
        let c = camera(p);
        let behind = is_behind(c, radius);
        if let Some(before) = last.filter(|_| behind != was_hidden) {
            let cut = edge(before, c, radius);
            current.push(cut);
            let done = std::mem::replace(&mut current, vec![cut]);
            out.push(done, was_hidden);
        }
        current.push([c[0], c[1]]);
        was_hidden = behind;
        last = Some(c);
    }
    out.push(current, was_hidden);
    out
}

impl Split {
    fn push(&mut self, line: Vec<Pt>, hidden: bool) {
        if line.len() > 1 {
            if hidden {
                self.hidden.push(line);
            } else {
                self.visible.push(line);
            }
        }
    }
}

/// 半径 `radius` の球面の格子線（30° ごとの緯線と経線）のうち、手前の半分。
pub fn graticule(radius: f64) -> Vec<Vec<Pt>> {
    let at = |lat: f64, lon: f64| {
        let (lat, lon) = (lat.to_radians(), lon.to_radians());
        [
            radius * lat.cos() * lon.cos(),
            radius * lat.cos() * lon.sin(),
            radius * lat.sin(),
        ]
    };
    let turn = |i: i32| f64::from(i) / f64::from(CIRCLE_POINTS) * 360.0;
    let parallels = (-60..=60).step_by(GRID_DEG as usize).map(|lat| {
        (0..=CIRCLE_POINTS)
            .map(|i| at(f64::from(lat), turn(i)))
            .collect::<Vec<P3>>()
    });
    let meridians = (0..180).step_by(GRID_DEG as usize).map(|lon| {
        (0..=CIRCLE_POINTS)
            .map(|i| at(turn(i), f64::from(lon)))
            .collect::<Vec<P3>>()
    });
    // 球面の点は、投影が円の中に入るので、奥の半分がそのまま「隠れる」側になる（丸めで縁の外に出ないよう少し広げる）
    parallels
        .chain(meridians)
        .flat_map(|line| project(&line, radius * (1.0 + 1e-9)).visible)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3 軸は直交する単位ベクトル: 投影しても長さは変わらず、z 軸は画面の上（傾いた分だけ短く）、目の向きは画面の中央に来る。
    #[test]
    fn the_camera_axes_are_orthonormal() {
        for p in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.3, -0.4, 1.2]] {
            let c = camera(p);
            assert!((dot(c, c) - dot(p, p)).abs() < 1e-12, "{c:?}");
        }
        let z = camera([0.0, 0.0, 1.0]);
        assert!(z[0].abs() < 1e-12 && z[1] > 0.0);
        let eye = camera(EYE);
        assert!(eye[0].abs() < 1e-12 && eye[1].abs() < 1e-12 && eye[2] > 0.0);
    }

    /// 目の側の軌道の点は見え、反対側で球の影になる点は隠れる。球より外を回り込む点は、奥でも見える。
    #[test]
    fn only_points_behind_the_disc_are_hidden() {
        let n = dot(EYE, EYE).sqrt();
        let e = EYE.map(|c| c / n);
        let near = [e.map(|c| 1.2 * c), e.map(|c| 1.3 * c)];
        let far = [e.map(|c| -1.2 * c), e.map(|c| -1.3 * c)];
        assert_eq!(project(&near, 1.0).hidden.len(), 0);
        assert_eq!(project(&far, 1.0).visible.len(), 0);
        // 目に垂直な大きな円は、球の外側をまわるので全部見える
        let side = [[-EYE[1], EYE[0], 0.0], [EYE[1], -EYE[0], 0.0]];
        assert_eq!(project(&side, 1.0).hidden.len(), 0);
    }

    /// 円軌道は、見える線と隠れる線に分かれ、切れ目で境の点を共有する（切れ目ごとに、両方の線に 1 点ずつ増える）。境は球の縁
    /// （投影した半径 1）で、隠れる線は縁の外へ、奥の見える線は縁の中へ入らない。点の間隔を粗くしても同じ。
    #[test]
    fn a_circular_orbit_splits_without_a_gap() {
        for step in [1, 2, 5] {
            let orbit: Vec<P3> = (0..=360 / step)
                .map(|i| f64::from(i * step).to_radians())
                .map(|a| [1.1 * a.cos(), 1.1 * a.sin(), 0.0])
                .collect();
            let s = project(&orbit, 1.0);
            assert_eq!(s.hidden.len(), 1);
            let cuts = s.visible.len() + s.hidden.len() - 1;
            assert_eq!(cuts, 2);
            let points: usize = s.visible.iter().chain(&s.hidden).map(Vec::len).sum();
            assert_eq!(points, orbit.len() + 2 * cuts);
            let hidden = &s.hidden[0];
            let (first, last) = (hidden[0], hidden[hidden.len() - 1]);
            for cut in [first, last] {
                assert!((cut[0].hypot(cut[1]) - 1.0).abs() < 1e-9, "{cut:?}");
                let shared = s.visible.iter().filter(|l| l.contains(&cut)).count();
                assert_eq!(shared, 1);
            }
            assert!(hidden.iter().all(|p| p[0].hypot(p[1]) < 1.0 + 1e-9));
        }
    }

    #[test]
    fn the_graticule_stays_on_the_disc() {
        let lines = graticule(2.0);
        assert!(!lines.is_empty());
        assert!(
            lines
                .iter()
                .flatten()
                .all(|p| p[0].hypot(p[1]) <= 2.0 + 1e-9)
        );
    }
}
