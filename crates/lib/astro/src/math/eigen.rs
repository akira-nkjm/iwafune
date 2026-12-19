//! 対称 3×3 行列の固有値分解（巡回 Jacobi 法）。慣性テンソルの主慣性モーメント・主軸に使う。
// 3×3 の添字を明示したほうが式（Jacobi 回転）と対応が取りやすいので、範囲ループを許す。
#![allow(clippy::needless_range_loop)]

use super::sym_eigen::{block_units, blocks, symmetric_part};
use super::{Mat3, Vec3};

impl Mat3 {
    /// 対称行列の固有値（昇順）と固有ベクトル（列。単位ベクトルで右手系）。
    ///
    /// 巡回 Jacobi 法で非対角成分を消す。入力は対称とみなし、上三角と下三角の平均を使う。
    pub fn symmetric_eigen(&self) -> (Vec3, Mat3) {
        // 独立した区画ごとに最大絶対値で割って尺度を 1 にそろえる（平均の和や回転係数の差・二乗がオーバーフローしないように）。
        // 固有値は最後に区画の尺度で戻す。区画の決め方は密行列の固有値分解と同じ（`sym_eigen::blocks`）。
        let flat: Vec<f64> = self.m.iter().flatten().copied().collect();
        let unit = block_units(&flat, 3, &blocks(&flat, 3));
        let mut a = [[0.0; 3]; 3];
        for i in 0..3 {
            a[i][i] = self.m[i][i] / unit[i];
            for j in (i + 1)..3 {
                let s = symmetric_part(self.m[i][j], self.m[j][i], unit[i]);
                a[i][j] = s;
                a[j][i] = s;
            }
        }
        let mut v = Mat3::IDENTITY.m;
        let scale = a.iter().flatten().fold(0.0_f64, |m, x| m.max(x.abs()));
        for _sweep in 0..50 {
            let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
            if off <= f64::EPSILON * scale * 1e-2 || off == 0.0 {
                break;
            }
            for (p, q) in [(0, 1), (0, 2), (1, 2)] {
                rotate(&mut a, &mut v, p, q);
            }
        }
        (0..3).for_each(|i| a[i][i] *= unit[i]);
        sorted(a, v)
    }
}

/// (p, q) 成分を消す Jacobi 回転を `a` に施し、`v` に累積する。
fn rotate(a: &mut [[f64; 3]; 3], v: &mut [[f64; 3]; 3], p: usize, q: usize) {
    if a[p][q] == 0.0 {
        return;
    }
    // 尺度をそろえた後でも、対角差と二乗が大きくならないように hypot を使う。
    let theta = (0.5 * a[q][q] - 0.5 * a[p][p]) / a[p][q];
    let t = theta.signum() / (theta.abs() + theta.hypot(1.0));
    let t = if theta == 0.0 { 1.0 } else { t };
    let c = 1.0 / (t * t + 1.0).sqrt();
    let s = t * c;
    for k in 0..3 {
        let (akp, akq) = (a[k][p], a[k][q]);
        a[k][p] = c * akp - s * akq;
        a[k][q] = s * akp + c * akq;
    }
    for k in 0..3 {
        let (apk, aqk) = (a[p][k], a[q][k]);
        a[p][k] = c * apk - s * aqk;
        a[q][k] = s * apk + c * aqk;
    }
    for row in v.iter_mut() {
        let (vp, vq) = (row[p], row[q]);
        row[p] = c * vp - s * vq;
        row[q] = s * vp + c * vq;
    }
}

