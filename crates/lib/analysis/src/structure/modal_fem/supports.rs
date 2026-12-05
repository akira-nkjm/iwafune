//! 拘束。種類（`base_fixed`・`rails`・`tabs`・`fixed`・`free`）を、固定する自由度の一覧に直す。
//! 面・辺は、節点全体を囲む箱（外接の箱）の面・辺で、許容差の内にある節点を選ぶ。

use super::input::{
    ModalFemAxis, ModalFemFace, ModalFemFixedItem, ModalFemSupport, ModalFemTarget,
};
use super::mesh::Mesh;
use crate::spec::{AnalysisError, Check, Verdict, quantity_text};
use sat_units::typed::Length;

/// レールの辺に許容差の内の節点が無いとき、最も近い節点まで探す距離の上限（箱の機軸に直角な短いほうの辺に対する比）。
/// 節点が辺から外れる原因は、突き合わせたパネルの端が相手の中央面から板厚の半分ずれることなどで、
/// 数 mm（箱の 1 割より小さい）で収まる。それより遠い節点は別の部位なので、選ばずに誤りにする（黙って別の拘束にしない）。
pub const RAIL_REACH_FRACTION: f64 = 0.1;
/// 判定のキー: レールの支持に、辺の上でなく最も近い節点を使った（距離を添えた記述）。
pub const RAIL_REACH_KEY: &str = "modal_fem_rail_reach";

/// 軸の名前（拘束の説明文用）。
const AXIS_NAMES: [&str; 3] = ["x", "y", "z"];

/// 節点の全自由度（並進 3 + 回転 3）。
const ALL: [usize; 6] = [0, 1, 2, 3, 4, 5];
/// 並進の 3 自由度。
const TRANSLATIONS: [usize; 3] = [0, 1, 2];

/// 拘束の選び方に必要なもの。
struct Selector<'a> {
    mesh: &'a Mesh,
    lo: [f64; 3],
    hi: [f64; 3],
    tol: f64,
    fixed: Vec<bool>,
    /// 辺の上でなく最も近い節点を使った箇所（「辺 距離」の記述）
    nearest: Vec<(String, f64)>,
}

/// 候補のうち、基準に最も近い節点の層。
struct Layer {
    nodes: Vec<usize>,
    /// 最も近い節点までの距離
    nearest: f64,
}

impl Layer {
    /// 距離が `tol` 以下の節点（無ければ、最も近い節点から `tol` の内の層。最も近い距離が `reach` を超えれば `None`）。
    fn pick(
        candidates: &[usize],
        tol: f64,
        reach: f64,
        dist: impl Fn(usize) -> f64,
    ) -> Option<Self> {
        let nearest = candidates
            .iter()
            .map(|n| dist(*n))
            .fold(f64::INFINITY, f64::min);
        if !nearest.is_finite() || nearest > tol.max(reach) {
            return None;
        }
        let limit = if nearest <= tol { tol } else { nearest + tol };
        let nodes = candidates
            .iter()
            .copied()
            .filter(|n| dist(*n) <= limit)
            .collect();
        Some(Self { nodes, nearest })
    }
}

