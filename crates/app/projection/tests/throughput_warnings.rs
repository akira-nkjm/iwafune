//! `comm.data_throughput` は、発生量を求めた `cdh.data_budget` の警告を捨てずに結果へ出す。

use fune_model::value::Value;
use fune_projection::{Context, project_json};
use std::path::Path;

/// レートの無い状態を割り当てたモードでは、除外の警告が送信量の入力に残り、結果の判定に出る。
#[test]
fn data_throughput_keeps_excluded_rate_warnings() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let mut design = fune_store::load(&root).unwrap().design;
    // カメラの mission_rate から `on` の値を消す（MISSION モードは `on` を時間の半分に割り当てる）
    let item = design.catalog.get_mut("local/cam_ms_5m").unwrap();
    let Value::ByState(cells) = &mut item.attr.get_mut("mission_rate").unwrap().value else {
        panic!("mission_rate is per state");
    };
    cells.remove("on").unwrap();
    let resolved = fune_model::resolve(&design);
    let ctx = Context::new(&design, &resolved, None).unwrap();
    let input = project_json("comm.data_throughput", &ctx).unwrap();
    let keys: Vec<&str> = input["generated_checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].as_str().unwrap())
        .collect();
    assert!(keys.iter().any(|k| k.contains("missing_value")), "{keys:?}");
    let out = sat_analysis::catalog::run_json("comm.data_throughput", input).unwrap();
    assert!(
        out["checks"].as_array().unwrap().iter().any(|c| c["key"]
            .as_str()
            .is_some_and(|k| k.contains("missing_value"))),
        "{out}"
    );
}