/// 固有値を昇順に並べ、固有ベクトルの列を右手系にそろえる。
fn sorted(a: [[f64; 3]; 3], v: [[f64; 3]; 3]) -> (Vec3, Mat3) {
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|&i, &j| a[i][i].total_cmp(&a[j][j]));
    let col = |i: usize| Vec3::new(v[0][i], v[1][i], v[2][i]);
    let (c0, c1) = (col(idx[0]), col(idx[1]));
    let c2 = c0.cross(c1);
    (
        Vec3::new(a[idx[0]][idx[0]], a[idx[1]][idx[1]], a[idx[2]][idx[2]]),
        Mat3::from_columns(c0, c1, c2),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Quat;

    /// 対角行列の固有値は対角成分そのもの。最大値で割ると 1e-100 / 1e308 が 0 に潰れるので、割らない。
    #[test]
    fn a_diagonal_matrix_keeps_a_tiny_eigenvalue_next_to_a_huge_one() {
        let (w, _) = Mat3::diagonal(Vec3::new(1e308, 1.0, 1e-100)).symmetric_eigen();
        assert_eq!((w.x, w.y, w.z), (1e-100, 1.0, 1e308));
    }

    /// 最小サブノーマル `s` の非対角（平均 `0.5*s+0.5*0` が 0 に潰れる）を対角行列と誤判定して消してはならない。
    /// 固有値は ±s と 0。
    #[test]
    fn a_smallest_subnormal_off_diagonal_is_not_taken_for_a_diagonal_matrix() {
        let s = f64::from_bits(1);
        let m = Mat3 {
            m: [[0.0, s, 0.0], [s, 0.0, 0.0], [0.0, 0.0, 0.0]],
        };
        let (w, _) = m.symmetric_eigen();
        assert_eq!((w.x, w.y, w.z), (-s, 0.0, s));
    }

    /// 独立した対角成分（ほかの成分と非対角でつながらない）は、別の区画の大きな成分で割って潰さない。
    /// `[[1e308, s, 0], [s, 1, 0], [0, 0, 1e-100]]`（s は最小サブノーマル）の 1e-100 は残る。
    #[test]
    fn an_independent_tiny_entry_survives_a_coupled_huge_block() {
        let s = f64::from_bits(1);
        let m = Mat3 {
            m: [[1e308, s, 0.0], [s, 1.0, 0.0], [0.0, 0.0, 1e-100]],
        };
        let (w, _) = m.symmetric_eigen();
        // 1 は 1e308 と同じ区画なので、尺度をそろえると 1e-308（サブノーマル）になり末尾の桁を失う。
        assert_eq!((w.x, w.z), (1e-100, 1e308));
        assert!((w.y - 1.0).abs() < 1e-15, "{w:?}");
    }

    #[test]
    fn huge_entries_do_not_overflow() {
        // 非対角の和 2.4e308 が f64 を超える。固有値は ±1.2e308。
        let m = Mat3 {
            m: [[0.0, 1.2e308, 0.0], [1.2e308, 0.0, 0.0], [0.0, 0.0, 1.0]],
        };
        let (w, v) = m.symmetric_eigen();
        assert!(
            w.x.is_finite() && w.y.is_finite() && w.z.is_finite(),
            "{w:?}"
        );
        assert!(
            (w.x + 1.2e308).abs() < 1e293 && (w.z - 1.2e308).abs() < 1e293,
            "{w:?}"
        );
        assert!((v.determinant() - 1.0).abs() < 1e-12);
        // 対角差が f64 を超える（1.5e308 − (−1.5e308)）。
        let m = Mat3 {
            m: [
                [1.5e308, 1e300, 0.0],
                [1e300, -1.5e308, 0.0],
                [0.0, 0.0, 0.0],
            ],
        };
        let (w, _) = m.symmetric_eigen();
        assert!(
            (w.x + 1.5e308).abs() < 1e293 && (w.z - 1.5e308).abs() < 1e293,
            "{w:?}"
        );
    }

    #[test]
    fn diagonal_tensor() {
        let m = Mat3::diagonal(Vec3::new(3.0, 1.0, 2.0));
        let (w, v) = m.symmetric_eigen();
        assert_eq!(w, Vec3::new(1.0, 2.0, 3.0));
        assert!((v.column(0).dot(Vec3::Y)).abs() > 1.0 - 1e-15);
        assert!((v.determinant() - 1.0).abs() < 1e-14);
    }

    #[test]
    fn rotated_diagonal_tensor_recovers_axes() {
        let d = Vec3::new(0.05, 0.12, 0.31);
        let r = Quat::from_axis_angle(Vec3::new(0.3, -1.0, 0.7), 1.1).to_matrix();
        // I = R D Rᵀ
        let inertia = r.mul(&Mat3::diagonal(d)).mul(&r.transpose());
        let (w, v) = inertia.symmetric_eigen();
        assert!((w - d).norm() < 1e-14, "{w:?}");
        for i in 0..3 {
            // 固有ベクトルは R の列と（符号を除いて）一致し、I v = λ v
            assert!((v.column(i).dot(r.column(i)).abs() - 1.0).abs() < 1e-12);
            let iv = inertia.mul_vec(v.column(i));
            assert!((iv - v.column(i) * w.to_array()[i]).norm() < 1e-14);
        }
        assert!((v.determinant() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn repeated_eigenvalues_are_handled() {
        let m = Mat3 {
            m: [[2.0, 1.0, 0.0], [1.0, 2.0, 0.0], [0.0, 0.0, 3.0]],
        };
        let (w, v) = m.symmetric_eigen();
        assert!((w - Vec3::new(1.0, 3.0, 3.0)).norm() < 1e-14);
        let back = v.mul(&Mat3::diagonal(w)).mul(&v.transpose());
        for i in 0..3 {
            for j in 0..3 {
                assert!((back.m[i][j] - m.m[i][j]).abs() < 1e-13);
            }
        }
    }
}
