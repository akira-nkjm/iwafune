use super::*;
use crate::math::{Mat3, Vec3};
use std::f64::consts::PI;

/// 直交性 VᵀV = I と A V = V Λ の最大誤差（A の最大要素で正規化しない絶対誤差）。
fn residuals(a: &[f64], e: &SymEigen) -> (f64, f64) {
    let n = e.n;
    let mut orth = 0.0_f64;
    let mut res = 0.0_f64;
    for j in 0..n {
        let vj = e.vector(j);
        for i in 0..n {
            let vi = e.vector(i);
            let d: f64 = vi.iter().zip(&vj).map(|(x, y)| x * y).sum();
            orth = orth.max((d - if i == j { 1.0 } else { 0.0 }).abs());
        }
        for r in 0..n {
            let av: f64 = (0..n).map(|c| a[r * n + c] * vj[c]).sum();
            res = res.max((av - e.values[j] * vj[r]).abs());
        }
    }
    (orth, res)
}

fn second_difference(n: usize) -> Vec<f64> {
    let mut a = vec![0.0; n * n];
    for i in 0..n {
        a[i * n + i] = 2.0;
        if i > 0 {
            a[i * n + i - 1] = -1.0;
            a[(i - 1) * n + i] = -1.0;
        }
    }
    a
}

#[test]
fn diagonal_matrix_returns_sorted_entries() {
    let a = [3.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 2.0];
    let e = symmetric_eigen(&a, 3).expect("ok");
    assert_eq!(e.values, vec![-1.0, 2.0, 3.0]);
    assert_eq!(e.vector(0), vec![0.0, 1.0, 0.0]);
    assert_eq!(e.vector(2), vec![1.0, 0.0, 0.0]);
}

#[test]
fn two_by_two_has_known_vectors() {
    let e = symmetric_eigen(&[2.0, 1.0, 1.0, 2.0], 2).expect("ok");
    let s = 0.5_f64.sqrt();
    assert!((e.values[0] - 1.0).abs() < 1e-15 && (e.values[1] - 3.0).abs() < 1e-15);
    // λ = 1 のベクトルは (1, -1)/√2、λ = 3 は (1, 1)/√2（符号は絶対値最大の成分が正になる向き）
    for (g, w) in e.vector(0).iter().zip([s, -s]) {
        assert!((g - w).abs() < 1e-15, "{g} vs {w}");
    }
    for (g, w) in e.vector(1).iter().zip([s, s]) {
        assert!((g - w).abs() < 1e-15, "{g} vs {w}");
    }
}

#[test]
fn second_difference_matrix_matches_closed_form() {
    // 固有値 2 − 2cos(kπ/(n+1))（k = 1..n）
    for n in [5, 17, 40] {
        let a = second_difference(n);
        let e = symmetric_eigen(&a, n).expect("ok");
        let mut worst = 0.0_f64;
        for k in 1..=n {
            let want = 2.0 - 2.0 * (k as f64 * PI / (n + 1) as f64).cos();
            worst = worst.max((e.values[k - 1] - want).abs() / want);
        }
        assert!(worst < 1e-13, "n = {n}: worst relative error {worst:e}");
        let (orth, res) = residuals(&a, &e);
        // 丸め誤差の目安は n·ε ≈ 1e-14（n = 40 で実測 1.0e-14）なので 1e-13 を許容値にする
        assert!(orth < 1e-13 && res < 1e-13, "n = {n}: {orth:e} {res:e}");
    }
}

#[test]
fn repeated_eigenvalues_give_orthonormal_basis() {
    let n = 4;
    let mut id = vec![0.0; n * n];
    (0..n).for_each(|i| id[i * n + i] = 1.0);
    let e = symmetric_eigen(&id, n).expect("ok");
    assert_eq!(e.values, vec![1.0; 4]);
    let (orth, res) = residuals(&id, &e);
    assert!(orth < 1e-15 && res < 1e-15);
    // 2 重根: 3 I − (u uᵀ)·… として A = 5 I − 4 u uᵀ（u = (1,1,1,1)/2）。固有値 1 が 1 個、5 が 3 個。
    let u = [0.5; 4];
    let mut a = vec![0.0; 16];
    for i in 0..4 {
        for j in 0..4 {
            a[i * 4 + j] = if i == j { 5.0 } else { 0.0 } - 4.0 * u[i] * u[j];
        }
    }
    let e = symmetric_eigen(&a, 4).expect("ok");
    for (g, w) in e.values.iter().zip([1.0, 5.0, 5.0, 5.0]) {
        assert!((g - w).abs() < 1e-14, "{g} vs {w}");
    }
    let (orth, res) = residuals(&a, &e);
    assert!(orth < 1e-14 && res < 1e-14, "{orth:e} {res:e}");
}

