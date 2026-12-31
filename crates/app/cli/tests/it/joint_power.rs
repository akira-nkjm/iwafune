//! 関節の入口から出口まで（デモの一時コピー）: 太陽電池パドル `SAP_PY` に太陽追尾の関節を CLI で付け、電源の解析が
//! 動く法線と影で発電を出すこと、結果が関節を使う範囲を伝えること、関節の無い設計は変わらないこと。
//!
//! 手計算の向き: デモの既定のケースはナディア指向（+Z がナディア、+Y が速度方向）で β = 60°。軌道面の法線は機体の x 軸で、
//! パドルのセル（法線 +X）は書かれた姿勢のままだと入射が cos(入射) = sin β = 0.866 で一定。回転軸 y（速度方向）のまわりに
//! 追尾すると、太陽の x 成分（sin β）は変わらず、回転軸方向の成分 s·ŷ = −cos β sin φ（φ: 太陽直下点からの軌道の位相）だけが
//! 残りの入射を決めて cos(入射) = √(1 − cos²β sin²φ) ≥ sin β。**どの日照サンプルでも追尾のほうが小さくなることはない**ので、
//! セルの発電は増え（上限は垂直入射の 1/sin β = 1.1547 倍）、関節の無いパネルは変わらない。

use crate::common;

use common::{cli_json_any_verdict, demo_copy_without_joint, run_cli};
use serde_json::Value;
use std::path::Path;

fn analyze(root: &Path, id: &str) -> Value {
    cli_json_any_verdict(root, &["analyze", id])
}

