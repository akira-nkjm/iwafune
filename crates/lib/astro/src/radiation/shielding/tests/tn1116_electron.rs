//! NBS TN 1116（初版 SHIELDOSE）の付録 C の例の電子・制動放射の線量を、印刷値と、元の SHIELDOSE-2 の Fortran の出力と比べる。

use super::{model, real};
use crate::radiation::shielding::*;
/// NBS TN 1116（Seltzer, 1980）付録 C の例の電子スペクトル（静止軌道、AE-I7-HI）。エネルギー [MeV] と微分フラックス
/// [/keV/cm²/s]（入力の `EUNIT` = 1000 で /MeV にする）。印刷の `INT SPEC 1.9162E+07`・`EAV 0.34290`。
const TN1116_ELECTRON_E: [f64; 28] = [
    0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 2.75, 3.0,
    3.25, 3.5, 3.75, 4.0, 4.25, 4.5, 4.75, 5.0, 5.5, 6.0,
];
const TN1116_ELECTRON_J: [f64; 28] = [
    7.5343e4, 5.7226e4, 3.5768e4, 2.0637e4, 1.2084e4, 7.7592e3, 5.3738e3, 4.0677e3, 3.3050e3,
    2.0840e3, 9.4707e2, 4.4939e2, 2.2097e2, 1.0413e2, 5.1592e1, 2.6350e1, 1.2667e1, 5.7739e0,
    2.9428e0, 1.8846e0, 1.4374e0, 1.1547e0, 8.4948e-1, 6.2276e-1, 4.8761e-1, 3.4227e-1, 2.1946e-1,
    1.2189e-2,
];

/// 同じ例の出力（1 年 = 3.1536e7 s の線量 [rad(Al)]、検出器はアルミ）: 深さ [g/cm²]、半無限の媒質の電子・制動放射、
/// 有限の板の透過面の電子・制動放射、球の中心の「半分の線量」の電子・制動放射（付録 C の 58〜60 ページの印刷値）。
const TN1116_ELECTRON_DOSE: [[f64; 7]; 12] = [
    [0.03, 6.237e6, 4.284e3, 4.130e6, 2.719e3, 1.150e7, 6.162e3],
    [0.05, 3.804e6, 3.299e3, 2.534e6, 2.252e3, 7.972e6, 5.239e3],
    [0.1, 1.573e6, 2.044e3, 1.059e6, 1.530e3, 3.848e6, 3.631e3],
    [0.2, 5.009e5, 1.145e3, 3.410e5, 9.277e2, 1.471e6, 2.171e3],
    [0.5, 4.403e4, 4.800e2, 3.040e4, 4.125e2, 1.975e5, 9.265e2],
    [1.0, 2.042e3, 2.719e2, 1.436e3, 2.279e2, 1.293e4, 4.699e2],
    [2.0, 5.124e1, 1.676e2, 3.669e1, 1.353e2, 3.843e2, 2.817e2],
    [3.0, 4.826e-1, 1.270e2, 3.263e-1, 1.005e2, 1.130e1, 2.153e2],
    [5.0, 0.0, 8.710e1, 0.0, 6.812e1, 0.0, 1.563e2],
    [7.0, 0.0, 6.556e1, 0.0, 5.104e1, 0.0, 1.245e2],
    [8.0, 0.0, 5.793e1, 0.0, 4.493e1, 0.0, 1.132e2],
    [10.0, 0.0, 4.619e1, 0.0, 0.0, 0.0, 0.0],
];

