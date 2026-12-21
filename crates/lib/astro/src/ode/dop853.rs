// This file is a port of dop853.f by E. Hairer and G. Wanner, used under the following license
// (also reproduced in THIRD-PARTY-NOTICES.md).
//
// Copyright (c) 2004, UNIGE
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
//
// - Redistributions of source code must retain the above copyright
// notice, this list of conditions and the following disclaimer.
//
// - Redistributions in binary form must reproduce the above copyright
// notice, this list of conditions and the following disclaimer in the
// documentation and/or other materials provided with the distribution.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS “AS
// IS” AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED
// TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A
// PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE REGENTS OR
// CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
// EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
// PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
// PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
// LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
// NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

//! DOP853（Dormand–Prince 8(5,3)、7 次の密出力付き）の本体。
//!
//! Hairer の `dop853.f` を移植し、任意の [`OdeState`] に一般化したもの。状態の操作は `axpy` だけで行い、
//! 誤差評価だけ成分（`as_slice`）を見る。密出力は「`y0 + Σ w_j(s)·k_j`」の形に直して、
//! 補間点ごとに重み `w_j` を計算する（状態型に成分からの構築を要求しないため）。

use super::Dop853;
use super::OdeState;
use super::dense_output::Step;
use super::dop853_coeffs::{A, C, E3, E5, N_STAGES, N_STAGES_EXTENDED};
use crate::AstroError;

/// 公式の次数（刻み制御の指数に使う）。
const ORDER: f64 = 8.0;
/// 安全係数。
const SAFETY: f64 = 0.9;
/// PI 制御の β（Hairer の推奨値）。
const BETA: f64 = 0.04;
/// 刻みの縮小・拡大の上限（h_new/h ∈ [0.333, 6]）。
const SHRINK_LIMIT: f64 = 0.333;
const GROW_LIMIT: f64 = 6.0;
/// 連続して棄却してよい回数。
const MAX_REJECTIONS: usize = 50;

/// 受理したときの刻みの縮み率（`h_new = h / 返り値`。PI 制御）。`fac11 = err^expo`、`facold` は直前の誤差。
/// 棄却の直後は刻みを拡大しない。
fn accept_factor(fac11: f64, facold: f64, after_rejection: bool) -> f64 {
    let min = if after_rejection {
        1.0
    } else {
        1.0 / GROW_LIMIT
    };
    (fac11 / facold.powf(BETA) / SAFETY).clamp(min, 1.0 / SHRINK_LIMIT)
}

/// 棄却したときの刻みの縮み率（`h_new = h / 返り値`）。
fn reject_factor(fac11: f64) -> f64 {
    (1.0 / SHRINK_LIMIT).min(fac11 / SAFETY)
}

/// 誤差ノルムの指数。
fn error_exponent() -> f64 {
    1.0 / ORDER - BETA * 0.2
}

pub(super) fn is_finite<S: OdeState>(x: &S) -> bool {
    x.as_slice().iter().all(|v| v.is_finite())
}

/// `y0 + h Σ_j row[j] k_j`
fn stage_state<S: OdeState>(y0: &S, k: &[S], row: &[f64], h: f64) -> S {
    let mut ys = y0.clone();
    for (a, kj) in row.iter().zip(k.iter()) {
        if *a != 0.0 {
            ys = ys.axpy(h * a, kj);
        }
    }
    ys
}

fn scale(cfg: &Dop853, y0: f64, y1: f64) -> f64 {
    cfg.atol + cfg.rtol * y0.abs().max(y1.abs())
}

/// 1 ステップの試行。返り値は（ステップ、誤差ノルム）。追加段（密出力用）は受理後に計算する。
fn try_step<S: OdeState>(
    cfg: &Dop853,
    f: &impl Fn(f64, &S) -> S,
    t: f64,
    y0: &S,
    k0: &S,
    h: f64,
) -> Result<(Step<S>, f64), AstroError> {
    let mut k: Vec<S> = Vec::with_capacity(N_STAGES_EXTENDED);
    k.push(k0.clone());
    for stage in 1..N_STAGES {
        let ys = stage_state(y0, &k, &A[stage][..stage], h);
        if !is_finite(&ys) {
            return Err(not_finite(t));
        }
        k.push(f(t + C[stage] * h, &ys));
    }
    let y1 = stage_state(y0, &k, &A[N_STAGES][..N_STAGES], h);
    let k_end = f(t + h, &y1);
    if !is_finite(&y1) || !is_finite(&k_end) {
        return Err(not_finite(t));
    }
    let err = error_norm(cfg, y0, &y1, &k, h);
    k.push(k_end);
    Ok((
        Step {
            t0: t,
            h,
            y0: y0.clone(),
            y1,
            k,
        },
        err,
    ))
}

