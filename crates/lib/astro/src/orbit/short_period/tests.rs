//! 平均 ⇄ 接触の換算の試験。許容は「J2 の 1 次の理論が捨てた項の大きさ」から決める（試験に合わせて動かさない）:
//! `ε = J2 (R/a)²` として、捨てた項は `ε²` の程度。係数は理論の係数（有理数で、最大で 10 の桁）を見込んで
//! [`K_SECOND_ORDER`] を掛ける。さらに、J2 を半分にして誤差が 1/4 になる（2 次の量である）ことを確かめ、
//! 1 次の項の誤り（誤差が 1/2 にしかならない）と区別する。

use super::*;
use crate::constants::{J2_EARTH, R_EARTH};
use crate::math::Vec3;
use crate::ode::Dop853;
use crate::orbit::osculating_elements;
use crate::time::Epoch;

/// J2² の項の係数の見込み（理論の 2 次の項の係数の大きさの桁。許容 = この値 × ε² × スケール）。
const K_SECOND_ORDER: f64 = 10.0;

fn epoch() -> Epoch {
    Epoch::parse("2027-04-01T00:00:00Z").expect("epoch")
}

fn mean(a_km: f64, e: f64, i_deg: f64, raan: f64, argp: f64, m: f64) -> KeplerElements {
    KeplerElements {
        a_m: a_km * 1e3,
        e,
        i_rad: i_deg.to_radians(),
        raan_rad: raan,
        argp_rad: argp,
        mean_anomaly_rad: m,
    }
}

fn eps(a_m: f64) -> f64 {
    J2_EARTH * (R_EARTH / a_m).powi(2)
}

fn wrap(x: f64) -> f64 {
    wrap_pi(x)
}

/// 特異にならない組での差の最大（a は相対、角は rad、e ベクトルは絶対）。
fn regular_diff(x: &KeplerElements, y: &KeplerElements) -> f64 {
    let (p, q) = (regular(x), regular(y));
    (0..6)
        .map(|k| {
            let d = p[k] - q[k];
            let d = if k == 2 || k == 3 { wrap(d) } else { d };
            if k == 0 { d.abs() / x.a_m } else { d.abs() }
        })
        .fold(0.0, f64::max)
}

fn cases() -> Vec<KeplerElements> {
    vec![
        mean(6928.137, 0.001, 97.6, 0.3, 1.0, 0.5),
        mean(7000.0, 0.02, 51.6, 2.0, 4.0, 3.0),
        mean(6928.137, 0.0, 97.6, 0.3, 0.0, 1.0),
        mean(7500.0, 0.1, 30.0, 5.0, 0.5, 5.5),
    ]
}

/// (a) 往復 mean → osc → mean は、不動点反復の収束判定（[`FIXED_POINT_TOL`] = 1e-13）の数倍以内で元に戻る。
#[test]
fn round_trip_returns_the_input() {
    for m in cases() {
        let osc = mean_to_osculating_elements(CentralBody::Earth, &m).unwrap();
        let back = osculating_to_mean_elements(CentralBody::Earth, &osc).unwrap();
        let d = regular_diff(&m, &back);
        println!("round trip {:?}: {d:e}", m.e);
        assert!(d < 10.0 * FIXED_POINT_TOL, "{d}");
        // 換算は恒等でない（短周期項は J2 の 1 次の大きさ）
        assert!((osc.a_m - m.a_m).abs() > 0.0);
    }
}

/// (a') 符号を反転した 1 次の写像 1 回の往復の誤差は J2² の程度: J2 を半分にすると誤差は 1/4 になる
/// （3 次の項の寄与が ε の程度なので、比は 4(1 ± K ε)）。
#[test]
fn first_order_inverse_error_scales_as_j2_squared() {
    for m in cases() {
        let err = |j2: f64| {
            let osc = first_order_map(j2, R_EARTH, 1.0, &m);
            let back = first_order_map(j2, R_EARTH, -1.0, &osc);
            regular_diff(&m, &back)
        };
        let (e1, e2) = (err(J2_EARTH), err(J2_EARTH / 2.0));
        let ratio = e1 / e2;
        println!("scaling e={}: err {e1:e} err/2 {e2:e} ratio {ratio}", m.e);
        let tol = 4.0 * K_SECOND_ORDER * eps(m.a_m);
        assert!((ratio - 4.0).abs() < tol, "{ratio} (±{tol})");
        // 大きさも J2² の程度: K ε² 以内
        assert!(e1 < K_SECOND_ORDER * eps(m.a_m).powi(2), "{e1}");
    }
}

