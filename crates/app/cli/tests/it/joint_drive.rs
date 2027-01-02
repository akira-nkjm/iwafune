//! 関節の駆動の電力・発熱・寿命（デモの一時コピー）: パドル `SAP_PY` を種別 `joint_drive` の部品にして状態 `driving` の電力と
//! モードの時間を書くと、モードの負荷と熱がその時間平均で変わり、`power.joint_drive` が時間と総回転数を判定する。

use crate::common;

use common::{cli_json_any_verdict, demo_copy, run_cli};
use serde_json::Value;
use std::path::Path;

fn analyze(root: &Path, id: &str) -> Value {
    cli_json_any_verdict(root, &["analyze", id])
}

fn check<'a>(analysis: &'a Value, key: &str) -> &'a Value {
    let checks = analysis["checks"].as_array().unwrap();
    checks
        .iter()
        .find(|c| c["key"] == key)
        .unwrap_or_else(|| panic!("{key}: {checks:?}"))
}

fn row<'a>(rows: &'a Value, key: &str, id: &str) -> &'a Value {
    let rows = rows.as_array().unwrap();
    rows.iter().find(|r| r[key] == id).unwrap()
}

fn mission_load(root: &Path) -> f64 {
    let out = analyze(root, "power.mode_load");
    row(&out["output"]["modes"], "id", "MISSION")["total"]
        .as_f64()
        .unwrap()
}

#[test]
fn the_drive_power_heat_and_life_follow_the_driving_state() {
    let (_t, root) = demo_copy();

    // 駆動の値を書かないデモでは、回転数だけを出し、駆動の電力を数えていないと知らせる
    let plain = analyze(&root, "power.joint_drive");
    let time = check(&plain, "joint_drive_time:SAP_PY");
    assert_eq!(time["verdict"], "ok");
    assert!(time["message"].as_str().unwrap().contains("not counted"));
    let mission = row(&plain["output"]["by_mode"], "mode", "MISSION");
    // 軸が進行方向なので、太陽の方位は往復する（1 周に 4 × (90° − β)、β ≈ 22°）
    assert!(mission["revolutions_per_day"].as_f64().unwrap() > 1.0);
    let load = mission_load(&root);

    let file = root.join("parts/power/SAP_PY.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let text = text.replace("\"structure\"", "\"joint_drive\"").replace(
        "[attr.mass]",
        "[attr.power]\nhold = { value = 0.5, unit = \"W\" }\ndriving = { value = 4.0, unit = \"W\" }\n\n[attr.mass]",
    );
    std::fs::write(&file, text).unwrap();
    for mode in ["NOMINAL", "SAFE", "DOWNLINK"] {
        run_cli(&root, &["mode", "set", mode, "SAP_PY", "hold"]);
    }
    let driving = [
        "mode",
        "set",
        "MISSION",
        "SAP_PY",
        "hold",
        "--duty",
        "driving=0.1",
    ];
    run_cli(&root, &driving);

    // 0.5 W × 0.9 + 4 W × 0.1 = 0.85 W
    assert!((mission_load(&root) - load - 0.85).abs() < 1e-9);
    // 上限が無いので時間は比べられない。DOWNLINK もナディア指向で回るのに、駆動の時間が無い
    let out = analyze(&root, "power.joint_drive");
    let time = check(&out, "joint_drive_time:SAP_PY");
    assert_eq!(time["verdict"], "warning");
    let message = time["message"].as_str().unwrap();
    assert!(message.contains("DOWNLINK (written 0 %)"), "{message}");
    assert!(!message.contains("MISSION"), "{message}");
    // 太陽を向くモードでは関節は回らない
    assert!(!message.contains("NOMINAL"), "{message}");

    // デモのミッション期間での総回転数の半分の定格は違反
    let turns = out["output"]["joints"][0]["mission_revolutions"]
        .as_f64()
        .unwrap();
    let rated = format!("{}", (turns / 2.0).round());
    run_cli(&root, &["set", "SAP_PY.rated_revolutions", &rated]);
    let out = analyze(&root, "power.joint_drive");
    let life = check(&out, "joint_life:SAP_PY");
    assert_eq!(life["verdict"], "violation");
    assert!((life["margin"].as_f64().unwrap() + 0.5).abs() < 1e-3);
}