/// 受理したステップに密出力用の追加段（k13..k15）を足す。
/// 追加段の状態や微分が有限でなければエラー（NaN のまま補間して、イベントや出力を黙って誤らないように）。
pub(super) fn extend_for_dense<S: OdeState>(
    f: &impl Fn(f64, &S) -> S,
    step: &mut Step<S>,
) -> Result<(), AstroError> {
    for stage in (N_STAGES + 1)..N_STAGES_EXTENDED {
        let ys = stage_state(&step.y0, &step.k, &A[stage][..stage], step.h);
        let t_stage = step.t0 + C[stage] * step.h;
        if !is_finite(&ys) {
            return Err(not_finite(t_stage));
        }
        let kj = f(t_stage, &ys);
        if !is_finite(&kj) {
            return Err(not_finite(t_stage));
        }
        step.k.push(kj);
    }
    Ok(())
}

fn error_norm<S: OdeState>(cfg: &Dop853, y0: &S, y1: &S, k: &[S], h: f64) -> f64 {
    let (y0s, y1s) = (y0.as_slice(), y1.as_slice());
    let n = y0s.len().max(1);
    let mut err3 = 0.0;
    let mut err5 = 0.0;
    for i in 0..y0s.len() {
        let sc = scale(cfg, y0s[i], y1s[i]);
        let mut e3 = 0.0;
        let mut e5 = 0.0;
        for (stage, kj) in k.iter().enumerate().take(N_STAGES) {
            let v = kj.as_slice()[i];
            e3 += E3[stage] * v;
            e5 += E5[stage] * v;
        }
        // 尺度が 0（atol = 0 で y が 0）の成分は、誤差が 0 なら無視し、0 でなければ無限大（棄却）にする。
        // 0/0 の NaN が全体の誤差ノルムを NaN にして、誤差制御を無効にするのを防ぐ。
        let ratio = |e: f64| {
            if sc > 0.0 {
                e / sc
            } else if e == 0.0 {
                0.0
            } else {
                f64::INFINITY
            }
        };
        let (r3, r5) = (ratio(e3), ratio(e5));
        // 無限大のまま 2 乗和に入れると `h·err5·√(1/(n·deno))` が ∞·0 の NaN になり、棄却されず受理される。合成の前に棄却する。
        if r3.is_infinite() || r5.is_infinite() {
            return f64::INFINITY;
        }
        err3 += r3.powi(2);
        err5 += r5.powi(2);
    }
    let deno = if err5 + 0.01 * err3 > 0.0 {
        err5 + 0.01 * err3
    } else {
        1.0
    };
    h.abs() * err5 * (1.0 / (n as f64 * deno)).sqrt()
}

/// 初期刻み（Hairer の `hinit`）。
fn initial_step<S: OdeState>(
    cfg: &Dop853,
    f: &impl Fn(f64, &S) -> S,
    t0: f64,
    y0: &S,
    k0: &S,
    span: f64,
) -> f64 {
    let h_max = cfg.max_step.min(span);
    let (ys, ks) = (y0.as_slice(), k0.as_slice());
    let (mut dny, mut dnf) = (0.0, 0.0);
    for (y, k) in ys.iter().zip(ks.iter()) {
        let sc = scale(cfg, *y, *y).max(f64::MIN_POSITIVE);
        dny += (y / sc) * (y / sc);
        dnf += (k / sc) * (k / sc);
    }
    let h0 = if dnf <= 1e-10 || dny <= 1e-10 {
        1e-6
    } else {
        0.01 * (dny / dnf).sqrt()
    }
    .min(h_max);
    let y1 = y0.axpy(h0, k0);
    let k1 = f(t0 + h0, &y1);
    let mut der2 = 0.0;
    for ((y, a), b) in ys.iter().zip(ks.iter()).zip(k1.as_slice().iter()) {
        let d = (b - a) / scale(cfg, *y, *y).max(f64::MIN_POSITIVE);
        der2 += d * d;
    }
    let der2 = der2.sqrt() / h0;
    let der12 = der2.abs().max(dnf.sqrt());
    let h1 = if der12 <= 1e-15 {
        (h0 * 1e-3).max(1e-6)
    } else {
        (0.01 / der12).powf(1.0 / ORDER)
    };
    (100.0 * h0).min(h1).min(h_max)
}

pub(super) fn not_finite(t: f64) -> AstroError {
    AstroError::InvalidInput(format!("Non-finite value during integration (t = {t})"))
}

