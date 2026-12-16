//! J2 の 1 次の短周期項による平均要素 ⇄ 接触要素の換算（6 要素すべて）。**平均 ⇄ 接触の全要素の換算はここだけ**
//! （長半径だけの換算は `mean`。長半径の項の式は `mean` の `short_period_delta_a_m` を使う）。
//!
//! 出典: Schaub, H. and Junkins, J. L., *Analytical Mechanics of Space Systems*, Appendix F
//! 「First-Order Mapping Between Mean and Osculating Orbit Elements」の式 (F.7)〜(F.22)
//! （Brouwer 1959・Lyddane 1963 の理論の 1 次の写像）。
//! 本の原文は手元で確かめていない。式は、この写像を実装した公開コードの記述から書き起こし、下の試験
//! （J2 だけの数値伝播の周回平均が平均要素に一致すること、長半径は `mean` の独立な式と一致すること）で
//! 係数と符号を確かめた。
//!
//! # 意味
//! - 入力の平均要素は、`γ₂ = (J₂/2)(R/a)²`（`a` は平均の長半径）の 1 次の短周期項を除いた要素。
//!   接触要素 = 平均要素 + 短周期項（長周期の項 `sin 2ω`・`cos 2ω` も 1 次の写像に含まれる）。
//! - 逆（接触 → 平均）は、順の写像の不動点反復（[`osculating_to_mean_elements`]）で解く。
//!   符号を反転した 1 次の写像（[`osculating_to_mean_first_order`]）の誤差は J₂² の程度。
//! - 要素は中心天体の赤道面に対する値（地球は ECI のまま）。
//!
//! # 使える範囲
//! 傾斜角が 0・π に近い（`tan i`・`sin(i/2)` の特異）、臨界傾斜角（`1 − 5cos²i = 0`。`1/D` の項が発散）、
//! 離心率が大きい（1 次の理論の前提が崩れる）ときは [`AstroError::InvalidInput`]。
//! 円軌道・小さな離心率は、`e·cos ω`・`e·sin ω`・`ω + M` の組で反復するので扱える。

use super::mean::short_period_delta_a_m;
use super::{KeplerElements, OrbitState, elements_to_state};
use crate::AstroError;
use crate::ephem::CentralBody;
use crate::ephem::orientation::equatorial_frame;
use crate::kepler::solve_kepler;
use crate::time::Epoch;
use core::f64::consts::{PI, TAU};

/// 傾斜角が 0・π にこれより近い（rad）と特異で換算しない。
const MIN_SIN_I: f64 = 1e-3;
/// `|1 − 5cos²i|` がこれより小さい（臨界傾斜角の近く）と換算しない。
const MIN_CRITICAL_D: f64 = 1e-3;
/// 1 次の理論を使う離心率の上限。
const MAX_ECCENTRICITY: f64 = 0.5;
/// 不動点反復の収束判定（長半径は相対、角度は rad、`e cos ω`・`e sin ω` は絶対）。
const FIXED_POINT_TOL: f64 = 1e-13;
/// 不動点反復の最大回数（1 回で J₂ ≈ 1e-3 倍に縮むので数回で収束する）。
const FIXED_POINT_MAX_ITER: usize = 60;

/// 角を (−π, π] にする。
fn wrap_pi(x: f64) -> f64 {
    let y = x.rem_euclid(TAU);
    if y > PI { y - TAU } else { y }
}

fn check_domain(el: &KeplerElements) -> Result<(), AstroError> {
    let c = el.i_rad.cos();
    if el.i_rad.sin().abs() < MIN_SIN_I {
        return Err(AstroError::InvalidInput(
            "The mean/osculating J2 conversion is singular for an equatorial orbit".into(),
        ));
    }
    if (1.0 - 5.0 * c * c).abs() < MIN_CRITICAL_D {
        return Err(AstroError::InvalidInput(
            "The mean/osculating J2 conversion is singular at the critical inclination".into(),
        ));
    }
    if !(0.0..MAX_ECCENTRICITY).contains(&el.e) {
        return Err(AstroError::InvalidInput(format!(
            "The mean/osculating J2 conversion needs an eccentricity below {MAX_ECCENTRICITY} ({})",
            el.e
        )));
    }
    Ok(())
}

