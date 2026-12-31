//! 時間積分の本体。出力のサンプルの間を、滑らかな区間に分けて `Dop853` で積分する。
//!
//! - 区間はサンプルの時刻・発熱の区間（モード）の切り替わり・日陰の境（日照率が折れ曲がる時刻。`TimelineEvaluator::shadow_edges`）で分ける。
//! - 外部入熱は右辺の中で時刻ごとに求める（`TimelineEvaluator::at` の幾何とその時刻の関節の姿勢を `absorbed` に渡す）。
//! - ヒータは測る節点の温度が設定温度に届く時刻をイベントとして求めて区間を止め、切り替えて続ける（`HeaterControl`）。

use super::heater_control::HeaterControl;
use super::phases::Phases;
use crate::spec::AnalysisError;
use crate::thermal::environment::ResolvedEnvironment;
use crate::thermal::joints::JointPose;
use crate::thermal::network::Compiled;
use crate::thermal::orbit_heat::{Geometry, absorbed, absorbed_posed};
use sat_astro::ode::{Dop853, OdeStats};
use sat_astro::shadow::ShadowModel;
use sat_astro::timeline::TimelineEvaluator;

/// 区間の端をまとめる幅 [s]（これより近い端は同じ時刻とみなす）。
const MIN_SEGMENT_S: f64 = 1e-6;

/// 区間の端で外部入熱を評価するとき、端から内側へずらす幅 [s]。日陰の境の時刻は `SHADOW_EDGE_TOL_S`（1e-6 s）で求めるので、
/// それより外側にずらして、端の段（積分器は区間の両端でも右辺を評価する）が必ず区間の側の日照を見るようにする
/// （円柱影のように日照が跳ぶ場合に、境の反対側の値を拾わない）。
const EDGE_INSET_S: f64 = 5e-6;

/// 1 つの区間の中でヒータの切り替えで止まってよい回数（帯の幅が下限以上なら起きない。起きたら入力か実装の誤り）。
const MAX_EVENTS_PER_SEGMENT: usize = 100_000;

/// 1 つのサンプルの間で、分割が足してよい境界の数（全区間の合計）。これを超える分割（最大刻みが区間に対して小さすぎる、
/// または細かい最大刻みで分ける発熱の区間が多すぎる）は、境界を確保する前に誤りにする（`max_step` の極小な値で、
/// 積分の前に境界の確保だけでメモリを使い切らないため。区間ごとに数えると、区間の数だけ確保が増える）。
/// 24 分割（60 s を 1e-6 s の最大刻みで）のような実用の細かさは通る。
pub(super) const MAX_SPLIT_POINTS: f64 = 1000.0;

/// 最大刻みが極小で、1 区間の刻みの数が上限（`max_steps`）を超えそうな長い区間を、等分に分ける。
/// 発熱の区間が 1 つだけだと周期の境界で分けないので（極小の周期で境界を際限なく数えない）、
/// 刻みの上限が決める最少の刻みの数（長さ / `max_step`）が上限の半分（棄却の分の余裕）を超える区間だけをここで分ける。
/// 最大刻みが無い（無限）なら、区間は変えない。全区間で足す境界の数が [`MAX_SPLIT_POINTS`] を超えるなら、
/// 境界を 1 つも足す前に誤りにする。
pub(super) fn split_for_step_cap(
    cuts: &[f64],
    max_step: f64,
    max_steps: usize,
) -> Result<Vec<f64>, AnalysisError> {
    let chunk = max_step * (max_steps / 2) as f64;
    let parts: Vec<f64> = cuts
        .windows(2)
        .map(|w| {
            if chunk.is_finite() && chunk > 0.0 {
                ((w[1] - w[0]) / chunk).ceil().max(1.0)
            } else {
                1.0
            }
        })
        .collect();
    // 非有限（長さ / chunk が溢れる）も含めて、確保の前に弾く（無限大は上限を超え、NaN は和を NaN にする）。
    let added: f64 = parts.iter().map(|n| n - 1.0).sum();
    if added.is_nan() || added > MAX_SPLIT_POINTS {
        return Err(AnalysisError::InvalidInput(format!(
            "The maximum time step is too small for the interval [{} s, {} s]: splitting it would add more than {} boundaries",
            cuts[0],
            cuts[cuts.len() - 1],
            MAX_SPLIT_POINTS
        )));
    }
    let mut out = vec![cuts[0]];
    for (w, &n) in cuts.windows(2).zip(&parts) {
        for k in 1..n as usize {
            out.push(w[0] + (w[1] - w[0]) * k as f64 / n);
        }
        out.push(w[1]);
    }
    Ok(out)
}

