//! 軸に平行なパネルのメッシュ。軸ごとに 1 つの共通の格子を作り、パネルの節点をその格子の点に置く。
//! 共有する辺・T 字の接合では節点が同じ格子点になるので、パネルは節点で剛につながる。

use super::{PanelMesh, in_plane_axes, invalid};
use crate::spec::AnalysisError;
use crate::structure::modal_fem::input::ModalFemPanel;
use std::collections::{HashMap, HashSet};

/// 区間を要素の大きさで割った値の切り上げで、丸めの誤差を吸収する幅（要素の数に対する比）。
pub(super) const DIVISION_SLACK: f64 = 1.0e-6;

/// 軸に平行なパネル（入力の添字つき）。
pub(super) type Aligned<'a> = (usize, &'a ModalFemPanel);

/// 軸に平行なパネルの節点（長い軸の順に並べた座標）とパネル。
pub(super) struct AlignedMesh {
    pub coords: Vec<[f64; 3]>,
    pub panels: Vec<PanelMesh>,
}

/// 面内の軸 `axis` 方向の辺の長さ（入力の `size` は昇順の 2 軸の順）。
pub(super) fn side_along(p: &ModalFemPanel, axis: usize) -> f64 {
    let n = p.normal.index();
    let rank = (0..3)
        .filter(|a| *a != n)
        .position(|a| a == axis)
        .unwrap_or(0);
    p.size[rank].value()
}

/// 値の列を、隣との差が許容差以下のものどうしで束ねた代表値（昇順）にする。
fn cluster(mut values: Vec<f64>, tol: f64) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    let mut reps = Vec::new();
    let mut group: Vec<f64> = Vec::new();
    for v in values {
        if group.last().is_some_and(|last| v - last > tol) {
            reps.push(group.iter().sum::<f64>() / group.len() as f64);
            group.clear();
        }
        group.push(v);
    }
    if !group.is_empty() {
        reps.push(group.iter().sum::<f64>() / group.len() as f64);
    }
    reps
}

/// 代表値（昇順。[`cluster`] の出力）のうち `x` に最も近いものの添字。同じ距離なら小さい添字。二分探索で前後の 2 点だけを比べる
/// （パネルが多いと、全件の走査では上限の判定より前の見積りが二次の計算量になる）。
fn nearest(reps: &[f64], x: f64) -> usize {
    let above = reps.partition_point(|r| *r < x);
    match (above.checked_sub(1), reps.get(above)) {
        (Some(below), Some(hi)) if (x - reps[below]).abs() <= (hi - x).abs() => below,
        (Some(_), Some(_)) | (None, _) => above.min(reps.len().saturating_sub(1)),
        (Some(below), None) => below,
    }
}

/// 代表値の区間 `[a, b]` を `h` 以下に等分する数（格子線の作り方と見積りで同じ規則を使う）。
fn divisions(a: f64, b: f64, h: f64) -> f64 {
    // 丸め（2.0000000000000004 など）で分割が 1 つ増えないよう、要素 1 つ分の 1e-6 だけ引いて切り上げる。
    ((b - a) / h - DIVISION_SLACK).ceil().max(1.0)
}

/// 代表値の区間を `h` 以下に等分した格子線と、代表値ごとの格子線の添字。
fn axis_grid(reps: &[f64], h: f64) -> (Vec<f64>, Vec<usize>) {
    let mut lines = vec![reps[0]];
    let mut at = vec![0];
    for w in reps.windows(2) {
        let n = divisions(w[0], w[1], h) as usize;
        for k in 1..=n {
            lines.push(w[0] + (w[1] - w[0]) * k as f64 / n as f64);
        }
        at.push(lines.len() - 1);
    }
    (lines, at)
}

/// 既定の要素の大きさ min(最短の辺 / 4, 25 mm)。
pub(super) fn default_mesh_size(panels: &[ModalFemPanel]) -> f64 {
    let shortest = panels
        .iter()
        .flat_map(|p| p.size.iter().map(|s| s.value()))
        .fold(f64::INFINITY, f64::min);
    (shortest / super::DEFAULT_MESH_DIVISIONS).min(super::DEFAULT_MESH_CAP)
}

/// 軸ごとの格子線と、パネルの端・面の位置が格子線の何番目か。
struct Grid {
    lines: [Vec<f64>; 3],
    /// 軸ごとの、代表値の添字 → 格子線の添字
    at: [Vec<usize>; 3],
    reps: [Vec<f64>; 3],
}

/// 軸ごとの代表値（パネルの面の位置と端をまとめたもの）。
fn cluster_reps(panels: &[Aligned], tol: f64) -> [Vec<f64>; 3] {
    let mut raw: [Vec<f64>; 3] = Default::default();
    for (_, p) in panels {
        let n = p.normal.index();
        raw[n].push(p.center[n].value());
        for axis in in_plane_axes(n) {
            let (c, half) = (p.center[axis].value(), side_along(p, axis) / 2.0);
            raw[axis].extend([c - half, c + half]);
        }
    }
    raw.map(|v| cluster(v, tol))
}

