//! NBS TN 1116（初版 SHIELDOSE）の付録 C の例の電子・制動放射の線量との比較。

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
/// 有限の板と球、浅い所の制動放射は、文献に新旧の差の見積もりが無いので比を出すだけ。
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