/// TN 1116 の付録 C の例（初版 SHIELDOSE）の電子・制動放射の線量と、同じ入力の SHIELDOSE-2 のデータでの値を比べる。
/// 許容は NISTIR 5477（Seltzer, 1994）の「Comparisons of Results」の新旧の比較から決めた（この試験の結果を見て決めていない）:
/// e-folding 0.1〜5 MeV の電子スペクトル・半無限のアルミ・アルミの検出器で、電子線量の差は深さ 1〜3 g/cm² まで「約 5 % 未満」、
/// それより深い制動放射の尾は新しい値が 0〜10 %（硬いスペクトル）から 40〜60 %（柔らかいスペクトル）小さい。
/// よって半無限の電子線量は 1 g/cm² まで比 1 ± 5 %、深さ 3 g/cm² 以上の制動放射は比 0.40〜1.00。
/// 有限の板と球、浅い所の制動放射は、文献に新旧の差の見積もりが無いので比を出すだけ。浅い所の制動放射が印刷値の
/// 1.6〜3.0 倍（半無限）になるのは計算の誤りではない（次の試験と `docs/trapped-radiation.md`、Issue #741）。
#[test]
fn electron_and_bremsstrahlung_doses_agree_with_the_tn1116_sample_within_the_published_differences()
{
    let Some(d) = real() else { return };
    let grid = EnergyGrid::new(0.1, 7.0, 101).unwrap();
    let per_mev: Vec<f64> = TN1116_ELECTRON_J.iter().map(|j| j * 1000.0).collect();
    let spec = GridSpectrum::from_table(grid, &TN1116_ELECTRON_E, &per_mev).unwrap();
    // 印刷の INT SPEC と EAV（入力の扱いが同じことの確かめ。スプラインの積分の差だけ）
    assert!(
        (spec.integral_flux() / 1.9162e7 - 1.0).abs() < 0.01,
        "{}",
        spec.integral_flux()
    );
    assert!(
        (spec.mean_energy() / 0.34290 - 1.0).abs() < 0.01,
        "{}",
        spec.mean_energy()
    );
    let m = model(&d, Detector::Aluminum, NuclearOption::None);
    let depths: Vec<f64> = TN1116_ELECTRON_DOSE.iter().map(|r| r[0]).collect();
    let doses = m.electron_dose(&spec, &depths).unwrap();
    // Gy/s → rad/年
    let rad_year = |v: f64| v * 100.0 * 3.1536e7;
    let ours = [
        &doses.electrons.semi_infinite,
        &doses.bremsstrahlung.semi_infinite,
        &doses.electrons.finite_slab,
        &doses.bremsstrahlung.finite_slab,
        &doses.electrons.sphere_half,
        &doses.bremsstrahlung.sphere_half,
    ];
    let ratio = |i: usize, c: usize| {
        let printed = TN1116_ELECTRON_DOSE[i][c + 1];
        (printed > 0.0).then(|| rad_year(ours[c][i]) / printed)
    };
    for (i, row) in TN1116_ELECTRON_DOSE.iter().enumerate() {
        let r: Vec<String> = (0..6)
            .map(|c| ratio(i, c).map_or("-".into(), |v| format!("{v:.3}")))
            .collect();
        eprintln!(
            "z {:>5} g/cm2: SHIELDOSE-2 / TN 1116 = {}",
            row[0],
            r.join(" ")
        );
    }
    for (i, row) in TN1116_ELECTRON_DOSE.iter().enumerate() {
        if row[0] <= 1.0 {
            let r = ratio(i, 0).unwrap();
            assert!((r - 1.0).abs() < 0.05, "electron, z {}: {r}", row[0]);
        }
        if row[0] >= 3.0 {
            let r = ratio(i, 1).unwrap();
            assert!(
                (0.40..=1.00).contains(&r),
                "bremsstrahlung, z {}: {r}",
                row[0]
            );
        }
    }
}