/// 受理した刻みのあとに駆動側が返す指示。
pub(super) enum Control {
    /// 次の刻みへ進む
    Continue,
    /// ここで止める（イベントなど。止めた時刻の状態は駆動側のフックが持つ）
    Stop,
}

/// 刻み制御の駆動の結果。
pub(super) struct Driven<S> {
    /// 最後に受理した刻みの終わりの状態（`Stop` で止めたときも同じ）
    pub(super) y: S,
    /// 次の刻みの提案
    pub(super) h_next: f64,
    /// 受理した刻みの数
    pub(super) accepted: usize,
    /// 棄却した刻みの数
    pub(super) rejected: usize,
}

/// 適応刻みの受理・棄却・刻みの更新のループ（この 1 か所だけ。`integrate_at` と `integrate_segment` が共有する）。
///
/// `t0` から `t_end`（`t_end > t0`）まで進める。受理した刻みごとに `on_accept(&mut step, t_new)` を呼ぶ
/// （`step.t0..t_new` が受理した刻み。密出力が要るなら、フックが `extend_for_dense` を呼ぶ）。
/// `h_start` が `None` なら初期刻みを自動で決める。
pub(super) fn drive<S: OdeState>(
    cfg: &Dop853,
    f: &impl Fn(f64, &S) -> S,
    t0: f64,
    x0: S,
    t_end: f64,
    h_start: Option<f64>,
    mut on_accept: impl FnMut(&mut Step<S>, f64) -> Control,
) -> Result<Driven<S>, AstroError> {
    let (mut t, mut y) = (t0, x0);
    let mut k0 = f(t, &y);
    let mut h = h_start.map_or_else(
        || initial_step(cfg, f, t0, &y, &k0, t_end - t0),
        |h| h.min(cfg.max_step),
    );
    let (mut facold, mut rejections) = (1e-4_f64, 0usize);
    let (mut accepted, mut rejected) = (0usize, 0usize);
    let expo = error_exponent();
    for _ in 0..cfg.max_steps {
        h = h.min(t_end - t);
        if 0.1 * h <= t.abs() * f64::EPSILON || h <= 0.0 {
            return Err(AstroError::InvalidInput(format!(
                "DOP853 step size became too small (t = {t})"
            )));
        }
        let (mut step, err) = try_step(cfg, f, t, &y, &k0, h)?;
        let fac11 = err.powf(expo);
        if err > 1.0 {
            rejections += 1;
            rejected += 1;
            if rejections > MAX_REJECTIONS {
                return Err(AstroError::InvalidInput(format!(
                    "DOP853 cannot meet the tolerance (t = {t})"
                )));
            }
            h /= reject_factor(fac11);
            continue;
        }
        accepted += 1;
        let h_next = (h / accept_factor(fac11, facold, rejections > 0)).min(cfg.max_step);
        rejections = 0;
        facold = err.max(1e-4);
        let t_new = if h == t_end - t { t_end } else { t + h };
        let stopped = matches!(on_accept(&mut step, t_new), Control::Stop);
        if stopped || t_new >= t_end {
            return Ok(Driven {
                y: step.y1,
                h_next,
                accepted,
                rejected,
            });
        }
        k0 = step.k[N_STAGES].clone();
        (y, t, h) = (step.y1, t_new, h_next);
    }
    Err(AstroError::InvalidInput(format!(
        "DOP853 exceeded the maximum step count {}",
        cfg.max_steps
    )))
}

/// `t0` から昇順の `times` までを積分し、各時刻での密出力の値を返す。
pub(super) fn integrate_at<S: OdeState>(
    cfg: &Dop853,
    f: &impl Fn(f64, &S) -> S,
    t0: f64,
    x0: S,
    times: &[f64],
) -> Result<Vec<S>, AstroError> {
    validate(cfg, t0, &x0, times)?;
    let mut out = Vec::with_capacity(times.len());
    let mut idx = 0;
    while idx < times.len() && times[idx] <= t0 {
        out.push(x0.clone());
        idx += 1;
    }
    let Some(&t_end) = times.last() else {
        return Ok(out);
    };
    if idx == times.len() {
        return Ok(out);
    }
    let mut dense_failed = None;
    drive(cfg, f, t0, x0, t_end, None, |step, t_new| {
        if idx < times.len() && times[idx] <= t_new {
            if let Err(e) = extend_for_dense(f, step) {
                dense_failed = Some(e);
                return Control::Stop;
            }
            while idx < times.len() && times[idx] <= t_new {
                let ti = times[idx];
                out.push(if ti >= t_new {
                    step.y1.clone()
                } else {
                    step.interpolate(ti)
                });
                idx += 1;
            }
        }
        Control::Continue
    })?;
    if let Some(e) = dense_failed {
        return Err(e);
    }
    Ok(out)
}

