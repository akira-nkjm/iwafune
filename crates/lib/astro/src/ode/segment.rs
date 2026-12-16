//! 区間の積分（適応刻み・イベント付き）。`Dop853` の密出力で、区間の途中で条件が成り立つ時刻を求めて止める。
//!
//! 熱のように、入力が区間ごとに滑らかで、途中でスイッチが切り替わる（サーモスタット）系向け。
//! 切り替えの時刻は 1 刻みの中の密出力の補間に対する二分法（`math::bisect`）で求めるので、刻みの端に量子化されない。

use super::dop853::{Control, drive, extend_for_dense, validate};
use super::{Dop853, OdeState};
use crate::AstroError;
use crate::math::bisect;
use core::cell::Cell;

/// 積分の費用の数え上げ。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OdeStats {
    /// 受理した刻みの数
    pub accepted: usize,
    /// 誤差が許容を超えて棄却した刻みの数
    pub rejected: usize,
    /// 右辺の評価の回数
    pub rhs_evals: usize,
    /// イベントで止まった回数
    pub events: usize,
}

impl OdeStats {
    /// 別の区間の数え上げを足す。
    pub fn add(&mut self, other: &Self) {
        self.accepted += other.accepted;
        self.rejected += other.rejected;
        self.rhs_evals += other.rhs_evals;
        self.events += other.events;
    }
}

/// [`Dop853::integrate_segment`] の結果。
#[derive(Debug, Clone)]
pub struct Segment<S> {
    /// 止まった時刻（イベントがなければ区間の終わり）
    pub t: f64,
    /// 止まった時刻の状態
    pub y: S,
    /// イベント（`event` が 0 以下になった）で止まったか
    pub event: bool,
    /// 次の区間の初期刻みの目安（刻み制御の提案）
    pub h_next: f64,
    pub stats: OdeStats,
}

/// 刻み内のイベント時刻の許容幅 [s]（刻みに対する比と、時刻の浮動小数点の粒度の大きい方）。
fn root_tolerance(h: f64, t: f64) -> f64 {
    (1e-9 * h).max(1e-13 * t.abs().max(1.0))
}

/// 1 刻みの中で `event` が 0 になる時刻と、その時刻の状態（密出力の補間）。
fn locate<S: OdeState>(
    event: &impl Fn(f64, &S) -> f64,
    step: &super::dense_output::Step<S>,
    t_new: f64,
) -> (f64, S) {
    let root = bisect(
        |t| event(t, &step.interpolate(t)),
        step.t0,
        t_new,
        root_tolerance(step.h, step.t0),
        100,
    );
    match root {
        Some(t) if t < t_new => (t, step.interpolate(t)),
        _ => (t_new, step.y1.clone()),
    }
}