/// 1 次の写像（F.7〜F.22）。`sign` が +1 なら平均 → 接触、−1 なら符号を反転した接触 → 平均の 1 次の近似。
/// `el` は写像の入力側の要素。`j2`・`re` は中心天体の値。
fn first_order_map(j2: f64, re: f64, sign: f64, el: &KeplerElements) -> KeplerElements {
    let (a, e, i) = (el.a_m, el.e, el.i_rad);
    let (om, w) = (el.raan_rad, el.argp_rad);
    let m = wrap_pi(el.mean_anomaly_rad);
    let g2 = sign * 0.5 * j2 * (re / a).powi(2);
    let eta = (1.0 - e * e).sqrt();
    let g2p = g2 / eta.powi(4);
    let (s, c) = i.sin_cos();
    let c2 = c * c;
    let d = 1.0 - 5.0 * c2;
    // 真近点角（M は (−π, π] なので f − M も小さな値）
    let ea = solve_kepler(m, e);
    let f = 2.0 * ((1.0 + e).sqrt() * (ea / 2.0).sin()).atan2((1.0 - e).sqrt() * (ea / 2.0).cos());
    let fm = wrap_pi(f - m);
    let ar = (1.0 + e * f.cos()) / (eta * eta);
    let aa = (eta * ar).powi(2);
    let (cf, sf) = (f.cos(), f.sin());
    let a2 = 2.0 * w;
    let sin_2w = a2.sin();
    let t1 = a2 + f;
    let t2 = a2 + 2.0 * f;
    let t3 = a2 + 3.0 * f;
    // 長半径（F.7。式は mean と共有）
    let da = sign * short_period_delta_a_m(j2, re, el, ar.powi(3), t2.cos());
    let q = 1.0 - 11.0 * c2 - 40.0 * c2 * c2 / d;
    // 離心率（F.8, F.9）
    let de1 = g2p / 8.0 * e * eta * eta * q * a2.cos();
    let poly = 3.0 * cf + 3.0 * e * cf * cf + e * e * cf * cf * cf;
    let de = de1
        + eta * eta / 2.0
            * (g2
                * ((3.0 * c2 - 1.0) / eta.powi(6) * (e * eta + e / (1.0 + eta) + poly)
                    + 3.0 * (1.0 - c2) / eta.powi(6) * (e + poly) * t2.cos())
                - g2p * (1.0 - c2) * (3.0 * t1.cos() + t3.cos()));
    // 傾斜角（F.10）
    let di = -e * de1 * c / (eta * eta * s)
        + g2p / 2.0 * c * s * (3.0 * t2.cos() + 3.0 * e * t1.cos() + e * t3.cos());
    // M + ω + Ω（F.11）と Ω の補正（F.13）
    let eq = fm + e * sf;
    let sum3 = 3.0 * t2.sin() + 3.0 * e * t1.sin() + e * t3.sin();
    let d_om = -g2p / 8.0 * e * e * c * (11.0 + 80.0 * c2 / d + 200.0 * c2 * c2 / (d * d)) * sin_2w
        - g2p / 2.0 * c * (6.0 * eq - sum3);
    let sum_angles = m + w + om + g2p / 8.0 * eta.powi(3) * q * sin_2w
        - g2p / 16.0
            * (2.0 + e * e
                - 11.0 * (2.0 + 3.0 * e * e) * c2
                - 40.0 * (2.0 + 5.0 * e * e) * c2 * c2 / d
                - 400.0 * e * e * c2 * c2 * c2 / (d * d))
            * sin_2w
        + g2p / 4.0 * (-6.0 * d * eq + (3.0 - 5.0 * c2) * sum3)
        + d_om;
    // e δM（F.12）
    let e_dm = g2p / 8.0 * e * eta.powi(3) * q * sin_2w
        - g2p / 4.0
            * eta.powi(3)
            * (2.0 * (3.0 * c2 - 1.0) * (aa + ar + 1.0) * sf
                + 3.0
                    * (1.0 - c2)
                    * ((-aa - ar + 1.0) * t1.sin() + (aa + ar + 1.0 / 3.0) * t3.sin()));
    assemble(
        el,
        Deltas {
            da,
            de,
            e_dm,
            di,
            d_om,
            sum_angles,
        },
    )
}