/// 時間積分の道具（入熱・発熱の区間・積分器）。
pub(super) struct Simulation<'a> {
    pub net: &'a Compiled,
    pub env: &'a ResolvedEnvironment,
    pub phases: &'a Phases,
    pub timeline: &'a TimelineEvaluator<'a>,
    pub space_k: f64,
    pub cfg: Dop853,
    pub shadow: ShadowModel,
}

/// 積分の結果。
pub(super) struct Run {
    /// サンプルごとの節点温度 [K]
    pub history: Vec<Vec<f64>>,
    /// サンプルごとの外部入熱の合計 [W]
    pub absorbed: Vec<f64>,
    /// サンプルごとの関節の姿勢（入熱に使ったもの）
    pub poses: Vec<Vec<JointPose>>,
    pub cost: OdeStats,
    pub segments: usize,
}

/// 積分の途中経過（続きの刻みの目安と費用）。
struct Progress {
    h: Option<f64>,
    cost: OdeStats,
    segments: usize,
    pose: Vec<JointPose>,
}

impl Simulation<'_> {
    /// 各サンプルの時刻 `t` の温度（初期値 `temps` から）と外部入熱の合計を求める。
    pub fn run(
        &self,
        t: &[f64],
        mut temps: Vec<f64>,
        control: &mut HeaterControl,
    ) -> Result<Run, AnalysisError> {
        let mut history = Vec::with_capacity(t.len());
        let mut absorbed_total = Vec::with_capacity(t.len());
        let mut poses = Vec::with_capacity(t.len());
        let mut progress = Progress {
            h: None,
            cost: OdeStats::default(),
            segments: 0,
            pose: Vec::new(),
        };
        for (i, &ti) in t.iter().enumerate() {
            let g = self.geometry(ti);
            progress.pose = self.net.motion.at(g.t_s, g.targets, &progress.pose);
            let q_ext = absorbed(self.net, self.env, &g, &progress.pose);
            absorbed_total.push(q_ext.iter().sum());
            poses.push(progress.pose.clone());
            let t_next = t.get(i + 1).copied();
            // 区間の始めの状態（働くか・設定温度に届いているか）を決めてから、その時刻の発熱を記録する
            control.begin_segment(ti, &temps, self.phases.units_at(ti));
            history.push(temps.clone());
            control.record_power();
            if let Some(next) = t_next {
                self.advance(ti, next, &mut temps, control, &mut progress)?;
            }
        }
        Ok(Run {
            history,
            absorbed: absorbed_total,
            poses,
            cost: progress.cost,
            segments: progress.segments,
        })
    }

    fn geometry(&self, t: f64) -> Geometry {
        Geometry::from_sample(&self.timeline.at(t))
    }

    /// 区間 `[a, b]` の中の時刻 `t` の入熱の幾何時刻（端は `EDGE_INSET_S` だけ内側。短い区間は中点）。
    fn inside(a: f64, b: f64, t: f64) -> f64 {
        if b - a > 2.0 * EDGE_INSET_S {
            t.clamp(a + EDGE_INSET_S, b - EDGE_INSET_S)
        } else {
            0.5 * (a + b)
        }
    }

    /// サンプルの間 `[a, b]` の区間の端（`a` と `b` を含む昇順）。
    fn cuts(&self, a: f64, b: f64) -> Result<Vec<f64>, AnalysisError> {
        let mut inner = self.phases.boundaries(a, b);
        inner.extend(self.timeline.shadow_edges(a, b));
        inner.sort_by(f64::total_cmp);
        let mut cuts = vec![a];
        for t in inner {
            if t - cuts[cuts.len() - 1] > MIN_SEGMENT_S && b - t > MIN_SEGMENT_S {
                cuts.push(t);
            }
        }
        cuts.push(b);
        split_for_step_cap(&cuts, self.cfg.max_step, self.cfg.max_steps)
    }

    /// `[a, b]` を区間に分けて、温度 `temps` を `b` まで進める。
    fn advance(
        &self,
        a: f64,
        b: f64,
        temps: &mut Vec<f64>,
        control: &mut HeaterControl,
        progress: &mut Progress,
    ) -> Result<(), AnalysisError> {
        for w in self.cuts(a, b)?.windows(2) {
            let mid = 0.5 * (w[0] + w[1]);
            // 最初の区間も同じ: 始点に近い（1 µs 以内の）境界は落ちるので、発熱の区間と通電台数は区間の中点で決める
            control.begin_segment(w[0], temps, self.phases.units_at(mid));
            self.segment(w[0], w[1], temps, control, progress)?;
        }
        Ok(())
    }

    /// 滑らかな 1 区間 `[a, b]`（発熱の区間は一定、ヒータの状態は切り替えまで一定）を積分する。
    fn segment(
        &self,
        a: f64,
        b: f64,
        temps: &mut Vec<f64>,
        control: &mut HeaterControl,
        progress: &mut Progress,
    ) -> Result<(), AnalysisError> {
        progress.segments += 1;
        let base = self.phases.at(0.5 * (a + b));
        let (mut t, mut events) = (a, 0);
        while t < b {
            let q_fixed = control.heat(base);
            let f = |tn: f64, x: &Vec<f64>| {
                let t_heat = if self.shadow == ShadowModel::Cylindrical {
                    Self::inside(a, b, tn)
                } else {
                    tn
                };
                let g = self.geometry(t_heat);
                // 試行時刻は前後しうるため、関節の記憶は出力サンプルでだけ進める（角速度の上限も、区間の始めのサンプルから掛ける）。
                let pose = self.net.motion.at(g.t_s, g.targets, &progress.pose);
                // 覆い・向き合いと内部の見え方は関節の姿勢で変わるので、宇宙へと節点間の放射の係数も同じ姿勢のもの（丸めた角度の組ごとの評価器から）
                let (mut q, space) = absorbed_posed(self.net, self.env, &g, &pose);
                for (qi, fi) in q.iter_mut().zip(&q_fixed) {
                    *qi += fi;
                }
                let links = self.net.links_at(&pose);
                let radiation = (
                    space.as_deref().unwrap_or(&self.net.space),
                    links.as_deref().unwrap_or(&self.net.rad).as_slice(),
                );
                self.net.derivative_with(radiation, x, &q, self.space_k)
            };
            let seg = self.cfg.integrate_segment(
                f,
                t,
                std::mem::take(temps),
                b,
                progress.h,
                |_, x| control.margin(x),
            )?;
            control.account(t, seg.t, &seg.y);
            progress.cost.add(&seg.stats);
            progress.h = Some(seg.h_next);
            *temps = seg.y;
            t = seg.t;
            if seg.event {
                control.switch(t, temps);
                events += 1;
                if events > MAX_EVENTS_PER_SEGMENT {
                    return Err(AnalysisError::InvalidInput(
                        "Heater switching did not settle (too many switchings in one interval)"
                            .to_owned(),
                    ));
                }
            }
        }
        Ok(())
    }
}