fn build_grid(panels: &[Aligned], h: f64, tol: f64) -> Grid {
    let reps = cluster_reps(panels, tol);
    let built: Vec<(Vec<f64>, Vec<usize>)> = reps.iter().map(|r| axis_grid(r, h)).collect();
    let mut it = built.into_iter();
    let mut take = || it.next().unwrap_or_default();
    let (l0, a0) = take();
    let (l1, a1) = take();
    let (l2, a2) = take();
    Grid {
        lines: [l0, l1, l2],
        at: [a0, a1, a2],
        reps,
    }
}

/// 軸ごとの代表値と、代表値 → 格子線の添字（格子線そのものは作らない。確保の前の見積り用で、添字は実数で持つ）。
fn grid_positions(panels: &[Aligned], h: f64, tol: f64) -> ([Vec<f64>; 3], [Vec<f64>; 3]) {
    let reps = cluster_reps(panels, tol);
    let at = reps.each_ref().map(|r| {
        let mut at = vec![0.0];
        for w in r.windows(2) {
            at.push(at[at.len() - 1] + divisions(w[0], w[1], h));
        }
        at
    });
    (reps, at)
}

/// 共通の格子が作る節点数の見積り（確保の前に、格子の作り方と同じ規則で数える）。
/// パネルごとの面内の格子点の数の和で、他のパネルの端が足す分割も含む（共有する節点は数え直すので、実際より多め）。
/// 許容差で端が束ねられると、パネルの数え方では見落とす代表値の間の分割（格子線の配列そのもの）が巨大になりうるので、
/// 軸ごとの格子線の数の最大もあわせて見て、大きいほうを返す。パネルが無ければ格子も無いので 0。
pub(super) fn estimated_nodes(panels: &[Aligned], h: f64, tol: f64) -> f64 {
    if panels.is_empty() {
        return 0.0;
    }
    let (reps, at) = grid_positions(panels, h, tol);
    let per_panel: f64 = panels
        .iter()
        .map(|(_, p)| {
            let [u, v] = in_plane_axes(p.normal.index());
            let count = |axis: usize| {
                let (lo, hi) = panel_span(&reps, &at, p, axis);
                hi - lo + 1.0
            };
            count(u) * count(v)
        })
        .sum();
    let longest_axis = at
        .iter()
        .map(|a| a.last().copied().unwrap_or(0.0) + 1.0)
        .fold(0.0, f64::max);
    per_panel.max(longest_axis)
}

/// パネルの軸 `axis` 方向の両端の格子添字（実数。格子線は作らない）。
fn panel_span(
    reps: &[Vec<f64>; 3],
    at: &[Vec<f64>; 3],
    p: &ModalFemPanel,
    axis: usize,
) -> (f64, f64) {
    let (c, half) = (p.center[axis].value(), side_along(p, axis) / 2.0);
    let idx = |x: f64| at[axis][nearest(&reps[axis], x)];
    (idx(c - half), idx(c + half))
}

/// 許容差で面内のどちらかの方向が 1 点に潰れるパネルを、格子線を作る前に入力エラーにする（潰れたパネルは、
/// 束ねられた端の間の巨大な分割だけを作ってから拒否されることになる）。
fn reject_collapsed(panels: &[Aligned], h: f64, tol: f64) -> Result<(), AnalysisError> {
    let (reps, at) = grid_positions(panels, h, tol);
    for (_, p) in panels {
        let collapsed = in_plane_axes(p.normal.index()).into_iter().any(|axis| {
            let (lo, hi) = panel_span(&reps, &at, p, axis);
            hi <= lo
        });
        if collapsed {
            return Err(collapse_error(&p.id));
        }
    }
    Ok(())
}

/// 潰れたパネルのエラー。
fn collapse_error(id: &str) -> AnalysisError {
    invalid(format!(
        "{id}: the panel collapses to a line or a point on the merged grid (size below the merge tolerance)"
    ))
}

/// パネルが占める格子点の範囲（法線の軸の格子添字、面内の 2 軸の格子添字の範囲）。
type Cells = ([usize; 3], [usize; 2], [usize; 2]);

fn panel_cells(grid: &Grid, p: &ModalFemPanel) -> Cells {
    let n = p.normal.index();
    let [u, v] = in_plane_axes(n);
    let idx = |axis: usize, x: f64| grid.at[axis][nearest(&grid.reps[axis], x)];
    let range = |axis: usize| {
        let (c, half) = (p.center[axis].value(), side_along(p, axis) / 2.0);
        [idx(axis, c - half), idx(axis, c + half)]
    };
    let mut base = [0; 3];
    base[n] = idx(n, p.center[n].value());
    (base, range(u), range(v))
}

