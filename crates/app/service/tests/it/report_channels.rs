//! 電源のチャンネルの割り当て表（`power-channels`）。つながりは設計から、消費電力は `power.mode_load` と一致すること。

use crate::common_report;

use common_report::{data, demo, demo_copy, export, file};
use fune_service::dto::{ApplyRequest, ReportItem, ReportRequest, RunAnalysisRequest};
use fune_service::{Workspace, analysis, edit};
use serde_json::{Value, json};

fn req() -> ReportRequest {
    ReportRequest {
        items: vec![ReportItem::PowerChannels],
        ..ReportRequest::default()
    }
}

fn apply(ws: &Workspace, ops: Value) {
    let req = ApplyRequest {
        ops: serde_json::from_value(ops).unwrap(),
        base_revision: None,
        dry_run: false,
    };
    edit::apply(ws, &req).expect("apply");
}

fn table<'a>(d: &'a Value, unit: &str) -> &'a Value {
    d["tables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["item"] == "power-channels" && t["subject"] == unit)
        .unwrap_or_else(|| panic!("no table of {unit}"))
}

/// 行の文字（電圧と接続先は添え書きも）。
fn row<'a>(t: &'a Value, channel: &str) -> &'a Vec<Value> {
    t["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["cells"].as_array().unwrap())
        .find(|c| c[0]["text"] == channel)
        .unwrap_or_else(|| panic!("no channel {channel}"))
}

fn channels(t: &Value) -> Vec<&str> {
    t["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["cells"][0]["text"].as_str().unwrap())
        .collect()
}

fn notes(t: &Value) -> String {
    t["notes"].to_string()
}

#[test]
fn demo_channels_agree_with_the_mode_loads() {
    let ws = demo();
    let d = data(&export(&ws, &req()));
    let t = table(&d, "PCDU");
    // 電池と太陽電池の入力はチャンネルではない
    assert_eq!(channels(t), ["OUT1", "OUT2", "OUT3"]);
    let out3 = row(t, "OUT3");
    assert_eq!(out3[1]["si"], 12.0);
    assert_eq!(out3[1]["detail"], "regulated");
    assert_eq!(
        out3[2]["text"],
        "Reaction wheel, 10 mN·m·s class (RW_X, RW_Y, RW_Z)\nS-band transmitter, 2 Mbps (patch antenna included) (STX)"
    );
    // ノミナル: 接続先の平均の合計が最大のモード（デモに蝕の上書きは無い）
    let run =
        analysis::run_analysis(&ws, "power.mode_load", &RunAnalysisRequest::default()).unwrap();
    let expected = run.output.unwrap()["modes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            m["parts"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| ["RW_X", "RW_Y", "RW_Z", "STX"].contains(&p["part"].as_str().unwrap()))
                .map(|p| p["mean"].as_f64().unwrap())
                .sum::<f64>()
        })
        .fold(0.0, f64::max);
    let nominal = out3[3]["si"].as_f64().unwrap();
    assert!((nominal - expected).abs() < 1e-9, "{nominal} != {expected}");
    assert!(out3[4]["si"].as_f64().unwrap() >= nominal);
}

