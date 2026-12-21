//! 天体間の低推力（渦巻きの見積もり）の通し: デモの写しに地球 → 火星の低推力のマヌーバを CLI で足し、
//! `propulsion.maneuvers` の 3 区間の ΔV を手計算（円軌道の速さ・Edelbaum）と、推薬をロケット方程式と突き合わせる。
//! 地球 → 月（親子）の低推力と、日付つきの低推力は `fune check` が誤りにする。

use crate::common;

use common::{demo_copy, fune, run_cli};
use sat_astro::constants::{AU, G0, GM_MARS, GM_SUN, MU_EARTH, R_MARS};
use serde_json::Value;
use std::path::Path;

fn analyze(root: &Path) -> Value {
    let out = fune()
        .arg("--json")
        .arg("-C")
        .arg(root)
        .args(["analyze", "propulsion.maneuvers"])
        .output()
        .unwrap();
    let r: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!("analyze: {e}: {}", String::from_utf8_lossy(&out.stderr));
    });
    assert_eq!(r["status"], "ok", "{r}");
    r
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("{v} is not a number"))
}

fn close(a: f64, b: f64, tol: f64) {
    assert!(
        (a - b).abs() <= tol,
        "difference between {a} and {b} exceeds {tol}"
    );
}

/// デモの写しから軌道上のマヌーバを外し、火星への低推力のマヌーバだけにする。
fn spiral_setup(extra: &[&str]) -> (tempfile::TempDir, std::path::PathBuf) {
    let (tmp, root) = demo_copy();
    run_cli(&root, &["maneuver", "rm", "RAISE"]);
    run_cli(&root, &["maneuver", "rm", "DEORBIT"]);
    let mut add = vec![
        "maneuver",
        "add",
        "SPIRAL",
        "--category",
        "insertion",
        "--method",
        "low_thrust",
        "--thruster",
        "EPT",
        "--body",
        "mars",
        "--altitude",
        "300 km",
    ];
    add.extend(extra);
    run_cli(&root, &add);
    (tmp, root)
}

/// 区間: 脱出 `√(μ_地球/a)`（a は初期軌道の長半径）・太陽のまわり（面の角 1.85° 込みの Edelbaum）・捕獲 `√(μ_火星/a)`。
/// 推薬は `m_dry (e^(ΔV/v_e) − 1)`（デモの EPT は比推力 1200 s）。
#[test]
fn earth_to_mars_low_thrust_matches_hand_calculation() {
    let (_t, root) = spiral_setup(&[]);
    let r = analyze(&root);
    let m = &r["output"]["maneuvers"][0];
    let a0 = num(&r["input"]["initial_orbit"]["elements"]["semi_major_axis"]);
    let a1 = R_MARS + 300e3;
    let (r_e, r_m) = (1.000_002_6 * AU, 1.523_710_4 * AU);
    let (v_e, v_m) = ((GM_SUN / r_e).sqrt(), (GM_SUN / r_m).sqrt());
    let di = 1.85_f64.to_radians();
    let cruise = ((v_e - v_m).powi(2)
        + 4.0 * v_e * v_m * (0.25 * std::f64::consts::PI * di).sin().powi(2))
    .sqrt();
    let dv = [(MU_EARTH / a0).sqrt(), cruise, (GM_MARS / a1).sqrt()];
    let burns = m["burns"].as_array().unwrap();
    assert_eq!(burns.len(), 3, "{m}");
    // 手計算（円軌道の速さ）: 7 585.1・5 816.6・3 404.0 m/s。面の角の読みの違いは太陽のまわりで 0.5 m/s 以内
    close(num(&burns[0]["delta_v"]), dv[0], 1e-6);
    close(num(&burns[1]["delta_v"]), dv[1], 0.5);
    close(num(&burns[2]["delta_v"]), dv[2], 1e-6);
    assert_eq!(burns[0].get("central"), None);
    assert_eq!(burns[1]["central"], "sun");
    assert_eq!(burns[2]["central"], "mars");
    let total: f64 = dv.iter().sum();
    close(num(&m["delta_v"]), total, 0.5);
    let ve = 1200.0 * G0;
    let dry = num(&r["output"]["dry_mass"]);
    close(
        num(&m["propellant"]),
        dry * ((total / ve).exp() - 1.0),
        1e-3,
    );
    // 遷移の時間は連続噴射の時間（`m_p v_e / F`、デモの EPT は 1.2 mN）
    close(
        num(&m["transfer_time"]),
        num(&m["propellant"]) * ve / 1.2e-3,
        1.0,
    );
    assert_eq!(m["notes"], serde_json::json!(["low_thrust_spiral"]));
    assert_eq!(r["output"]["final_orbit"]["central"], "mars");
}

fn check_codes(root: &Path) -> Vec<String> {
    let out = fune()
        .arg("--json")
        .arg("-C")
        .arg(root)
        .arg("check")
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let list = v["diagnostics"]
        .as_array()
        .or_else(|| v.as_array())
        .unwrap_or_else(|| panic!("{v}"));
    list.iter()
        .filter(|d| d["severity"] == "error")
        .map(|d| d["code"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn refused_combinations_are_check_errors() {
    // 火星への日付なしの低推力は通る
    let (_t, root) = spiral_setup(&[]);
    assert!(check_codes(&root).is_empty());
    // 火星に着いたあとの月（親子でも兄弟でもない。出発の天体は実行の順で決まる）
    run_cli(
        &root,
        &[
            "maneuver",
            "add",
            "MOON",
            "--category",
            "insertion",
            "--method",
            "low_thrust",
            "--thruster",
            "EPT",
            "--body",
            "moon",
            "--altitude",
            "100 km",
            "--after",
            "SPIRAL",
        ],
    );
    assert_eq!(check_codes(&root), ["maneuver.body_method"]);
    // 日付つきは、書く時点（Op の検証）で断られる
    let (_t, root) = demo_copy();
    let out = fune()
        .arg("-C")
        .arg(&root)
        .args([
            "maneuver",
            "add",
            "DATED",
            "--category",
            "insertion",
            "--method",
            "low_thrust",
            "--thruster",
            "EPT",
            "--body",
            "mars",
            "--altitude",
            "300 km",
            "--depart",
            "2028-12-10T00:00:00Z",
            "--arrive",
            "2029-09-25T00:00:00Z",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let text =
        String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("maneuver.transfer_method") && text.contains("dated low-thrust"),
        "{text}"
    );
}
