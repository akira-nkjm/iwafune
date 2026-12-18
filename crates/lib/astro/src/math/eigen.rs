//! 対称 3×3 行列の固有値分解（巡回 Jacobi 法）。慣性テンソルの主慣性モーメント・主軸に使う。
// 3×3 の添字を明示したほうが式（Jacobi 回転）と対応が取りやすいので、範囲ループを許す。
#![allow(clippy::needless_range_loop)]

use super::{Mat3, Vec3};

impl Mat3 {
    /// 対称行列の固有値（昇順）と固有ベクトル（列。単位ベクトルで右手系）。
    ///
    /// 巡回 Jacobi 法で非対角成分を消す。入力は対称とみなし、上三角と下三角の平均を使う。
    pub fn symmetric_eigen(&self) -> (Vec3, Mat3) {
        let mut a = self.m;
        // 先に最大絶対値で割って尺度を 1 にそろえる（平均の和や回転係数の差・二乗がオーバーフローしないように）。
        // 固有値は最後に尺度を戻す。非有限な成分があるときは割らない。
        // 対角行列は回転が要らず、最大値で割ると小さい固有値が 0 に潰れる（diag(1e308, 1, 1e-100) の 1e-100 / 1e308）ので割らない。
        let diagonal =
            (0..3).all(|i| (0..3).all(|j| i == j || 0.5 * a[i][j] + 0.5 * a[j][i] == 0.0));
        // 先に最大絶対値で割って尺度を 1 にそろえる（平均の和や回転係数の差・二乗がオーバーフローしないように）。
        // 固有値は最後に尺度を戻す。非有限な成分があるときは割らない。
        // 対角行列は回転が要らず、最大値で割ると小さい固有値が 0 に潰れる（diag(1e308, 1, 1e-100) の 1e-100 / 1e308）ので割らない。
        let diagonal = a[0][1] == a[1][0] && a[0][2] == a[2][0] && a[1][2] == a[2][1] && {
            // 上三角と下三角の平均が 0 になる（= 非対角が 0 または互いに打ち消す）場合も含めるため、平均で判定する
            true
        } && (0..3).all(|i| (0..3).all(|j| i == j || 0.5 * a[i][j] + 0.5 * a[j][i] == 0.0));
        // 先に最大絶対値で割って尺度を 1 にそろえる（平均の和や回転係数の差・二乗がオーバーフローしないように）。
        // 固有値は最後に尺度を戻す。非有限な成分があるときは割らない。
        let raw_scale = a.iter().flatten().fold(0.0_f64, |m, x| m.max(x.abs()));
        let unit = if !diagonal && raw_scale.is_finite() && raw_scale > 0.0 {
            raw_scale
        } else {
            1.0
        };
        a.iter_mut().flatten().for_each(|x| *x /= unit);
        for i in 0..3 {
            for j in (i + 1)..3 {
                let s = 0.5 * a[i][j] + 0.5 * a[j][i];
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
        let (w, vecs) = sorted(a, v);
        (w.scale(unit), vecs)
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