pub(super) fn integrate_segment<S: OdeState>(
    cfg: &Dop853,
    f: &impl Fn(f64, &S) -> S,
    t0: f64,
    x0: S,
    t1: f64,
    h_start: Option<f64>,
    event: &impl Fn(f64, &S) -> f64,
) -> Result<Segment<S>, AstroError> {
    validate(cfg, t0, &x0, &[t1])?;
    let evals = Cell::new(0usize);
    let fc = |t: f64, x: &S| {
        evals.set(evals.get() + 1);
        f(t, x)
    };
    let mut stats = OdeStats::default();
    let done = |t: f64, y: S, event: bool, h_next: f64, mut stats: OdeStats, evals: usize| {
        stats.rhs_evals = evals;
        stats.events = usize::from(event);
        Ok(Segment {
            t,
            y,
            event,
            h_next,
            stats,
        })
    };
    // 空の区間でも、開始時刻でイベントが成立していればイベントとして返す。
    if event(t0, &x0) <= 0.0 {
        return done(t0, x0, true, h_start.unwrap_or(f64::INFINITY), stats, 0);
    }
    if t1 <= t0 {
        return done(t0, x0, false, h_start.unwrap_or(f64::INFINITY), stats, 0);
    }
    let located = Cell::new(None);
    let dense_failed = Cell::new(None);
    let run = drive(cfg, &fc, t0, x0, t1, h_start, |step, t_new| {
        if event(t_new, &step.y1) <= 0.0 {
            if let Err(e) = extend_for_dense(&fc, step) {
                dense_failed.set(Some(e));
                return Control::Stop;
            }
            located.set(Some(locate(event, step, t_new)));
            Control::Stop
        } else {
            Control::Continue
        }
    })?;
    if let Some(e) = dense_failed.take() {
        return Err(e);
    }
    stats.accepted = run.accepted;
    stats.rejected = run.rejected;
    match located.take() {
        Some((te, ye)) => done(te, ye, true, run.h_next, stats, evals.get()),
        None => done(t1, run.y, false, run.h_next, stats, evals.get()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Dop853 {
        Dop853 {
            rtol: 1e-10,
            atol: 1e-12,
            ..Dop853::default()
        }
    }

    /// dx/dt = −x、x(0) = 1 が 0.3 に下がる時刻は −ln 0.3。刻みの端ではなく密出力の補間で求まる。
    #[test]
    fn event_time_is_located_inside_a_step() {
        let f = |_t: f64, x: &[f64; 1]| [-x[0]];
        let seg = cfg()
            .integrate_segment(f, 0.0, [1.0], 10.0, None, |_t, x: &[f64; 1]| x[0] - 0.3)
            .unwrap();
        assert!(seg.event && seg.stats.events == 1);
        assert!((seg.t - (-(0.3_f64).ln())).abs() < 1e-8, "{}", seg.t);
        assert!((seg.y[0] - 0.3).abs() < 1e-9, "{}", seg.y[0]);
        assert!(seg.stats.accepted >= 1 && seg.stats.rhs_evals >= 12);
    }

    /// 空の区間（`t1 == t0`）でも、開始時刻でイベントが成立していればイベントとして返す。
    #[test]
    fn empty_interval_reports_event_at_start() {
        let f = |_t: f64, x: &[f64; 1]| [-x[0]];
        let seg = cfg()
            .integrate_segment(f, 1.0, [0.2], 1.0, None, |_t, x: &[f64; 1]| x[0] - 0.3)
            .unwrap();
        assert!(seg.event && seg.t == 1.0);
    }

    /// 密出力用の追加段の微分が有限でなければエラーにする（NaN の補間でイベントを黙って刻みの端にしない）。
    #[test]
    fn non_finite_dense_stage_is_an_error() {
        // 最初の刻み h = 0.5 の追加段（刻みの 0.1・0.2 倍の時刻）でだけ NaN を返す。
        let f = |t: f64, _x: &[f64; 1]| {
            if (t - 0.05).abs() < 1e-12 || (t - 0.1).abs() < 1e-12 {
                [f64::NAN]
            } else {
                [1.0]
            }
        };
        let r =
            cfg().integrate_segment(f, 0.0, [0.0], 2.0, Some(0.5), |_t, x: &[f64; 1]| 0.3 - x[0]);
        assert!(r.is_err(), "{r:?}");
    }

    /// 尺度が 0 の成分（atol = 0 で y = 0）があっても、ほかの成分の誤差制御が効く。
    #[test]
    fn zero_scale_component_does_not_disable_error_control() {
        let strict = Dop853 {
            rtol: 1e-10,
            atol: 0.0,
            ..Dop853::default()
        };
        let f = |_t: f64, x: &[f64; 2]| [0.0, -x[1]];
        let seg = strict
            .integrate_segment(f, 0.0, [0.0, 1.0], 10.0, Some(5.0), |_t, _x: &[f64; 2]| 1.0)
            .unwrap();
        assert!((seg.y[1] - (-10.0_f64).exp()).abs() < 1e-8, "{}", seg.y[1]);
    }

    #[test]
    fn first_accepted_step_after_rejection_does_not_grow() {
        // 初期刻みは傾きの不連続点をまたぐ。最初の受理刻みでイベントまで進み、次の刻みの提案を調べる。
        let accepted_end = Cell::new(0.0_f64);
        let f = |t: f64, _x: &[f64; 1]| [if t < 1.0 { 1.0 } else { 2.0 }];
        let event = |t: f64, _x: &[f64; 1]| {
            accepted_end.set(accepted_end.get().max(t));
            0.1 - t
        };
        let seg = cfg()
            .integrate_segment(f, 0.0, [0.0], 2.0, Some(2.0), event)
            .unwrap();
        assert!(seg.event && seg.stats.rejected > 0);
        assert_eq!(seg.stats.accepted, 1);
        assert!((seg.y[0] - 0.1).abs() < 1e-9);
        assert!(seg.h_next <= accepted_end.get());
    }

    /// イベントで止めて、そこから続けても、止めずに積分した結果と同じ。
    #[test]
    fn restarting_after_an_event_matches_the_exact_solution() {
        let f = |_t: f64, x: &[f64; 1]| [-x[0]];
        let first = cfg()
            .integrate_segment(f, 0.0, [1.0], 5.0, None, |_t, x: &[f64; 1]| x[0] - 0.3)
            .unwrap();
        let rest = cfg()
            .integrate_segment(
                f,
                first.t,
                first.y,
                5.0,
                Some(first.h_next),
                |_t, _x: &[f64; 1]| 1.0,
            )
            .unwrap();
        assert!(!rest.event && rest.t == 5.0);
        assert!((rest.y[0] - (-5.0_f64).exp()).abs() < 1e-9, "{}", rest.y[0]);
    }

    /// イベントが起きなければ区間の終わりまで進み、最大刻みを守る。
    #[test]
    fn no_event_runs_to_the_end_and_respects_max_step() {
        let f = |_t: f64, x: &[f64; 1]| [-x[0]];
        let small = Dop853 {
            max_step: 0.1,
            ..cfg()
        };
        let seg = small
            .integrate_segment(f, 0.0, [1.0], 2.0, None, |_t, _x: &[f64; 1]| 1.0)
            .unwrap();
        assert!(!seg.event && seg.t == 2.0);
        assert!(seg.stats.accepted >= 20, "{:?}", seg.stats);
        // 始めからイベントの条件を満たすなら、進まずに返す
        let at_start = cfg()
            .integrate_segment(f, 1.0, [1.0], 2.0, None, |_t, _x: &[f64; 1]| -1.0)
            .unwrap();
        assert!(at_start.event && at_start.t == 1.0);
    }

    /// 同じ問題を `integrate_at` と `integrate_segment` で解くと、刻み制御が 1 つなので同じ刻みを受理し、
    /// 終点の状態はビットまで一致する。厳密解（二体問題の円軌道）との差は、受理した刻みの数 × 1 刻みの許容誤差
    /// （位置の誤差は周期の分だけ増えるので 2π を掛ける）の範囲に入る。
    #[test]
    fn both_entry_points_share_the_step_control() {
        let f = |_t: f64, x: &[f64; 4]| {
            let r3 = (x[0] * x[0] + x[1] * x[1]).powf(1.5);
            [x[2], x[3], -x[0] / r3, -x[1] / r3]
        };
        let tau = core::f64::consts::TAU;
        let x0 = [1.0, 0.0, 0.0, 1.0];
        let by_times = cfg().integrate_at(f, 0.0, x0, &[tau]).unwrap();
        let by_segment = cfg()
            .integrate_segment(f, 0.0, x0, tau, None, |_t, _x: &[f64; 4]| 1.0)
            .unwrap();
        assert!(!by_segment.event && by_segment.t == tau);
        assert_eq!(by_times[0], by_segment.y);
        let c = cfg();
        let bound = by_segment.stats.accepted as f64 * (c.atol + c.rtol * 1.0) * tau;
        let err = ((by_segment.y[0] - 1.0).powi(2) + by_segment.y[1].powi(2)).sqrt();
        assert!(err < bound, "error {err} vs bound {bound}");
    }
}