#[test]
fn random_free_dense_matrix_reconstructs() {
    let n = 12;
    let a: Vec<f64> = (0..n * n)
        .map(|k| {
            let (i, j) = (k / n, k % n);
            let (lo, hi) = (i.min(j), i.max(j));
            ((lo * 31 + hi * 17) % 23) as f64 / 7.0 - 1.5
        })
        .collect();
    let e = symmetric_eigen(&a, n).expect("ok");
    let (orth, res) = residuals(&a, &e);
    assert!(orth < 1e-14 && res < 1e-13, "{orth:e} {res:e}");
    assert!(e.values.windows(2).all(|w| w[0] <= w[1]));
    // trace は固有値の和
    let tr: f64 = (0..n).map(|i| a[i * n + i]).sum();
    assert!((tr - e.values.iter().sum::<f64>()).abs() < 1e-12);
}

#[test]
fn agrees_with_mat3_symmetric_eigen() {
    let inertia = Mat3::from_rows(
        Vec3::new(0.30, 0.02, -0.01),
        Vec3::new(0.02, 0.25, 0.015),
        Vec3::new(-0.01, 0.015, 0.12),
    );
    let (w, v) = inertia.symmetric_eigen();
    let a = [0.30, 0.02, -0.01, 0.02, 0.25, 0.015, -0.01, 0.015, 0.12];
    let e = symmetric_eigen(&a, 3).expect("ok");
    for (g, want) in e.values.iter().zip(w.to_array()) {
        assert!((g - want).abs() < 1e-14, "{g} vs {want}");
    }
    for j in 0..3 {
        let dot: f64 = e
            .vector(j)
            .iter()
            .zip(v.column(j).to_array())
            .map(|(x, y)| x * y)
            .sum();
        assert!((dot.abs() - 1.0).abs() < 1e-12, "vector {j}: {dot}");
    }
}

#[test]
fn generalized_problem_with_diagonal_and_full_b() {
    // B = diag(m) のとき A x = λ B x は B^{-1/2} A B^{-1/2} の固有値。2 質点の固定‐固定ばね（k = 1, m1 = 1, m2 = 4）:
    // det([[2-λ, -1], [-1, 2-4λ]]) = 4λ² − 10λ + 3 = 0 → λ = (5 ∓ √13)/4
    let e =
        generalized_symmetric_eigen(&[2.0, -1.0, -1.0, 2.0], &[1.0, 0.0, 0.0, 4.0], 2).expect("ok");
    let want = [(5.0 - 13.0_f64.sqrt()) / 4.0, (5.0 + 13.0_f64.sqrt()) / 4.0];
    for (g, w) in e.values.iter().zip(want) {
        assert!((g - w).abs() < 1e-14, "{g} vs {w}");
    }
    // 一般の B: 固有ベクトルは Xᵀ B X = I、A X = B X Λ
    let n = 6;
    let a = second_difference(n);
    let mut b = vec![0.0; n * n];
    for i in 0..n {
        b[i * n + i] = 4.0 + i as f64;
        if i > 0 {
            b[i * n + i - 1] = 0.5;
            b[(i - 1) * n + i] = 0.5;
        }
    }
    let e = generalized_symmetric_eigen(&a, &b, n).expect("ok");
    for j in 0..n {
        let xj = e.vector(j);
        for i in 0..n {
            let xi = e.vector(i);
            let bx: f64 = (0..n)
                .map(|r| xi[r] * (0..n).map(|c| b[r * n + c] * xj[c]).sum::<f64>())
                .sum();
            assert!(
                (bx - if i == j { 1.0 } else { 0.0 }).abs() < 1e-13,
                "{i} {j} {bx}"
            );
        }
        for r in 0..n {
            let ax: f64 = (0..n).map(|c| a[r * n + c] * xj[c]).sum();
            let bx: f64 = (0..n).map(|c| b[r * n + c] * xj[c]).sum();
            assert!((ax - e.values[j] * bx).abs() < 1e-13);
        }
    }
}

#[test]
fn rejects_bad_input_without_panicking() {
    assert!(matches!(
        symmetric_eigen(&[1.0, 2.0, 3.0], 2),
        Err(SymEigenError::SizeMismatch { .. })
    ));
    assert_eq!(
        symmetric_eigen(&[f64::NAN], 1),
        Err(SymEigenError::NotFinite)
    );
    assert!(matches!(
        generalized_symmetric_eigen(&[1.0, 0.0, 0.0, 1.0], &[1.0, 2.0, 2.0, 1.0], 2),
        Err(SymEigenError::NotPositiveDefinite { index: 1, .. })
    ));
    let e = symmetric_eigen(&[], 0).expect("empty");
    assert!(e.values.is_empty());
}

#[test]
fn huge_entries_do_not_overflow() {
    // 二乗和が f64 を超える（1e200² = 1e400）。固有値は ±1e200。
    let e = symmetric_eigen(&[0.0, 1e200, 1e200, 0.0], 2).expect("eigen");
    assert!((e.values[0] + 1e200).abs() < 1e188, "{:?}", e.values);
    assert!((e.values[1] - 1e200).abs() < 1e188, "{:?}", e.values);
    // 上下三角の和（2.4e308）が f64 を超える。
    let e = symmetric_eigen(&[0.0, 1.2e308, 1.2e308, 0.0], 2).expect("eigen");
    assert!(e.values.iter().all(|v| v.is_finite()), "{:?}", e.values);
    assert!((e.values[1] - 1.2e308).abs() < 1e295, "{:?}", e.values);
}