/// 軸に平行なパネルのメッシュを作る（共通の格子の点が節点。節点は長い軸の順）。
pub(super) fn build(panels: &[Aligned], h: f64, tol: f64) -> Result<AlignedMesh, AnalysisError> {
    if panels.is_empty() {
        return Ok(AlignedMesh {
            coords: Vec::new(),
            panels: Vec::new(),
        });
    }
    reject_collapsed(panels, h, tol)?;
    let grid = build_grid(panels, h, tol);
    let mut keys: HashSet<[usize; 3]> = HashSet::new();
    let mut cells: Vec<Cells> = Vec::new();
    for (_, p) in panels {
        let c = panel_cells(&grid, p);
        let (base, ur, vr) = c;
        let [u, v] = in_plane_axes(p.normal.index());
        for i in ur[0]..=ur[1] {
            for j in vr[0]..=vr[1] {
                let mut k = base;
                (k[u], k[v]) = (i, j);
                keys.insert(k);
            }
        }
        cells.push(c);
    }
    let order = axis_priority(&grid);
    let mut sorted: Vec<[usize; 3]> = keys.into_iter().collect();
    sorted.sort_by_key(|k| order.map(|a| k[a]));
    let id_of: HashMap<[usize; 3], usize> =
        sorted.iter().enumerate().map(|(i, k)| (*k, i)).collect();
    let coords = sorted
        .iter()
        .map(|k| {
            [
                grid.lines[0][k[0]],
                grid.lines[1][k[1]],
                grid.lines[2][k[2]],
            ]
        })
        .collect();
    let out = make_panels(panels, &grid, &cells, &id_of)?;
    check_overlap(&out, &cells)?;
    Ok(AlignedMesh {
        coords,
        panels: out,
    })
}

/// 節点の並べ方の軸の優先順（箱の長い軸が先。ties は軸の番号順）。
fn axis_priority(grid: &Grid) -> [usize; 3] {
    let len = |a: usize| grid.lines[a][grid.lines[a].len() - 1] - grid.lines[a][0];
    let mut order = [0, 1, 2];
    order.sort_by(|a, b| len(*b).total_cmp(&len(*a)).then(a.cmp(b)));
    order
}

fn make_panels(
    panels: &[Aligned],
    grid: &Grid,
    cells: &[Cells],
    id_of: &HashMap<[usize; 3], usize>,
) -> Result<Vec<PanelMesh>, AnalysisError> {
    let mut out = Vec::new();
    for ((source, p), (base, ur, vr)) in panels.iter().zip(cells) {
        let n = p.normal.index();
        let [u, v] = in_plane_axes(n);
        if ur[1] <= ur[0] || vr[1] <= vr[0] {
            return Err(collapse_error(&p.id));
        }
        let mut nodes = Vec::new();
        for i in ur[0]..=ur[1] {
            for j in vr[0]..=vr[1] {
                let mut k = *base;
                (k[u], k[v]) = (i, j);
                nodes.push(id_of[&k]);
            }
        }
        let unit = |a: usize| {
            let mut e = [0.0; 3];
            e[a] = 1.0;
            e
        };
        let mut origin = [0.0; 3];
        origin[n] = grid.lines[n][base[n]];
        out.push(PanelMesh {
            id: p.id.clone(),
            frame: [unit(u), unit(v), unit(n)],
            origin,
            lines: [
                grid.lines[u][ur[0]..=ur[1]].to_vec(),
                grid.lines[v][vr[0]..=vr[1]].to_vec(),
            ],
            nodes,
            source: *source,
            skewed: false,
        });
    }
    Ok(out)
}

/// 同じ平面の同じ要素を 2 枚のパネルが占めていないか（剛性の二重計上）。
fn check_overlap(panels: &[PanelMesh], cells: &[Cells]) -> Result<(), AnalysisError> {
    let mut seen: HashMap<(usize, usize, usize, usize), usize> = HashMap::new();
    for (pi, (p, (base, ur, vr))) in panels.iter().zip(cells).enumerate() {
        let normal = p.frame[2].iter().position(|c| *c == 1.0).unwrap_or(0);
        for i in ur[0]..ur[1] {
            for j in vr[0]..vr[1] {
                if let Some(other) = seen.insert((normal, base[normal], i, j), pi) {
                    return Err(invalid(format!(
                        "Panels {} and {} overlap in the same plane",
                        panels[other].id, p.id
                    )));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod nearest_tests {
    use super::nearest;

    /// 全件を走査する元の規則（同じ距離なら小さい添字）。
    fn linear(reps: &[f64], x: f64) -> usize {
        reps.iter()
            .enumerate()
            .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
            .map_or(0, |(i, _)| i)
    }

    /// 二分探索は全件の走査と同じ添字を返す（端の外、ちょうど中点の同順位、1 点だけの並びを含む）。
    #[test]
    fn nearest_matches_the_linear_scan() {
        let reps = [0.0, 1.0, 3.0, 3.5, 10.0];
        for i in -40..=140 {
            let x = f64::from(i) * 0.1;
            assert_eq!(nearest(&reps, x), linear(&reps, x), "x = {x}");
        }
        assert_eq!(nearest(&[2.0], 5.0), 0);
        assert_eq!(nearest(&[], 1.0), 0);
        // 中点（距離が等しい）は小さい添字
        assert_eq!(nearest(&[0.0, 2.0], 1.0), 0);
    }
}
