//! デモが持つ関節（展開式パドル `SAP_PY` の太陽追尾。y 軸まわり、-90° から 90°）: 関節のある形のデモのまま、
//! 打ち上げの形態（`STOWED`）の構造の解析は関節の有無で変わらないこと、太陽指向のモードの発電は変わらず、ナディア指向のモードで増えること、
//! 使う角度が可動範囲の中に収まること。関節を足す・外す入口から出口までは `joint_power.rs` と `joint_attitude.rs` が持つ。

use crate::common;

use common::{cli_json_any_verdict, demo_copy, demo_copy_without_joint};
use serde_json::Value;
use std::path::Path;

fn analyze(root: &Path, id: &str, extra: &[&str]) -> Value {
    let mut args = vec!["analyze", id];
    args.extend_from_slice(extra);
    cli_json_any_verdict(root, &args)
}

/// 打ち上げの形態では、パドルは機体に畳まれていて、関節は走査の範囲を足すだけ。形態の見出しの解析（打ち上げ適合・準静的荷重・
/// 固有振動数の推定・有限要素の固有振動数）は、関節の有無で同じ出力になる（`θ = 0` が形態の姿勢）。干渉は書かれた姿勢の結果
/// （重なり・辺の接触・最小の隙間）が同じで、関節の可動範囲の走査（`joint_overlaps`・`joint_sweeps`）だけが足される
/// （形態は関節を変えないので、畳んだ姿勢のまま可動範囲を回した結果も出る）。
#[test]
fn the_stowed_launch_configuration_does_not_change_with_the_joint() {
    let (_a, with) = demo_copy();
    let (_b, without) = demo_copy_without_joint();
    for id in [
        "structure.launch_fit",
        "structure.static_load",
        "structure.modal_estimate",
        "structure.modal_fem",
    ] {
        let args = ["--configuration", "STOWED"];
        assert_eq!(
            analyze(&with, id, &args)["output"],
            analyze(&without, id, &args)["output"],
            "{id}"
        );
    }
    let args = ["--configuration", "STOWED"];
    let (a, b) = (
        analyze(&with, "structure.interference", &args),
        analyze(&without, "structure.interference", &args),
    );
    for key in ["overlaps", "edge_contacts", "min_clearance", "pairs_judged"] {
        assert_eq!(a["output"][key], b["output"][key], "interference {key}");
    }
    assert_eq!(a["output"]["joint_sweeps"][0]["id"], "SAP_PY");
    assert!(b["output"].get("joint_sweeps").is_none());
    // 質量特性の見出し（書かれた姿勢）も同じで、関節の走査だけが足される
    let args = ["--configuration", "STOWED"];
    let (a, b) = (
        analyze(&with, "structure.mass_properties", &args),
        analyze(&without, "structure.mass_properties", &args),
    );
    assert_eq!(a["output"]["summary"], b["output"]["summary"]);
    assert_eq!(a["output"]["joint_sweeps"][0]["id"], "SAP_PY");
    assert!(b["output"].get("joint_sweeps").is_none());
}

/// 太陽指向のモード（`NOMINAL`・`SAFE`。+X を太陽に向ける）ではパドルは追尾しないので発電は同じで、ナディア指向のモード
/// （`MISSION`・`DOWNLINK`）では太陽の方へ回って増える（日照中の平均、BOL）。使う角度は可動範囲 ±90° の中。
#[test]
fn the_paddle_follows_the_sun_only_where_the_attitude_does_not() {
    let (_a, with) = demo_copy();
    let (_b, without) = demo_copy_without_joint();
    let (a, b) = (
        analyze(&with, "power.solar_sunlit", &[]),
        analyze(&without, "power.solar_sunlit", &[]),
    );
    let bol = |v: &Value, mode: &str| {
        v["output"]["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == mode)
            .unwrap()["bol"]
            .as_f64()
            .unwrap()
    };
    for mode in ["NOMINAL", "SAFE"] {
        assert_eq!(bol(&a, mode), bol(&b, mode), "{mode}");
    }
    for mode in ["MISSION", "DOWNLINK"] {
        assert!(bol(&a, mode) > bol(&b, mode), "{mode}");
    }
    let generation = analyze(&with, "power.orbit_generation", &[]);
    let angle = &generation["output"]["joint_angles"][0];
    assert_eq!(angle["id"], "SAP_PY");
    let limit = std::f64::consts::FRAC_PI_2;
    assert!(angle["min"].as_f64().unwrap() >= -limit && angle["max"].as_f64().unwrap() <= limit);
    assert!(angle["max"].as_f64().unwrap() > 0.1 && angle["min"].as_f64().unwrap() < -0.1);
}