/// 写像の補正量（F.7〜F.13）。
struct Deltas {
    /// 長半径の補正 [m]
    da: f64,
    /// 離心率の補正
    de: f64,
    /// `e δM`
    e_dm: f64,
    /// 傾斜角の補正 [rad]
    di: f64,
    /// 昇交点赤経の補正 [rad]
    d_om: f64,
    /// 補正後の `M + ω + Ω` [rad]
    sum_angles: f64,
}

/// 補正量から出力の要素を組み立てる（F.14〜F.22。`el` は写像の入力側の要素）。
fn assemble(el: &KeplerElements, d: Deltas) -> KeplerElements {
    let (a, e, i, om) = (el.a_m, el.e, el.i_rad, el.raan_rad);
    let m = wrap_pi(el.mean_anomaly_rad);
    let Deltas {
        da,
        de,
        e_dm,
        di,
        d_om,
        sum_angles,
    } = d;
    // 平均近点角・離心率（F.14〜F.17）
    let (sm, cm) = m.sin_cos();
    let d1 = (e + de) * sm + e_dm * cm;
    let d2 = (e + de) * cm - e_dm * sm;
    let m_out = d1.atan2(d2);
    let e_out = d1.hypot(d2);
    // 傾斜角・昇交点赤経（F.18〜F.21）
    let (si2, ci2) = (i / 2.0).sin_cos();
    let (so, co) = om.sin_cos();
    let d3 = (si2 + ci2 * di / 2.0) * so + si2 * d_om * co;
    let d4 = (si2 + ci2 * di / 2.0) * co - si2 * d_om * so;
    let om_out = d3.atan2(d4);
    // 補正で sin(i/2) が 1 をわずかに超えると asin が NaN になる（逆行の極軌道の近く）。定義域に収める。
    let i_out = 2.0 * d3.hypot(d4).min(1.0).asin();
    // 近地点引数（F.22）
    let w_out = sum_angles - m_out - om_out;
    KeplerElements {
        a_m: a + da,
        e: e_out,
        i_rad: i_out,
        raan_rad: om_out.rem_euclid(TAU),
        argp_rad: w_out.rem_euclid(TAU),
        mean_anomaly_rad: m_out.rem_euclid(TAU),
    }
}

/// 平均要素 `mean`（元期の値。J2 の短周期項を除いた要素）→ 接触要素（1 次）。
/// 要素は中心天体の赤道面に対する値。`central` は J2・基準半径を引くだけ。
pub fn mean_to_osculating_elements(
    central: CentralBody,
    mean: &KeplerElements,
) -> Result<KeplerElements, AstroError> {
    check_domain(mean)?;
    Ok(first_order_map(central.j2(), central.radius_m(), 1.0, mean))
}

/// 接触要素 → 平均要素を、符号を反転した 1 次の写像 1 回で求める（Schaub & Junkins の使い方）。
/// 順の写像との往復の誤差は J₂² の程度。[`osculating_to_mean_elements`] が不動点反復で厳密に逆にする。
pub fn osculating_to_mean_first_order(
    central: CentralBody,
    osc: &KeplerElements,
) -> Result<KeplerElements, AstroError> {
    check_domain(osc)?;
    Ok(first_order_map(central.j2(), central.radius_m(), -1.0, osc))
}