fn panel(out: &Value, id: &str) -> f64 {
    out["output"]["panels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap()["orbit_average"]
        .as_f64()
        .unwrap()
}

fn has_check(analysis: &Value, key: &str) -> bool {
    analysis["checks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["key"] == key)
}

/// 追尾 / 固定の発電の比（日照中の平均）の手計算: `mean_φ √(1 − cos²β sin²φ) / sin β`、φ は日照の弧
/// （日照の割合 `fraction` の弧 ±π·fraction）の上で一様。
fn tracked_over_fixed(beta_rad: f64, fraction: f64) -> f64 {
    let half = std::f64::consts::PI * fraction;
    let n = 20_000;
    let mean = (0..n)
        .map(|k| {
            let phi = -half + 2.0 * half * (f64::from(k) + 0.5) / f64::from(n);
            (1.0 - beta_rad.cos().powi(2) * phi.sin().powi(2)).sqrt()
        })
        .sum::<f64>()
        / f64::from(n);
    mean / beta_rad.sin()
}

fn add_tracking_paddle(root: &Path) {
    run_cli(
        root,
        &[
            "part",
            "joint",
            "SAP_PY",
            "--axis",
            "0 1 0",
            "--law",
            "sun_tracking",
            "--track",
            "1 0 0",
            "--range",
            "-180 .. 180 deg",
        ],
    );
}

#[test]
fn a_sun_tracking_paddle_raises_generation_by_the_incidence_factor() {
    let (_t, root) = demo_copy_without_joint();
    // この比較では入射余弦だけを照合するため、固定時と追尾時の両方で影を切ります。
    run_cli(
        &root,
        &["setting", "set", "analysis.power.shadowing", "false"],
    );
    let before = analyze(&root, "power.orbit_generation");
    assert!(!has_check(&before, "joint_pose"));
    assert!(before["output"].get("joint_angles").is_none());

    add_tracking_paddle(&root);
    let after = analyze(&root, "power.orbit_generation");

    // 関節の無いパネル（本体の面）は変わらない。パドルのセルは増え、増え方は垂直入射の 1/sin β 倍を超えない
    let sin_beta = 60f64.to_radians().sin();
    for id in ["SP_MX", "SP_MY", "SP_PX", "SP_PY"] {
        assert_eq!(panel(&before, id), panel(&after, id), "{id}");
    }
    let cells = ["CELL_MOD_1", "CELL_MOD_2", "CELL_MOD_3", "CELL_MOD_4"];
    for id in cells {
        let ratio = panel(&after, id) / panel(&before, id);
        assert!(ratio > 1.0 && ratio <= 1.0 / sin_beta, "{id}: {ratio}");
    }
    let (b, a) = (&before["output"], &after["output"]);
    let gain: f64 = cells
        .iter()
        .map(|id| panel(&after, id) - panel(&before, id))
        .sum();
    let total = a["orbit_average"].as_f64().unwrap() - b["orbit_average"].as_f64().unwrap();
    assert!((total - gain).abs() < 1e-9, "{total} vs {gain}");

    // 手計算との照合。関節の角度の振れ幅 θ_max = atan(cos β / sin β) = 90° − β から、日照中の β を読み、
    // 追尾 / 固定の比 `mean √(1 − cos²β sin²φ) / sin β` と比べる。1 サンプルの日照の端の取り方は日照中の約 2250
    // サンプルの 1 つ（0.044 %）なので、許す差は 0.05 %
    let joint = &a["joint_angles"][0];
    assert_eq!(joint["id"], "SAP_PY");
    let swing = (joint["max"].as_f64().unwrap() - joint["min"].as_f64().unwrap()) / 2.0;
    let beta = std::f64::consts::FRAC_PI_2 - swing;
    assert!(
        (beta.to_degrees() - 60.0).abs() < 0.2,
        "{}",
        beta.to_degrees()
    );
    let fraction = a["sunlit_fraction"].as_f64().unwrap();
    let expect = tracked_over_fixed(beta, fraction);
    let got = panel(&after, cells[0]) / panel(&before, cells[0]);
    assert!(
        (got / expect - 1.0).abs() < 5e-4,
        "ratio {got} vs hand calculation {expect}"
    );

    // 関節の角度の系列があります。
    let channels = a["series"]["channels"].as_array().unwrap();
    assert!(channels.iter().any(|c| c["key"] == "joint:SAP_PY"
        && c["kind"] == "joint_angle"
        && c["dimension"] == "Angle"));
}

#[test]
fn paddle_motion_includes_mounted_cells_and_shades_a_body_cell() {
    let (_t, root) = demo_copy_without_joint();
    let before = analyze(&root, "power.orbit_generation");
    add_tracking_paddle(&root);
    let after = analyze(&root, "power.orbit_generation");
    let motion = &after["input"]["array"]["joints"][0]["motion"];
    assert_eq!(
        motion["boxes"],
        serde_json::json!([
            "CELL_MOD_1",
            "CELL_MOD_2",
            "CELL_MOD_3",
            "CELL_MOD_4",
            "SAP_PY"
        ])
    );
    assert!(panel(&after, "SP_PX") < panel(&before, "SP_PX"));
    let note = after["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["key"] == "joint_pose")
        .expect("the power result carries the joint_pose note");
    let message = note["message"].as_str().unwrap();
    assert_eq!(note["verdict"], "ok");
    assert!(
        message.contains("Shadows between parts follow the joint pose")
            && message.contains("covered and facing faces")
            && message.contains("written pose"),
        "{message}"
    );
}

/// 日照時・収支・逆算の解析も同じ動く法線を見て、同じ注意を載せる。関節を外すと、デモの結果に戻る。
#[test]
fn the_other_power_analyses_see_the_joint_and_removing_it_restores_the_demo() {
    let (_t, root) = demo_copy_without_joint();
    let ids = ["power.solar_sunlit", "power.energy_balance", "power.sizing"];
    let before: Vec<Value> = ids.iter().map(|id| analyze(&root, id)).collect();
    run_cli(
        &root,
        &[
            "part",
            "joint",
            "SAP_PY",
            "--axis",
            "0 1 0",
            "--law",
            "sun_tracking",
            "--track",
            "1 0 0",
        ],
    );
    let after: Vec<Value> = ids.iter().map(|id| analyze(&root, id)).collect();
    for (id, a) in ids.iter().zip(&after) {
        assert!(has_check(a, "joint_pose"), "{id}");
    }
    // 日照時: ナディア指向のケースでセルの平均電力が増える（固定のときの入射 sin β 以上。上の手計算）
    let panels = |v: &Value| -> Vec<f64> {
        v["output"]["cases"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|c| c["panels"].as_array().unwrap().iter())
            .filter(|p| p["id"].as_str().unwrap().starts_with("CELL_MOD"))
            .map(|p| p["bol"].as_f64().unwrap())
            .collect()
    };
    let (pb, pa) = (panels(&before[0]), panels(&after[0]));
    assert!(pb.iter().zip(&pa).all(|(b, a)| a >= b), "{pb:?} {pa:?}");
    assert!(pb.iter().zip(&pa).any(|(b, a)| a > b));
    assert!(after[0]["output"]["joint_angles"][0]["joint_angles"].is_array());
    // 収支: 周回平均の発電が増え、関節の角度の範囲が載る
    let generation = |v: &Value| v["output"]["orbit_average_generation"].as_f64().unwrap();
    assert!(generation(&after[1]) > generation(&before[1]));
    assert!(after[1]["output"]["joint_angles"][0]["id"] == "SAP_PY");
    // 関節を外すと、どの解析もデモのまま（JSON の全体が同じ）
    run_cli(&root, &["part", "joint", "SAP_PY", "--rm"]);
    for (id, b) in ids.iter().zip(&before) {
        let again = analyze(&root, id);
        assert_eq!(&again["output"], &b["output"], "{id}");
        assert!(!has_check(&again, "joint_pose"), "{id}");
    }
}

/// 関節の軸と向ける方向は、有効な形態の機体座標で解析に渡る（`STOWED` はパドルを +Z まわりに 180° 回すので、軸 +Y は −Y、
/// 向ける方向 +X は −X）。形態は関節を変えず、姿勢だけを置き換える。
#[test]
fn the_axis_is_expressed_in_the_body_frame_of_the_configuration_in_effect() {
    let (_t, root) = demo_copy_without_joint();
    run_cli(
        &root,
        &[
            "part",
            "joint",
            "SAP_PY",
            "--axis",
            "0 1 0",
            "--law",
            "sun_tracking",
            "--track",
            "1 0 0",
        ],
    );
    let joint = |extra: &[&str]| {
        let mut args = vec!["analyze", "power.orbit_generation"];
        args.extend_from_slice(extra);
        cli_json_any_verdict(&root, &args)["input"]["array"]["joints"][0].clone()
    };
    let near = |v: &Value, want: [f64; 3]| {
        ["x", "y", "z"]
            .iter()
            .zip(want)
            .all(|(k, w)| (v[*k].as_f64().unwrap() - w).abs() < 1e-9)
    };
    let base = joint(&[]);
    assert!(near(&base["axis"], [0.0, 1.0, 0.0]), "{base}");
    assert!(near(&base["law"]["track"], [1.0, 0.0, 0.0]), "{base}");
    let stowed = joint(&["--configuration", "STOWED"]);
    assert!(near(&stowed["axis"], [0.0, -1.0, 0.0]), "{stowed}");
    assert!(near(&stowed["law"]["track"], [-1.0, 0.0, 0.0]), "{stowed}");
}

/// 1 つの面の連鎖に関節が 2 つあるとき（パドルとセルの両方）は、両方の角度を使う（角度の手計算は
/// `sat_analysis` の `power/solar/joint_tests.rs`）。
#[test]
fn two_joints_on_one_chain_both_turn_the_panel() {
    let (_t, root) = demo_copy_without_joint();
    for args in [
        [
            "part",
            "joint",
            "SAP_PY",
            "--axis",
            "0 1 0",
            "--law",
            "sun_tracking",
            "--track",
            "1 0 0",
        ],
        [
            "part",
            "joint",
            "CELL_MOD_1",
            "--axis",
            "0 0 1",
            "--law",
            "fixed",
            "--angle",
            "10 deg",
        ],
    ] {
        run_cli(&root, &args);
    }
    let run = || {
        let out = cli_json_any_verdict(&root, &["analyze", "power.orbit_generation"]);
        assert_eq!(out["status"], "ok");
        out["output"].clone()
    };
    let both = run();
    let ids: Vec<&str> = both["joint_angles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["SAP_PY", "CELL_MOD_1"]);
    // 関節を 1 つに戻すと、角度の欄もパドルだけになる
    run_cli(&root, &["part", "joint", "CELL_MOD_1", "--rm"]);
    let one = run();
    assert_eq!(one["joint_angles"].as_array().unwrap().len(), 1);
    let average = |v: &serde_json::Value| v["orbit_average"].as_f64().unwrap();
    assert!(average(&both) != average(&one));
}

/// 駆動の角速度の上限を CLI で書くと、追い付けない時間の割合と発電の減少が出る。上限の無い関節の結果には欄が無く、
/// 十分に速い上限では発電が変わらない。
#[test]
fn a_slow_drive_reports_its_lag_and_the_lost_generation() {
    let (_t, root) = demo_copy_without_joint();
    let paddle = |rate: Option<&str>| {
        let mut args = vec![
            "part",
            "joint",
            "SAP_PY",
            "--axis",
            "0 1 0",
            "--law",
            "sun_tracking",
            "--track",
            "1 0 0",
            "--range",
            "-180 .. 180 deg",
        ];
        args.extend(rate.iter().flat_map(|r| ["--max-rate", r]));
        run_cli(&root, &args);
        analyze(&root, "power.orbit_generation")["output"].clone()
    };
    let average = |o: &serde_json::Value| o["orbit_average"].as_f64().unwrap();
    let free = paddle(None);
    assert!(free.get("joint_rate").is_none());
    let quick = paddle(Some("10 deg/s"));
    assert_eq!(average(&quick), average(&free));
    assert_eq!(quick["joint_rate"]["orbit_average_loss"], 0.0);
    let slow = paddle(Some("0.001 deg/s"));
    let rate = &slow["joint_rate"];
    assert_eq!(rate["by_joint"][0]["id"], "SAP_PY");
    assert!(rate["by_joint"][0]["lagging_fraction"].as_f64().unwrap() > 0.5);
    assert_eq!(
        rate["unlimited_orbit_average"].as_f64().unwrap(),
        average(&free)
    );
    let loss = rate["orbit_average_loss"].as_f64().unwrap();
    assert!(loss > 0.0 && (average(&free) - loss - average(&slow)).abs() < 1e-9);
}
