//! 関節に従う内部の放射（デモの一時コピー）: 機体の中の部品 `BAT` を `fixed` の関節で 90° 回した設計の温度は、同じ姿勢を
//! `[pose]` に書いた設計と同じで、回さない設計とは違う。影を使わない設定でも、形態係数の箱から関節が解析へ渡る。

use crate::common;

use common::{cli_json_any_verdict, demo_copy, run_cli};
use std::path::Path;

/// 影を使わず、内部の放射を形態係数から出すデモ。
fn demo_with_view_factors() -> (tempfile::TempDir, std::path::PathBuf) {
    let (tmp, root) = demo_copy();
    for (key, value) in [
        ("analysis.thermal.view_factors.emissivity", "0.8"),
        ("analysis.thermal.shadowing", "false"),
    ] {
        run_cli(&root, &["set", key, value]);
    }
    (tmp, root)
}

/// `thermal.steady` の最初のケースの節点の温度 [K]。
fn temperatures(root: &Path) -> Vec<f64> {
    let out = cli_json_any_verdict(root, &["analyze", "thermal.steady"]);
    let nodes = out["output"]["cases"][0]["nodes"].as_array().unwrap();
    nodes
        .iter()
        .map(|n| n["temperature"].as_f64().unwrap())
        .collect()
}

fn largest_gap(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len());
    let gaps = a.iter().zip(b).map(|(x, y)| (x - y).abs());
    gaps.fold(0.0, f64::max)
}

#[test]
fn a_joint_inside_the_body_gives_the_temperatures_of_the_turned_pose() {
    let (_a, still) = demo_with_view_factors();
    let (_b, jointed) = demo_with_view_factors();
    let joint = [
        "part", "joint", "BAT", "--axis", "0 1 0", "--law", "fixed", "--angle", "90 deg",
    ];
    run_cli(&jointed, &joint);
    let (_c, posed) = demo_with_view_factors();
    let file = posed.join("parts/power/BAT.toml");
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let text = std::fs::read_to_string(&file).unwrap().replacen(
        "[pose]\n",
        &format!("[pose]\norientation = {{ w = {half}, x = 0.0, y = {half}, z = 0.0 }}\n"),
        1,
    );
    std::fs::write(&file, text).unwrap();

    let turned = temperatures(&jointed);
    let written = temperatures(&posed);
    assert!(largest_gap(&turned, &written) < 1e-6);
    let gap = largest_gap(&turned, &temperatures(&still));
    assert!(gap > 1e-2, "{gap}");
}