/// 特異にならない要素の組: 長半径・傾斜角・昇交点赤経・`ω + M`・`e cos ω`・`e sin ω`。
fn regular(el: &KeplerElements) -> [f64; 6] {
    [
        el.a_m,
        el.i_rad,
        el.raan_rad,
        el.argp_rad + el.mean_anomaly_rad,
        el.e * el.argp_rad.cos(),
        el.e * el.argp_rad.sin(),
    ]
}

fn from_regular(x: &[f64; 6]) -> KeplerElements {
    let e = x[4].hypot(x[5]);
    let argp = if e > 0.0 { x[5].atan2(x[4]) } else { 0.0 };
    KeplerElements {
        a_m: x[0],
        e,
        i_rad: x[1],
        raan_rad: x[2].rem_euclid(TAU),
        argp_rad: argp.rem_euclid(TAU),
        mean_anomaly_rad: (x[3] - argp).rem_euclid(TAU),
    }
}

/// 接触要素 `osc` → 平均要素。順の写像（[`mean_to_osculating_elements`]）が `osc` になる平均要素を不動点反復で求める
/// （`平均 ← 平均 + (osc − 写像(平均))`。写像は恒等写像に J₂ の程度の項を足したもので、1 回で残差が J₂ 倍に縮む）。
/// 往復 `mean → osc → mean` は反復の収束判定 [`FIXED_POINT_TOL`] の範囲で元に戻る。収束しなければエラー。
pub fn osculating_to_mean_elements(
    central: CentralBody,
    osc: &KeplerElements,
) -> Result<KeplerElements, AstroError> {
    check_domain(osc)?;
    let (j2, re) = (central.j2(), central.radius_m());
    let target = regular(osc);
    let mut mean = *osc;
    for _ in 0..FIXED_POINT_MAX_ITER {
        let mapped = regular(&first_order_map(j2, re, 1.0, &mean));
        let mut x = regular(&mean);
        let mut worst: f64 = 0.0;
        for k in 0..6 {
            let mut r = target[k] - mapped[k];
            if k == 2 || k == 3 {
                r = wrap_pi(r);
            }
            worst = worst.max(if k == 0 { r.abs() / osc.a_m } else { r.abs() });
            x[k] += r;
        }
        mean = from_regular(&x);
        if worst < FIXED_POINT_TOL {
            return Ok(mean);
        }
    }
    Err(AstroError::InvalidInput(
        "The osculating to mean conversion did not converge".into(),
    ))
}

/// 平均要素（ECI の要素の意味。[`super::Propagator::J2`] の要素）→ 元期 `epoch` の接触の位置・速度（中心天体からの相対、向きは ECI）。
/// 地球以外は、解析的な伝播（`analytic`）と同じく、元期の自転軸を z にした赤道座標系で換算して ECI に戻す。
/// 長半径だけの換算の [`super::osculating_state_from_mean`] とは別で、こちらは全要素。
pub fn mean_to_osculating_state(
    central: CentralBody,
    epoch: Epoch,
    mean: &KeplerElements,
) -> Result<OrbitState, AstroError> {
    let mu = central.gm();
    if central == CentralBody::Earth {
        let osc = mean_to_osculating_elements(central, mean)?;
        return Ok(elements_to_state(&osc, mu));
    }
    let rot = equatorial_frame(central, epoch);
    let s = elements_to_state(mean, mu);
    let s_eq = OrbitState {
        r_eci: rot.mul_vec(s.r_eci),
        v_eci: rot.mul_vec(s.v_eci),
    };
    let mean_eq = super::osculating_elements(&s_eq, mu)?;
    let osc_eq = elements_to_state(&mean_to_osculating_elements(central, &mean_eq)?, mu);
    let back = rot.transpose();
    Ok(OrbitState {
        r_eci: back.mul_vec(osc_eq.r_eci),
        v_eci: back.mul_vec(osc_eq.v_eci),
    })
}

#[cfg(test)]
mod tests;