#[test]
fn free_unregulated_and_downstream_channels_are_shown() {
    let (_tmp, ws) = demo_copy();
    let q = |value: f64, unit: &str| json!({ "value": value, "unit": unit });
    apply(
        &ws,
        json!([
            { "op": "create_net", "net": { "id": "PBAT_SW", "kind": "power", "source": "PCDU.OUT10",
              "rail": q(7.4, "V"), "regulated": false, "note": "Heaters only" } },
            { "op": "set_port", "part": "HTR_BAT", "port": "PWR", "net": "PBAT_SW" },
            { "op": "create_net", "net": { "id": "P5V_SUB", "kind": "power", "source": "UHF_TRX.OUT" } },
            { "op": "set_port", "part": "STX", "port": "AUX", "net": "P5V_SUB" },
            { "op": "create_net", "net": { "id": "P9V", "kind": "power", "rail": q(9.0, "V") } },
            { "op": "set_port", "part": "PCDU", "port": "OUT8", "net": "P9V" }
        ]),
    );
    // 空きのポート: カタログ品の雛形にだけあるもの（OUT4）と、部品にネット無しで書いたもの（OUT5）。データのポートは数えない
    let path = ws.root().join("parts/power/PCDU.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}\n[ports.OUT5]\n")).unwrap();
    let catalog = ws.root().join("catalog/pcdu_6u.toml");
    let text = std::fs::read_to_string(&catalog).unwrap();
    std::fs::write(
        &catalog,
        format!("{text}\n[ports]\nOUT4 = \"power\"\nOUT5 = \"power\"\nTM = \"data\"\n"),
    )
    .unwrap();

    let r = export(&ws, &req());
    let d = data(&r);
    let t = table(&d, "PCDU");
    assert_eq!(
        channels(t),
        ["OUT1", "OUT2", "OUT3", "OUT4", "OUT5", "OUT10"]
    );
    assert_eq!(row(t, "OUT4")[2]["text"], "(free)");
    assert_eq!(row(t, "OUT4")[3]["text"], "");
    let out10 = row(t, "OUT10");
    assert_eq!(out10[1]["detail"], "unregulated");
    assert_eq!(out10[5]["text"], "Heaters only");
    // 2 段の給電: UHF_TRX の先の STX も OUT2 に数え、OUT3 と両方に入ることを注記する
    assert_eq!(row(t, "OUT2")[2]["detail"], "Downstream: STX");
    assert!(
        notes(t).contains("counted in full on each: STX"),
        "{}",
        notes(t)
    );
    assert!(notes(t).contains("no source: PCDU.OUT8"), "{}", notes(t));
    // STX は UHF_TRX と、その上流ではない OUT3 の両方から給電されるので、UHF_TRX の表でも注記する
    let sub = table(&d, "UHF_TRX");
    assert!(
        notes(sub).contains("counted in full on each: STX"),
        "{}",
        notes(sub)
    );
    // 別のネットへ給電する部品も 1 つの表になる
    assert_eq!(channels(table(&d, "UHF_TRX")), ["OUT"]);
    assert!(file(&r, "example.typ").contains("#power-channels()"));
}

/// 分配器が並ぶときの共有の注記は両方の表に出し、縦につながるだけのときは出さない。
#[test]
fn a_part_fed_by_two_units_is_noted_in_both_tables() {
    let (_tmp, ws) = demo_copy();
    apply(
        &ws,
        json!([
            // 独立した 2 つの給電元（PCDU の OUT3 と、どこからも給電されない PANEL_PX）→ RW_X
            { "op": "create_net", "net": { "id": "PX", "kind": "power", "source": "PANEL_PX.OUT" } },
            { "op": "set_port", "part": "RW_X", "port": "AUX", "net": "PX" },
            // 縦のつながりだけ: PCDU.OUT2 → UHF_TRX.OUT → HTR_CAM
            { "op": "create_net", "net": { "id": "P5V_SUB", "kind": "power", "source": "UHF_TRX.OUT" } },
            { "op": "set_port", "part": "HTR_CAM", "port": "PWR", "net": "P5V_SUB" }
        ]),
    );
    let d = data(&export(&ws, &req()));
    for unit in ["PCDU", "PANEL_PX"] {
        let n = notes(table(&d, unit));
        assert!(n.contains("counted in full on each: RW_X."), "{unit}: {n}");
    }
    assert_eq!(
        row(table(&d, "PCDU"), "OUT2")[2]["detail"],
        "Downstream: HTR_CAM"
    );
    let n = notes(table(&d, "UHF_TRX"));
    assert!(!n.contains("counted in full"), "{n}");

    // 縦につながる分配器の、上流（PCDU.OUT2）と下流（UHF_TRX.OUT）の両方に直接つながる部品は注記する
    apply(
        &ws,
        json!([{ "op": "set_port", "part": "HTR_CAM", "port": "AUX", "net": "P5V" }]),
    );
    let d = data(&export(&ws, &req()));
    let n = notes(table(&d, "PCDU"));
    assert!(n.contains("on each: HTR_CAM, RW_X."), "{n}");
    let n = notes(table(&d, "UHF_TRX"));
    assert!(n.contains("on each: HTR_CAM."), "{n}");
}

#[test]
fn the_assignment_is_kept_when_the_power_cannot_be_counted() {
    let (_tmp, ws) = demo_copy();
    std::fs::remove_dir_all(ws.root().join("modes")).unwrap();
    let r = export(&ws, &req());
    assert_eq!(r.unavailable.len(), 1);
    let d = data(&r);
    let t = table(&d, "PCDU");
    assert_eq!(row(t, "OUT3")[3]["text"], "-");
    assert!(row(t, "OUT3")[2]["text"].as_str().unwrap().contains("RW_X"));
    assert!(notes(t).contains("The power is not available"));
}