/// 同じ入力を元の SHIELDOSE-2（版 2.10）の Fortran で計算した線量 [rad/年]: 深さ [g/cm²]、半無限の電子・制動放射、有限の板の
/// 電子・制動放射、球の中心の「半分の線量」の電子・制動放射。IRBEM の `shieldose2.f` と `prot_and_elbr_bas2.f` を gfortran で
/// 組み、`IDET` = 1（アルミ）と 3（シリコン）、`INUC` = 1、`NPTSE` = 101、0.1〜7.0 MeV で動かした出力。
const FORTRAN_ALUMINUM: [[f64; 7]; 12] = [
    [
        0.03, 6.02328e6, 1.27777e4, 3.86969e6, 7.41837e3, 1.14582e7, 2.23068e4,
    ],
    [
        0.05, 3.69832e6, 8.57813e3, 2.38166e6, 5.05593e3, 7.61802e6, 1.58585e4,
    ],
    [
        0.1, 1.54712e6, 4.35112e3, 1.00035e6, 2.68452e3, 3.77245e6, 9.14039e3,
    ],
    [
        0.2, 5.00291e5, 1.88799e3, 3.24711e5, 1.33254e3, 1.42322e6, 4.34222e3,
    ],
    [
        0.5, 4.52209e4, 5.70430e2, 2.95113e4, 4.56992e2, 2.19800e5, 1.25719e3,
    ],
    [
        1.0, 2.11652e3, 2.78385e2, 1.39754e3, 2.31454e2, 1.11060e4, 5.16845e2,
    ],
    [
        2.0, 5.05574e1, 1.67311e2, 3.38347e1, 1.33136e2, 4.83567e2, 2.80797e2,
    ],
    [
        3.0, 6.87974e-1, 1.26181e2, 4.48300e-1, 9.86116e1, 8.67853e0, 2.17708e2,
    ],
    [5.0, 0.0, 8.43446e1, 0.0, 6.51713e1, 0.0, 1.57101e2],
    [7.0, 0.0, 6.17984e1, 0.0, 4.73164e1, 0.0, 1.23102e2],
    [8.0, 0.0, 5.38557e1, 0.0, 4.11506e1, 0.0, 1.11891e2],
    [10.0, 0.0, 4.17544e1, 0.0, 3.18509e1, 0.0, 9.06906e1],
];
const FORTRAN_SILICON: [[f64; 7]; 12] = [
    [
        0.03, 6.15645e6, 1.43736e4, 3.95793e6, 8.38001e3, 1.17108e7, 2.48279e4,
    ],
    [
        0.05, 3.78041e6, 9.72764e3, 2.43619e6, 5.83447e3, 7.78608e6, 1.78817e4,
    ],
    [
        0.1, 1.58174e6, 4.98758e3, 1.02334e6, 3.17377e3, 3.85687e6, 1.02957e4,
    ],
    [
        0.2, 5.11432e5, 2.24670e3, 3.32200e5, 1.62476e3, 1.45488e6, 5.04945e3,
    ],
    [
        0.5, 4.62450e4, 6.98764e2, 3.02018e4, 5.64059e2, 2.24762e5, 1.52783e3,
    ],
    [
        1.0, 2.16516e3, 3.41996e2, 1.43120e3, 2.84017e2, 1.13589e4, 6.40680e2,
    ],
    [
        2.0, 5.17562e1, 2.01067e2, 3.46671e1, 1.59212e2, 4.95045e2, 3.44125e2,
    ],
    [
        3.0, 7.03952e-1, 1.49955e2, 4.58858e-1, 1.16275e2, 8.88125e0, 2.62221e2,
    ],
    [5.0, 0.0, 9.91146e1, 0.0, 7.57149e1, 0.0, 1.86894e2],
    [7.0, 0.0, 7.20629e1, 0.0, 5.44494e1, 0.0, 1.45026e2],
    [8.0, 0.0, 6.26432e1, 0.0, 4.72139e1, 0.0, 1.31236e2],
    [10.0, 0.0, 4.83950e1, 0.0, 3.63835e1, 0.0, 1.05851e2],
];

/// 元の Fortran の出力と、すべての深さ・形状・2 つの検出器で一致する。許容 2e-5 は、出力の 6 桁の丸め（最大 5e-6）に余裕を付けた値。
#[test]
fn electron_and_bremsstrahlung_doses_reproduce_the_original_shieldose2_program() {
    let Some(d) = real() else { return };
    let grid = EnergyGrid::new(0.1, 7.0, 101).unwrap();
    let per_mev: Vec<f64> = TN1116_ELECTRON_J.iter().map(|j| j * 1000.0).collect();
    let spec = GridSpectrum::from_table(grid, &TN1116_ELECTRON_E, &per_mev).unwrap();
    for (detector, table) in [
        (Detector::Aluminum, FORTRAN_ALUMINUM),
        (Detector::Silicon, FORTRAN_SILICON),
    ] {
        let depths: Vec<f64> = table.iter().map(|r| r[0]).collect();
        let doses = model(&d, detector, NuclearOption::None)
            .electron_dose(&spec, &depths)
            .unwrap();
        let ours = [
            &doses.electrons.semi_infinite,
            &doses.bremsstrahlung.semi_infinite,
            &doses.electrons.finite_slab,
            &doses.bremsstrahlung.finite_slab,
            &doses.electrons.sphere_half,
            &doses.bremsstrahlung.sphere_half,
        ];
        for (i, row) in table.iter().enumerate() {
            for (c, column) in ours.iter().enumerate() {
                // Gy/s → rad/年
                let got = column[i] * 100.0 * 3.1536e7;
                let want = row[c + 1];
                assert!(
                    (got - want).abs() <= 2e-5 * want,
                    "{detector:?}, z {}, column {c}: {got:e} vs {want:e}",
                    row[0]
                );
            }
        }
    }
}