impl Selector<'_> {
    fn on_face(&self, node: usize, face: ModalFemFace) -> bool {
        let a = face.axis().index();
        let extreme = if face.is_max() {
            self.hi[a]
        } else {
            self.lo[a]
        };
        (self.mesh.coords[node][a] - extreme).abs() <= self.tol
    }

    /// 条件に合う節点の `comps` を固定する。合う節点が無ければ入力の誤り。
    fn fix_where(
        &mut self,
        what: &str,
        comps: &[usize],
        pred: impl Fn(&Self, usize) -> bool,
    ) -> Result<(), AnalysisError> {
        let nodes: Vec<usize> = (0..self.mesh.node_count())
            .filter(|n| pred(self, *n))
            .collect();
        if nodes.is_empty() {
            return Err(AnalysisError::InvalidInput(format!(
                "Support {what} selects no nodes"
            )));
        }
        for n in nodes {
            for c in comps {
                self.fixed[n * 6 + c] = true;
            }
        }
        Ok(())
    }

    fn fix_item(&mut self, item: &ModalFemFixedItem) -> Result<(), AnalysisError> {
        let comps: &[usize] = if item.clamp { &ALL } else { &TRANSLATIONS };
        match &item.target {
            ModalFemTarget::Face { face } => {
                self.fix_where("face", comps, |s, n| s.on_face(n, *face))
            }
            ModalFemTarget::Edge { faces } => {
                if faces[0].axis() == faces[1].axis() {
                    return Err(AnalysisError::InvalidInput(
                        "An edge needs two faces on different axes".to_owned(),
                    ));
                }
                self.fix_where("edge", comps, |s, n| {
                    s.on_face(n, faces[0]) && s.on_face(n, faces[1])
                })
            }
            ModalFemTarget::Point { position } => {
                let p = position.map(|x| x.value());
                let d2 = |n: usize| -> f64 {
                    (0..3)
                        .map(|a| (self.mesh.coords[n][a] - p[a]).powi(2))
                        .sum()
                };
                let best = (0..self.mesh.node_count()).min_by(|a, b| d2(*a).total_cmp(&d2(*b)));
                self.fix_where("point", comps, |_, n| Some(n) == best)
            }
        }
    }

    /// レール: 機軸に平行な 4 本の辺の横方向と、8 つの角の機軸方向。
    /// 外接の箱の辺の上（許容差の内）に節点があればそれを使う。無い辺は、辺に最も近い節点（[`RAIL_REACH_FRACTION`] の内）を使い、
    /// その距離を記録する。それでも無ければ入力の誤り。
    fn rails(&mut self, axis: ModalFemAxis) -> Result<(), AnalysisError> {
        let a = axis.index();
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        let reach = RAIL_REACH_FRACTION * (self.hi[b] - self.lo[b]).min(self.hi[c] - self.lo[c]);
        let all: Vec<usize> = (0..self.mesh.node_count()).collect();
        for (vb, sb) in [(self.lo[b], '-'), (self.hi[b], '+')] {
            for (vc, sc) in [(self.lo[c], '-'), (self.hi[c], '+')] {
                let name = format!("{sb}{} {sc}{}", AXIS_NAMES[b], AXIS_NAMES[c]);
                // 辺（機軸に平行な直線）までの横方向の距離（軸ごとの大きいほう）
                let across = |n: usize| {
                    let x = self.mesh.coords[n];
                    (x[b] - vb).abs().max((x[c] - vc).abs())
                };
                let line = Layer::pick(&all, self.tol, reach, across)
                    .ok_or_else(|| self.no_rail_node(&name, "edge", reach))?;
                let mut ends = Vec::new();
                for end in [self.lo[a], self.hi[a]] {
                    let along = |n: usize| (self.mesh.coords[n][a] - end).abs();
                    let corner = Layer::pick(&line.nodes, self.tol, reach, along)
                        .ok_or_else(|| self.no_rail_node(&name, "corner", reach))?;
                    ends.push((corner, end));
                }
                self.fix(&line, &[b, c], format!("{name} edge"));
                for (corner, end) in ends {
                    let side = if end == self.lo[a] { '-' } else { '+' };
                    self.fix(
                        &corner,
                        &[a],
                        format!("{name} corner at {side}{}", AXIS_NAMES[a]),
                    );
                }
            }
        }
        Ok(())
    }

    /// 層の節点の `comps` を固定し、辺の上でなければ（許容差の外なら）その距離を記録する。
    fn fix(&mut self, layer: &Layer, comps: &[usize], what: String) {
        for n in &layer.nodes {
            for c in comps {
                self.fixed[n * 6 + c] = true;
            }
        }
        if layer.nearest > self.tol {
            self.nearest.push((what, layer.nearest));
        }
    }

    /// レールの辺・角に節点が無いときの誤り（原因と直し方を添える）。
    fn no_rail_node(&self, name: &str, what: &str, reach: f64) -> AnalysisError {
        AnalysisError::InvalidInput(format!(
            "Support rails selects no nodes at the {what} of the box edge {name}: no node lies within {} or, failing that, within {} (a tenth of the shorter side of the box) of it. The panels must reach the outer edges of the body: make the panel edges meet at the corners, raise `analysis.structure.modal.joint_tolerance`, or choose another launch support",
            quantity_text::<Length>(self.tol),
            quantity_text::<Length>(reach),
        ))
    }

    /// 最も近い節点を使った箇所の記述（無ければ `None`）。
    fn reach_check(&self) -> Option<Check> {
        let farthest = self.nearest.iter().map(|(_, d)| *d).fold(0.0, f64::max);
        if self.nearest.is_empty() {
            return None;
        }
        let places: Vec<String> = self
            .nearest
            .iter()
            .map(|(w, d)| format!("{w} ({})", quantity_text::<Length>(*d)))
            .collect();
        Some(Check::new(
            RAIL_REACH_KEY,
            "Rail supports use the nearest nodes",
            Verdict::Ok,
            format!(
                "No node lies on the edges of the outer box within {}, so the rails fix the nearest nodes instead, up to {} from the edge: {}",
                quantity_text::<Length>(self.tol),
                quantity_text::<Length>(farthest),
                places.join(", "),
            ),
        ))
    }

    /// タブ: 面の、機軸に平行な 2 本の辺の並進。
    fn tabs(&mut self, face: ModalFemFace, axis: ModalFemAxis) -> Result<(), AnalysisError> {
        let n_axis = face.axis().index();
        if n_axis == axis.index() {
            return Err(AnalysisError::InvalidInput(
                "Tabs need a face parallel to the launch axis".to_owned(),
            ));
        }
        let t = 3 - n_axis - axis.index();
        for side in ModalFemFace::ALL
            .into_iter()
            .filter(|f| f.axis().index() == t)
        {
            let edge = format!("tabs at the {} {} edge", face.as_str(), side.as_str());
            self.fix_where(&edge, &TRANSLATIONS, |s, n| {
                s.on_face(n, face) && s.on_face(n, side)
            })?;
        }
        Ok(())
    }
}

/// 拘束の結果: 固定する自由度（全体の自由度 = 節点 × 6 + 成分。`true` が固定）と、拘束の選び方の記述。
pub struct Constraint {
    pub fixed: Vec<bool>,
    pub checks: Vec<Check>,
}

/// 拘束で固定する自由度。
pub fn fixed_dofs(
    mesh: &Mesh,
    support: &ModalFemSupport,
    launch_axis: ModalFemAxis,
    tol: f64,
) -> Result<Constraint, AnalysisError> {
    let (lo, hi) = mesh.bounds();
    let mut s = Selector {
        mesh,
        lo,
        hi,
        tol,
        fixed: vec![false; mesh.node_count() * 6],
        nearest: Vec::new(),
    };
    match support {
        ModalFemSupport::Free => {}
        ModalFemSupport::BaseFixed { face } => {
            s.fix_where("base_fixed", &ALL, |s, n| s.on_face(n, *face))?;
        }
        ModalFemSupport::Rails => s.rails(launch_axis)?,
        ModalFemSupport::Tabs { face } => s.tabs(*face, launch_axis)?,
        ModalFemSupport::Fixed { items } => {
            for item in items {
                s.fix_item(item)?;
            }
        }
    }
    let checks = s.reach_check().into_iter().collect();
    Ok(Constraint {
        fixed: s.fixed,
        checks,
    })
}
