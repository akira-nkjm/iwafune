//! 関節の可動範囲を姿勢の解析が使うこと（デモの一時コピー）: 太陽電池パドル `SAP_PY` に関節を付けると、姿勢変更の時間と
//! RW アンロードが可動範囲の最悪値を使い、その関節と角度を情報の判定で伝える。関節を外すと、またデモの結果に戻る。
//! 数値の手計算は `sat_analysis::structure::mass_properties::attitude` のテストにある（ここは入口から出口までのつながり）。

use crate::common;

use common::{cli_json_any_verdict, demo_copy_without_joint, run_cli};
use serde_json::Value;
use std::path::Path;

fn analyze(root: &Path, id: &str) -> Value {
    cli_json_any_verdict(root, &["analyze", id])
}

fn check<'a>(analysis: &'a Value, key: &str) -> Option<&'a Value> {
    analysis["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["key"] == key)
}

fn joint(root: &Path, extra: &[&str]) {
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
    ];
    args.extend_from_slice(extra);
    run_cli(root, &args);
}

#[test]
fn the_attitude_analyses_use_the_worst_case_over_the_joint_range() {
    let (_t, root) = demo_copy_without_joint();
    let ids = ["aocs.slew_time", "aocs.rw_unloading", "aocs.unload_time"];
    let before: Vec<Value> = ids.iter().map(|id| analyze(&root, id)).collect();
    assert!(check(&before[0], "joint_envelope_inertia").is_none());
    assert!(check(&before[1], "joint_envelope_arm").is_none());

    // 角度を書かない固定の関節（`fixed`）は書かれた姿勢と同じで、結果は変わらない
    let fixed = [
        "part", "joint", "SAP_PY", "--axis", "0 1 0", "--law", "fixed",
    ];
    run_cli(&root, &fixed);
    for (id, b) in ids.iter().zip(&before) {
        assert_eq!(&analyze(&root, id)["output"], &b["output"], "{id}");
    }

    // 角度を書いた固定の関節は、範囲の注意を足さず、その角度の慣性を使う（#852）。パドルの幅が z 軸から x 軸へ移り、
    // y 軸まわりは変わらない
    run_cli(&root, &[&fixed[..], &["--angle", "90 deg"]].concat());
    let turned = analyze(&root, "aocs.slew_time");
    assert!(check(&turned, "joint_envelope_inertia").is_none());
    let about = |v: &Value, k: usize| {
        v["output"]["axes"][k]["moment_of_inertia"]
            .as_f64()
            .unwrap()
    };
    assert!(about(&turned, 2) > about(&before[0], 2) * 1.02);

    joint(&root, &["--range", "-90 .. 90 deg"]);
    let slew = analyze(&root, "aocs.slew_time");
    let note = check(&slew, "joint_envelope_inertia").expect("slew note");
    let message = note["message"].as_str().unwrap();
    assert!(message.contains("joint `SAP_PY`"), "{message}");
    // 遅くなる側にしか動かない（最も遅い軸の時間は短くならない）
    let worst = |v: &Value| v["output"]["worst"]["time"].as_f64().unwrap();
    assert!(worst(&slew) >= worst(&before[0]));
    let inertia = |v: &Value, k: usize| {
        v["output"]["axes"][k]["moment_of_inertia"]
            .as_f64()
            .unwrap()
    };
    assert!((0..3).all(|k| inertia(&slew, k) >= inertia(&before[0], k)));
    assert!((0..3).any(|k| inertia(&slew, k) > inertia(&before[0], k)));

    let rw = analyze(&root, "aocs.rw_unloading");
    let gg = check(&rw, "joint_envelope_gravity_gradient").expect("gravity-gradient note");
    assert!(
        gg["message"]
            .as_str()
            .unwrap()
            .contains("difference of principal moments")
    );
    assert!(check(&rw, "joint_envelope_arm").is_some());

    // 関節を外すと、デモの結果に戻る
    run_cli(&root, &["part", "joint", "SAP_PY", "--rm"]);
    for (id, b) in ids.iter().zip(&before) {
        let again = analyze(&root, id);
        assert_eq!(&again["output"], &b["output"], "{id}");
        assert_eq!(again["checks"], b["checks"], "{id}");
    }
}

/// 質量を動かす関節が 2 つなら、質量特性と姿勢の解析は、同時に動かした最悪の値と、組み合わせの刻みを出す。
/// 1 つのときは、組み合わせの出力も注記も無い。
#[test]
fn two_joints_are_searched_together() {
    let (_t, root) = demo_copy_without_joint();
    joint(&root, &["--range", "-90 .. 90 deg"]);
    let one = analyze(&root, "structure.mass_properties");
    assert!(one["output"].get("joint_combination").is_none());
    assert!(check(&one, "joint_envelope_combined").is_none());

    let second = [
        "part",
        "joint",
        "CELL_MOD_1",
        "--axis",
        "0 1 0",
        "--law",
        "sun_tracking",
        "--track",
        "1 0 0",
    ];
    run_cli(&root, &second);
    let mass = analyze(&root, "structure.mass_properties");
    let combined = &mass["output"]["joint_combination"];
    assert_eq!(combined["joints"].as_array().unwrap().len(), 2);
    let reach = |v: &Value| {
        let c = &v["center_of_mass"];
        c["max"]["x"].as_f64().unwrap() - c["min"]["x"].as_f64().unwrap()
    };
    for alone in mass["output"]["joint_sweeps"].as_array().unwrap() {
        assert!(reach(combined) >= reach(alone) - 1e-12);
    }
    for id in ["aocs.slew_time", "aocs.rw_unloading"] {
        let note = analyze(&root, id);
        let note = check(&note, "joint_envelope_combined").expect("combined note");
        let message = note["message"].as_str().unwrap();
        assert!(message.contains("2 joints moved together"), "{message}");
    }
    // 干渉と円錐の遮りも、2 つの関節で決まる組を同時に動かして判定する
    for id in ["structure.interference", "structure.cone_clearance"] {
        let result = analyze(&root, id);
        assert!(
            result["output"]["joint_combination"]["pairs"].is_u64(),
            "{id}"
        );
        assert!(check(&result, "joint_clearance_combined").is_some(), "{id}");
    }
}