/// 対角行列の固有値は対角成分そのもの。最大値で割ると 1e-100 / 1e308 が 0 に潰れるので、割らない。
#[test]
fn a_diagonal_matrix_keeps_a_tiny_eigenvalue_next_to_a_huge_one() {
    let a = [1e308, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1e-100];
    let e = symmetric_eigen(&a, 3).unwrap();
    assert_eq!(e.values, vec![1e-100, 1.0, 1e308]);
}

/// 最小サブノーマル `s` の非対角（平均 `0.5*s+0.5*0` が 0 に潰れる）を対角行列と誤判定して消してはならない。固有値は ±s と 0。
#[test]
fn a_smallest_subnormal_off_diagonal_is_not_taken_for_a_diagonal_matrix() {
    let s = f64::from_bits(1);
    let a = [0.0, s, 0.0, s, 0.0, 0.0, 0.0, 0.0, 0.0];
    let e = symmetric_eigen(&a, 3).unwrap();
    assert_eq!(e.values, vec![-s, 0.0, s]);
}

/// 独立した対角成分（ほかの成分と非対角でつながらない）は、別の区画の大きな成分で割って潰さない。
#[test]
fn an_independent_tiny_entry_survives_a_coupled_huge_block() {
    let s = f64::from_bits(1);
    let a = [1e308, s, 0.0, s, 1.0, 0.0, 0.0, 0.0, 1e-100];
    let e = symmetric_eigen(&a, 3).unwrap();
    // 1 は 1e308 と同じ区画なので、尺度をそろえると 1e-308（サブノーマル）になり末尾の桁を失う。
    assert_eq!((e.values[0], e.values[2]), (1e-100, 1e308));
    assert!((e.values[1] - 1.0).abs() < 1e-15, "{:?}", e.values);
    // 2 つの結合した区画の尺度が大きく違っても、小さいほうの固有値（±1e-200）が残る。
    let t = 1e-200;
    let a = [
        0.0, 1e300, 0.0, 0.0, 1e300, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, t, 0.0, 0.0, t, 0.0,
    ];
    let e = symmetric_eigen(&a, 4).unwrap();
    let want = [-1e300, -t, t, 1e300];
    for (got, want) in e.values.iter().zip(want) {
        assert!((got / want - 1.0).abs() < 1e-14, "{:?}", e.values);
    }
}

/// 収束判定も区画ごとに見る。区画 {0,1} の非対角は尺度 H で割ると 2^-54 になるが、行列全体のノルム（別区画の 1 を含む）で
/// 判定すると回転の前に収束とみなして固有値 ±1 を 0 にしてしまう。上下三角の平均は 1 なので固有値は -1, 1, 1。
#[test]
fn convergence_is_judged_per_block() {
    let h = 18_014_398_509_481_984.0; // 2^54
    let a = [0.0, h, 0.0, -h + 2.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let e = symmetric_eigen(&a, 3).unwrap();
    let want = [-1.0, 1.0, 1.0];
    for (got, want) in e.values.iter().zip(want) {
        assert!((got - want).abs() < 1e-12, "{:?}", e.values);
    }
}

/// 成分が 1e-154 を下回る区画では、非対角の二乗がアンダーフローして 0 になり、非対角が残っているのに収束とみなしていた。
/// t = 1.3e-162・d = 1e-160 の `[[0,1,t],[-1,0,t],[t,t,d]]`（上下三角の平均は `[[0,0,t],[0,0,t],[t,t,d]]`）の最小固有値は約 -2t²/d。
#[test]
fn off_diagonal_squares_that_underflow_do_not_stop_the_iteration() {
    let (t, d) = (1.3e-162, 1e-160);
    let a = [0.0, 1.0, t, -1.0, 0.0, t, t, t, d];
    let e = symmetric_eigen(&a, 3).unwrap();
    let want = -2.0 * (t / d) * t;
    assert!((e.values[0] / want - 1.0).abs() < 1e-3, "{:?}", e.values);
}

/// 区画の尺度で個別に割ると、巨大で異符号の成分（H = 2^54 の `H` と `-H+2`）の差が丸めで失われる。
/// 上下三角の平均では辺 (0,1) と (1,2) がともに 1 で、固有値は `[-√2, 0, 0, √2]`。和を先に取れば差 `2` が残る。
#[test]
fn opposite_sign_large_entries_keep_their_difference_when_scaled() {
    let h = 2.0_f64.powi(54);
    #[rustfmt::skip]
    let a = [
        0.0,       h,   1.5 * h, 2.0 * h,
        -h + 2.0,  0.0, 1.0,     0.0,
        -1.5 * h,  1.0, 0.0,     0.0,
        -2.0 * h,  0.0, 0.0,     0.0,
    ];
    let e = symmetric_eigen(&a, 4).unwrap();
    let r = 2.0_f64.sqrt();
    for (got, want) in e.values.iter().zip([-r, 0.0, 0.0, r]) {
        assert!((got - want).abs() < 1e-9, "{:?}", e.values);
    }
}