/// 4 項の Blackman–Harris 窓での重み付き平均（窓は `t` の先頭から末尾まで）。
fn window_mean(t: &[f64], x: &[f64]) -> f64 {
    let t_end = *t.last().unwrap();
    let (mut sw, mut sx) = (0.0, 0.0);
    for (ti, xi) in t.iter().zip(x) {
        let x = TAU * ti / t_end;
        let w =
            0.358_75 - 0.488_29 * x.cos() + 0.141_28 * (2.0 * x).cos() - 0.011_68 * (3.0 * x).cos();
        sw += w;
        sx += w * xi;
    }
    sx / sw
}

/// 力の組: J2 を `lambda` 倍にした点質量 + 帯球 J2（地球）。`lambda = 1` は実際の J2（[`GravityModel::J2`] と同じ式）。
fn scaled_j2_states(x0: &OrbitState, lambda: f64, t: &[f64]) -> Vec<OrbitState> {
    let (mu, re, j2) = (CentralBody::Earth.gm(), R_EARTH, J2_EARTH * lambda);
    let f = |_t: f64, y: &[f64; 6]| {
        let r = Vec3::new(y[0], y[1], y[2]);
        let a = crate::force::point_mass(mu, r) + crate::force::zonal_j2(mu, re, j2, Vec3::Z, r);
        [y[3], y[4], y[5], a.x, a.y, a.z]
    };
    let integ = Dop853 {
        max_step: 120.0,
        ..crate::orbit::NUMERICAL_INTEGRATOR
    };
    let y0 = [
        x0.r_eci.x, x0.r_eci.y, x0.r_eci.z, x0.v_eci.x, x0.v_eci.y, x0.v_eci.z,
    ];
    let out = integ.integrate_at(f, 0.0, y0, t).unwrap();
    out.iter()
        .map(|y| OrbitState {
            r_eci: Vec3::new(y[0], y[1], y[2]),
            v_eci: Vec3::new(y[3], y[4], y[5]),
        })
        .collect()
}

fn times(span: f64, dt: f64) -> Vec<f64> {
    (0..=(span / dt) as usize).map(|k| k as f64 * dt).collect()
}

fn kepler_period(a: f64) -> f64 {
    TAU * (a.powi(3) / CentralBody::Earth.gm()).sqrt()
}

/// 窓平均した（a の偏差, i の偏差, |e ベクトル| − e）。窓は 4 項の Blackman–Harris（漏れは −92 dB）で、窓の中心の時刻は t_end/2。
struct Averages {
    da: f64,
    di: f64,
    de: f64,
}

fn averages(m: &KeplerElements, lambda: f64, converted: bool) -> (Averages, f64) {
    let span = 10.0 * kepler_period(m.a_m);
    let t = times(span, 30.0);
    let x0 = if converted {
        let o = first_order_map(J2_EARTH * lambda, R_EARTH, 1.0, m);
        elements_to_state(&o, CentralBody::Earth.gm())
    } else {
        elements_to_state(m, CentralBody::Earth.gm())
    };
    let el: Vec<KeplerElements> = scaled_j2_states(&x0, lambda, &t)
        .iter()
        .map(|s| osculating_elements(s, CentralBody::Earth.gm()).unwrap())
        .collect();
    let avg =
        |g: &dyn Fn(&KeplerElements) -> f64| window_mean(&t, &el.iter().map(g).collect::<Vec<_>>());
    let (ex, ey) = (
        avg(&|x| x.e * x.argp_rad.cos()),
        avg(&|x| x.e * x.argp_rad.sin()),
    );
    let osc0 = first_order_map(J2_EARTH * lambda, R_EARTH, 1.0, m);
    (
        Averages {
            da: avg(&|x| x.a_m) - m.a_m,
            di: avg(&|x| x.i_rad) - m.i_rad,
            de: ex.hypot(ey) - m.e,
        },
        osc0.a_m - m.a_m,
    )
}

/// 長周期の項 δe1 の振れ幅 `(ε/16) |1 − 11c² − 40c⁴/D| e`（窓の平均は平均の離心率に δe1 が乗った値になるので、許容に足す）。
fn long_period_e(m: &KeplerElements) -> f64 {
    let c2 = m.i_rad.cos().powi(2);
    let d = 1.0 - 5.0 * c2;
    eps(m.a_m) / 16.0 * (1.0 - 11.0 * c2 - 40.0 * c2 * c2 / d).abs() * m.e
}