pub(super) fn validate<S: OdeState>(
    cfg: &Dop853,
    t0: f64,
    x0: &S,
    times: &[f64],
) -> Result<(), AstroError> {
    if !(cfg.rtol > 0.0 || cfg.atol > 0.0) || !cfg.rtol.is_finite() || !cfg.atol.is_finite() {
        return Err(AstroError::InvalidInput("Invalid DOP853 tolerance".into()));
    }
    if cfg.max_step.is_nan() || cfg.max_step <= 0.0 {
        return Err(AstroError::InvalidInput(
            "DOP853 maximum step must be positive".into(),
        ));
    }
    if !t0.is_finite() || !is_finite(x0) || times.iter().any(|t| !t.is_finite()) {
        return Err(not_finite(t0));
    }
    if times.windows(2).any(|w| w[1] < w[0]) {
        return Err(AstroError::InvalidInput(
            "Time list is not in ascending order".into(),
        ));
    }
    if times.first().is_some_and(|&t| t < t0) {
        return Err(AstroError::InvalidInput(
            "Time list has a time before the start time".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::Dop853;

    /// 尺度が 0（atol = 0 で y が 0）の成分に非零の誤差があれば、誤差ノルムは NaN ではなく無限大（棄却）。
    #[test]
    fn a_nonzero_error_on_a_zero_scale_component_is_rejected() {
        let cfg = Dop853 {
            rtol: 1e-10,
            atol: 0.0,
            ..Dop853::default()
        };
        let mut k = vec![[0.0_f64]; super::N_STAGES];
        k[0] = [1.0];
        let norm = super::error_norm(&cfg, &[0.0], &[0.0], &k, 1.0);
        assert_eq!(norm, f64::INFINITY);
    }

    /// 二体問題（μ = 1、円軌道）: 1 周後に元の位置へ戻る。
    #[test]
    fn two_body_circular_returns_after_one_period() {
        let f = |_t: f64, x: &[f64; 4]| {
            let r3 = (x[0] * x[0] + x[1] * x[1]).powf(1.5);
            [x[2], x[3], -x[0] / r3, -x[1] / r3]
        };
        let tau = core::f64::consts::TAU;
        let times: Vec<f64> = (0..=40).map(|i| tau * i as f64 / 40.0).collect();
        let cfg = Dop853 {
            rtol: 1e-12,
            atol: 1e-12,
            ..Dop853::default()
        };
        let out = cfg
            .integrate_at(f, 0.0, [1.0, 0.0, 0.0, 1.0], &times)
            .expect("integration");
        for (t, x) in times.iter().zip(out.iter()) {
            let (s, c) = t.sin_cos();
            let e = ((x[0] - c).powi(2) + (x[1] - s).powi(2)).sqrt();
            assert!(e < 1e-9, "t={t}: error {e}");
        }
    }

    /// 密出力: 刻みの内側の値も厳密解に一致する（最大刻みを大きくしても補間で拾える）。
    #[test]
    fn dense_output_matches_exact_solution() {
        let f = |_t: f64, x: &Vec<f64>| vec![x[1], -x[0]];
        let times: Vec<f64> = (0..200).map(|i| 0.0371 * i as f64).collect();
        let out = Dop853::default()
            .integrate_at(f, 0.0, vec![0.0, 1.0], &times)
            .expect("integration");
        for (t, x) in times.iter().zip(out.iter()) {
            assert!(
                (x[0] - t.sin()).abs() < 1e-8,
                "t={t}: {} vs {}",
                x[0],
                t.sin()
            );
        }
    }

    #[test]
    fn rejects_unsorted_times() {
        let f = |_t: f64, x: &[f64; 1]| [x[0]];
        assert!(
            Dop853::default()
                .integrate_at(f, 0.0, [1.0], &[1.0, 0.5])
                .is_err()
        );
        assert!(
            Dop853::default()
                .integrate_at(f, 0.0, [1.0], &[-1.0])
                .is_err()
        );
        let at_start = Dop853::default()
            .integrate_at(f, 0.0, [1.0], &[0.0])
            .expect("t0");
        assert_eq!(at_start, vec![[1.0]]);
    }

    #[test]
    fn exponential_growth_relative_accuracy() {
        let f = |_t: f64, x: &[f64; 1]| [x[0]];
        let out = Dop853::default()
            .integrate_at(f, 0.0, [1.0], &[5.0])
            .expect("integration");
        assert!((out[0][0] / 5.0_f64.exp() - 1.0).abs() < 1e-9);
    }
}