/// (b) 換算した接触の状態から J2 だけで数値伝播した軌道の、10 周の窓平均の長半径・傾斜角・離心率は、平均要素のまま:
/// 長半径と傾斜角は K ε² 以内（長半径は ×a）、離心率は K ε² と長周期の項 δe1 の振れ幅の和以内。
#[test]
fn averaged_elements_stay_at_the_mean_values() {
    for m in [
        mean(7000.0, 0.02, 51.6, 2.0, 4.0, 3.0),
        mean(6928.137, 0.001, 97.6, 0.3, 1.0, 0.5),
        mean(6928.137, 0.0, 97.6, 0.3, 0.0, 1.0),
    ] {
        let e2 = eps(m.a_m).powi(2);
        let (av, _) = averages(&m, 1.0, true);
        println!(
            "e={} i={:.1}: da {:e} m (tol {:e}), di {:e} (tol {:e}), de {:e} (tol {:e})",
            m.e,
            m.i_rad.to_degrees(),
            av.da,
            K_SECOND_ORDER * e2 * m.a_m,
            av.di,
            K_SECOND_ORDER * e2,
            av.de,
            K_SECOND_ORDER * e2 + long_period_e(&m)
        );
        assert!(av.da.abs() < K_SECOND_ORDER * e2 * m.a_m, "da {}", av.da);
        assert!(av.di.abs() < K_SECOND_ORDER * e2, "di {}", av.di);
        assert!(
            av.de.abs() < K_SECOND_ORDER * e2 + long_period_e(&m),
            "de {}",
            av.de
        );
    }
}

/// (b') 残差が 2 次の量であること: J2 を半分にすると長半径の残差は 1/4 になる（1 次の項の誤りなら 1/2）。
/// 判定は 1/2 と 1/4 の中間の 1/3.0 を境にする。
#[test]
fn residual_of_the_mean_a_is_second_order() {
    for m in [
        mean(7000.0, 0.02, 51.6, 2.0, 4.0, 3.0),
        mean(7000.0, 0.02, 51.6, 2.0, 4.0, 0.3),
        mean(6928.137, 0.001, 97.6, 0.3, 1.0, 0.5),
        mean(6928.137, 0.0, 97.6, 0.3, 0.0, 1.0),
    ] {
        let (r1, r2) = (averages(&m, 1.0, true).0.da, averages(&m, 0.5, true).0.da);
        println!(
            "e={} M={}: da(1) {r1:e} da(1/2) {r2:e} ratio {}",
            m.e,
            m.mean_anomaly_rad,
            r1 / r2
        );
        assert!(r1.abs() / r2.abs() > 3.0, "{r1} {r2}");
    }
}

/// (c) 換算しない（平均要素をそのまま接触要素にする）と、窓平均の長半径は 1 次の量 δa（元期の短周期項）だけずれ、
/// その量は (b) の許容の 20 倍より大きい（換算が効いていることの確認）。
#[test]
fn without_the_conversion_the_mean_a_is_off_by_the_first_order_amount() {
    for m in [
        mean(7000.0, 0.02, 51.6, 2.0, 4.0, 0.3),
        mean(6928.137, 0.001, 97.6, 0.3, 1.0, 0.5),
    ] {
        let tol = K_SECOND_ORDER * eps(m.a_m).powi(2) * m.a_m;
        let (raw, delta0) = averages(&m, 1.0, false);
        println!(
            "raw: a offset {:e} m, predicted {:e} m (tol {tol:e})",
            raw.da, -delta0
        );
        assert!((raw.da + delta0).abs() < tol, "{} vs {}", raw.da, -delta0);
        assert!(delta0.abs() > 20.0 * tol, "{delta0} {tol}");
    }
}

/// 窓 `[t0, t0 + 10 周]` の平均の (Ω, e ベクトルの向き)（Ω は連続にした値の平均）。
fn window_angles(window: f64, start: f64, t: &[f64], st: &[OrbitState]) -> (f64, f64) {
    let idx: Vec<usize> = (0..t.len())
        .filter(|&k| t[k] >= start && t[k] <= start + window)
        .collect();
    let tt: Vec<f64> = idx.iter().map(|&k| t[k] - start).collect();
    let el: Vec<KeplerElements> = idx
        .iter()
        .map(|&k| osculating_elements(&st[k], CentralBody::Earth.gm()).unwrap())
        .collect();
    let mut om = Vec::new();
    for e in &el {
        let last = om.last().copied().unwrap_or(e.raan_rad);
        om.push(last + wrap(e.raan_rad - last));
    }
    let ex = window_mean(
        &tt,
        &el.iter()
            .map(|x| x.e * x.argp_rad.cos())
            .collect::<Vec<_>>(),
    );
    let ey = window_mean(
        &tt,
        &el.iter()
            .map(|x| x.e * x.argp_rad.sin())
            .collect::<Vec<_>>(),
    );
    (window_mean(&tt, &om), ey.atan2(ex))
}

/// (b'') 節点と近地点の移動の速さは、解析的な伝播（`j2_secular_rates`）に一致する。10 日ほど伝播し、最初と最後の 10 周の窓平均の
/// 差を、窓の中心の時刻の差で割る。解析の率は平均要素の `n = √(μ/a³)`（J2 の補正なし）で書かれ、数値の率との差は 2 次の永年項
/// と `n` の J2 補正の分で、相対で K ε の程度（上の K と同じ見込み）。
#[test]
fn secular_rates_match_the_analytic_j2_rates() {
    let m = mean(7000.0, 0.02, 51.6, 2.0, 4.0, 3.0);
    let window = 10.0 * kepler_period(m.a_m);
    let span = 150.0 * kepler_period(m.a_m);
    let t = times(span, 60.0);
    let x0 = mean_to_osculating_state(CentralBody::Earth, epoch(), &m).unwrap();
    let st = scaled_j2_states(&x0, 1.0, &t);
    let (om_a, w_a) = window_angles(window, 0.0, &t, &st);
    let (om_b, w_b) = window_angles(window, span - window, &t, &st);
    let dt = span - window;
    let (raan_dot, argp_dot, _) = crate::orbit::j2_secular_rates(m.a_m, m.e, m.i_rad);
    let (n_raan, n_argp) = ((om_b - om_a) / dt, wrap(w_b - w_a) / dt);
    let tol = K_SECOND_ORDER * eps(m.a_m);
    println!(
        "raan rate {n_raan:e} vs {raan_dot:e} (rel {:e}); argp rate {n_argp:e} vs {argp_dot:e} (rel {:e}); tol rel {tol:e}",
        n_raan / raan_dot - 1.0,
        n_argp / argp_dot - 1.0
    );
    assert!((n_raan / raan_dot - 1.0).abs() < tol);
    assert!((n_argp / argp_dot - 1.0).abs() < tol);
}

/// 地球以外（月）でも換算が通り、往復で元に戻る。
#[test]
fn conversion_works_around_the_moon() {
    let m = KeplerElements {
        a_m: 3.0e6,
        e: 0.05,
        i_rad: 1.2,
        raan_rad: 0.4,
        argp_rad: 0.9,
        mean_anomaly_rad: 2.0,
    };
    let s = mean_to_osculating_state(CentralBody::Moon, epoch(), &m).unwrap();
    assert!(s.r_eci.norm() > 2.0e6 && s.r_eci.norm() < 4.0e6);
    let osc = mean_to_osculating_elements(CentralBody::Moon, &m).unwrap();
    let back = osculating_to_mean_elements(CentralBody::Moon, &osc).unwrap();
    assert!(regular_diff(&m, &back) < 10.0 * FIXED_POINT_TOL);
}

/// 特異な場合は拒む（赤道軌道・臨界傾斜角・大きな離心率）。
#[test]
fn singular_cases_are_rejected() {
    let ok = mean(7000.0, 0.01, 51.6, 0.0, 0.0, 0.0);
    assert!(mean_to_osculating_elements(CentralBody::Earth, &ok).is_ok());
    let eq = KeplerElements { i_rad: 1e-4, ..ok };
    let crit = KeplerElements {
        i_rad: (1.0_f64 / 5.0).sqrt().acos(),
        ..ok
    };
    let ecc = KeplerElements { e: 0.7, ..ok };
    for bad in [eq, crit, ecc] {
        assert!(mean_to_osculating_elements(CentralBody::Earth, &bad).is_err());
        assert!(osculating_to_mean_elements(CentralBody::Earth, &bad).is_err());
    }
}

#[test]
fn angular_corrections_vanish_at_aligned_periapsis() {
    // F.11〜F.13: M=f=ω=0 なら f−M=0 であり、sin(2ω+kf) と sin f はすべて 0。
    let input = mean(7_000.0, 0.3, 45.0, 0.2, 0.0, 0.0);
    let out = first_order_map(J2_EARTH, R_EARTH, 1.0, &input);
    assert!(
        wrap(out.raan_rad - input.raan_rad).abs() < 1e-14,
        "RAAN={}",
        out.raan_rad
    );
    assert!(wrap(out.mean_anomaly_rad).abs() < 1e-14);
    assert!(wrap(out.argp_rad + out.mean_anomaly_rad).abs() < 1e-14);
}

/// 極軌道に近い逆行（i ≈ π）で補正が sin(i/2) を 1 より大きくしても、傾斜角は NaN にならない（asin の定義域）。
#[test]
fn assembled_inclination_stays_finite_when_the_half_angle_sine_exceeds_one() {
    let el = KeplerElements {
        a_m: 7.0e6,
        e: 0.001,
        i_rad: core::f64::consts::PI - 1e-3,
        raan_rad: 0.3,
        argp_rad: 0.2,
        mean_anomaly_rad: 1.0,
    };
    let out = assemble(
        &el,
        Deltas {
            da: 0.0,
            de: 0.0,
            e_dm: 0.0,
            di: 1e-2,
            d_om: 0.0,
            sum_angles: 1.5,
        },
    );
    assert!(out.i_rad.is_finite(), "{}", out.i_rad);
    assert!((out.i_rad - core::f64::consts::PI).abs() < 2e-2);
}
