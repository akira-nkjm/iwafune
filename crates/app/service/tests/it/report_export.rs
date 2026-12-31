//! 設計書の表と図の書き出し（`report::export`）。デモの設計から、各項目が解析・バジェットの結果と一致して出ること、
//! 同じ入力なら同じバイト列になること、入力が足りない項目は注記つきで出て全体は失敗しないことを確かめる。
//! 設計データには書き込まない。

use crate::common_report;

use common_report::{data, demo, demo_copy, demo_copy_without_joint, export, file};
use fune_service::dto::{
    BudgetKind, BudgetRequest, ReportItem, ReportLang, ReportRequest, RunAnalysisRequest,
};
use fune_service::{analysis, budget, report};
use serde_json::Value;

fn req(items: &[ReportItem], cases: &[&str]) -> ReportRequest {
    ReportRequest {
        items: items.to_vec(),
        cases: cases.iter().map(|c| (*c).to_owned()).collect(),
        lang: ReportLang::En,
    }
}

fn tables<'a>(d: &'a Value, item: &str) -> Vec<&'a Value> {
    d["tables"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["item"] == item)
        .collect()
}

/// 数値が（JSON の読み戻しの丸めを除いて）等しい。
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1e-300)
}

fn assert_close(a: &Value, b: &Value) {
    let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
    assert!(close(a, b), "{a} != {b}");
}

/// `data.json` の形の概要（表・図の項目・ケース・列の見出し・行数、図の段と系列、値のキー数）。
fn outline(d: &Value) -> String {
    let mut out = format!(
        "schema {} lang {} items {} cases {}\n",
        d["schema"], d["lang"], d["items"], d["cases"]
    );
    for t in d["tables"].as_array().unwrap() {
        let heads: Vec<String> = t["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| match c["unit"].as_str() {
                Some(u) => format!("{} [{u}]", c["header"].as_str().unwrap()),
                None => c["header"].as_str().unwrap().to_owned(),
            })
            .collect();
        out.push_str(&format!(
            "table {} case={} subject={} variant={} rows={} | {}\n  caption: {}\n",
            t["item"].as_str().unwrap(),
            t["case"],
            t["subject"],
            t["variant"],
            t["rows"].as_array().unwrap().len(),
            heads.join(" | "),
            t["caption"].as_str().unwrap()
        ));
    }
    for f in d["figures"].as_array().unwrap() {
        let panels: Vec<String> = f["panels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                format!(
                    "{} ({} series)",
                    p["y_label"].as_str().unwrap(),
                    p["series"].as_array().unwrap().len()
                )
            })
            .collect();
        out.push_str(&format!(
            "figure {} case={} file={} shaded={} x={} panels: {}\n  caption: {}\n",
            f["item"].as_str().unwrap(),
            f["case"],
            f["file"],
            f["shaded"],
            f["x_label"].as_str().unwrap(),
            panels.join("; "),
            f["caption"].as_str().unwrap()
        ));
    }
    let keys: Vec<&str> = d["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["key"].as_str().unwrap())
        .filter(|k| !k.starts_with("part.") && !k.starts_with("kpi."))
        .collect();
    out.push_str(&format!(
        "values: {} (budget keys: {})\n",
        d["values"].as_array().unwrap().len(),
        keys.join(", ")
    ));
    out
}

#[test]
fn default_export_outline_on_the_demo() {
    let r = export(&demo(), &ReportRequest::default());
    assert!(r.unavailable.is_empty(), "{:?}", r.unavailable);
    insta::assert_snapshot!(outline(&data(&r)));
}

/// 関節の無い設計の書き出しに、関節の項目は出ない（`data.json`・モジュール・例のどこにも）。項目を明示してもしなくても同じで、関節の表は出ない。
#[test]
fn a_design_without_joints_exports_as_before() {
    let (_tmp, ws) = demo_copy_without_joint();
    let r = export(&ws, &ReportRequest::default());
    assert!(r.unavailable.is_empty(), "{:?}", r.unavailable);
    let d = data(&r);
    assert!(!d["items"].as_array().unwrap().iter().any(|i| i == "joints"));
    assert!(tables(&d, "joints").is_empty());
    assert!(!file(&r, "iwafune.typ").contains("joint-table"));
    assert!(!file(&r, "example.typ").contains("joint"));
    insta::assert_snapshot!(outline(&d));
    let others: Vec<ReportItem> = ReportItem::ALL
        .into_iter()
        .filter(|i| *i != ReportItem::Joints)
        .collect();
    let explicit = export(&ws, &req(&others, &[]));
    assert_eq!(r.files, explicit.files);
}

/// 関節のあるデモ（既定）は関節の項目を出す。定義の表はケースごと、重心と主慣性モーメントの範囲の表は 1 つ。
/// 値は解析の型付きの出力と一致する（使う角度は `power.orbit_generation`、範囲は `structure.mass_properties`）。
#[test]
fn the_demo_joint_is_exported_with_the_angle_used_and_the_mass_envelope() {
    let ws = demo();
    let r = export(&ws, &ReportRequest::default());
    assert!(r.unavailable.is_empty(), "{:?}", r.unavailable);
    let d = data(&r);
    assert_eq!(d["items"].as_array().unwrap().last().unwrap(), "joints");
    let joints = tables(&d, "joints");
    assert_eq!(joints.len(), 2);
    let def = joints.iter().find(|t| t["variant"] == "joints").unwrap();
    assert_eq!(def["case"], "hot_imaging");
    let row: Vec<&str> = def["rows"][0]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        &row[1..5],
        ["0 1 0", "Sun tracking", "1 0 0", "-90 .. 90 deg"]
    );
    // 使う角度: 電源の解析の `joint_angles`（最小・最大。ケースは同じ既定のケース）
    let run = analysis::run_analysis(
        &ws,
        "power.orbit_generation",
        &RunAnalysisRequest {
            case: Some("hot_imaging".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let output = run.output.unwrap();
    let angle = &output["joint_angles"][0];
    let (min, max) = (
        angle["min"].as_f64().unwrap(),
        angle["max"].as_f64().unwrap(),
    );
    let used = row[5];
    assert!(
        used.starts_with(&format!("{:.1}°", min.to_degrees()))
            && used.ends_with(&format!("{:.1}°", max.to_degrees())),
        "{used} vs {min} .. {max}"
    );
    // 角度の図: 同じ解析の系列 `joint:SAP_PY`。最初の 1 周だけを描き、可動範囲は破線
    let figs = d["figures"].as_array().unwrap();
    let figs: Vec<&Value> = figs.iter().filter(|f| f["item"] == "joints").collect();
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0]["file"], "figs/joints-hot_imaging.svg");
    let line = &figs[0]["panels"][0]["series"][0];
    let numbers = |v: &Value| -> Vec<f64> {
        let list = v.as_array().unwrap().iter();
        list.map(|x| x.as_f64().unwrap()).collect()
    };
    let channels = output["series"]["channels"].as_array().unwrap();
    let channel = channels.iter().find(|c| c["key"] == "joint:SAP_PY");
    let period = output["period"].as_f64().unwrap();
    let first: Vec<f64> = numbers(&output["series"]["t"])
        .into_iter()
        .zip(numbers(&channel.unwrap()["values"]))
        .filter(|(t, _)| *t <= period + 1e-3)
        .map(|(_, a)| a.to_degrees())
        .collect();
    assert_eq!(line["points"], first.len());
    let lowest = first.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = first.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert!(close(line["min"].as_f64().unwrap(), lowest));
    assert!(close(line["max"].as_f64().unwrap(), highest));
    assert!((1..=2).contains(&figs[0]["shaded"].as_u64().unwrap()));
    let svg = file(&r, "figs/joints-hot_imaging.svg");
    assert!(svg.contains("Range (SAP_PY): -90.0° .. 90.0°") && svg.contains("stroke-dasharray"));
    // 質量特性の範囲: 重心 3 成分・主慣性モーメント 3 つ・変化の比
    let mass = joints.iter().find(|t| t["variant"] == "mass").unwrap();
    assert!(mass["case"].is_null());
    assert_eq!(mass["rows"].as_array().unwrap().len(), 1 + 3 + 3 + 1);
    assert!(file(&r, "iwafune.typ").contains("#let joint-mass-table()"));
    assert!(file(&r, "example.typ").contains("#joint-table()"));
    // 同じ入力なら同じバイト列
    assert_eq!(r.files, export(&ws, &ReportRequest::default()).files);
}

/// 関節の無い設計に関節の項目を明示して頼むと、「算出できません」の注記つきで出る（全体は失敗しない）。
#[test]
fn the_joints_item_without_a_joint_is_noted_not_failed() {
    let (_tmp, ws) = demo_copy_without_joint();
    let r = export(&ws, &req(&[ReportItem::Joints], &[]));
    assert!(r.unavailable.iter().all(|u| u.item == ReportItem::Joints));
    // 2 つの表と角度の図
    assert_eq!(r.unavailable.len(), 3);
    let d = data(&r);
    assert!(d["figures"][0]["unavailable"].is_string());
    assert!(
        tables(&d, "joints")
            .iter()
            .all(|t| t["unavailable"].is_string())
    );
}

#[test]
fn files_are_listed_in_a_fixed_order_and_are_byte_stable() {
    let ws = demo();
    let a = export(&ws, &req(&[], &["hot_imaging", "cold_safe"]));
    let b = export(&ws, &req(&[], &["hot_imaging", "cold_safe"]));
    assert_eq!(a.files, b.files, "two exports of the same design differ");
    let paths: Vec<&str> = a.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "data.json",
            "iwafune.typ",
            "example.typ",
            "figs/ground-track-earth.svg",
            "figs/joints-cold_safe.svg",
            "figs/joints-hot_imaging.svg",
            "figs/orbit-earth.svg",
            "figs/power-history-cold_safe.svg",
            "figs/power-history-hot_imaging.svg",
            "figs/thermal-history-cold_safe.svg",
            "figs/thermal-history-hot_imaging.svg",
        ]
    );
    assert!(file(&a, "iwafune.typ").contains("#let mass-table()"));
    assert!(file(&a, "example.typ").contains("#thermal-history(case: \"cold_safe\")"));
    let svg = file(&a, "figs/thermal-history-hot_imaging.svg");
    assert!(svg.starts_with("<svg "), "{}", &svg[..40]);
    assert!(svg.contains("<polyline") && svg.contains("stroke-dasharray"));
    assert!(svg.contains(">Eclipse</text>"));
}

#[test]
fn revision_is_in_the_data_the_notes_and_the_result() {
    let ws = demo();
    let r = export(&ws, &ReportRequest::default());
    let revision = ws.snapshot().unwrap().design.revision.0;
    assert_eq!(r.revision, revision);
    let d = data(&r);
    assert_eq!(d["revision"], revision.as_str());
    for t in d["tables"].as_array().unwrap() {
        let notes = t["notes"].as_array().unwrap();
        assert!(
            notes
                .iter()
                .any(|n| n.as_str().unwrap().contains(&revision)),
            "no revision note in {}",
            t["caption"]
        );
    }
}

#[test]
fn mass_table_agrees_with_the_budget() {
    let ws = demo();
    let r = export(&ws, &req(&[ReportItem::Mass], &[]));
    let d = data(&r);
    let view = budget::budget(&ws, BudgetKind::Mass, &BudgetRequest::default()).unwrap();
    let table = tables(&d, "mass")[0];
    let rows = table["rows"].as_array().unwrap();
    let si = |row: &Value, col: usize| row["cells"][col]["si"].as_f64().unwrap();
    // 合計の行（成長余裕込み）は質量バジェットの合計と同じ
    let total = rows.iter().find(|r| r["style"] == "total").unwrap();
    assert!(close(si(total, 5), view.total.as_ref().unwrap().si));
    // 小計は配分の行の成長余裕込み
    let subtotals: Vec<f64> = rows
        .iter()
        .filter(|r| r["style"] == "subtotal")
        .map(|r| si(r, 5))
        .collect();
    let expected: Vec<f64> = view
        .rows
        .iter()
        .filter(|r| r.current.si > 0.0)
        .map(|r| r.with_growth.si)
        .collect();
    assert_eq!(subtotals.len(), expected.len());
    assert!(subtotals.iter().zip(&expected).all(|(a, b)| close(*a, *b)));
    // 列の見出しは単位つき、表の注記はマージンの扱いを述べる
    assert_eq!(table["columns"][2]["unit"], "g");
    assert!(
        table["notes"][0]
            .as_str()
            .unwrap()
            .contains("growth margin")
    );
    let keys: Vec<&str> = d["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["key"].as_str().unwrap())
        .collect();
    assert!(keys.contains(&"budget.mass.total") && keys.contains(&"budget.mass.margin"));
    let rw = d["values"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["key"] == "part.RW_X.mass")
        .unwrap();
    assert_eq!(rw["text"], "152 g");
}

/// 質量の分からないハーネスは、合計に入っていなければ日英とも注記で名指しする。見込みが補っていれば注記しない。
#[test]
fn mass_table_names_the_harnesses_it_does_not_count() {
    let (_tmp, ws) = demo_copy();
    let notes = |lang| {
        let r = ReportRequest {
            lang,
            ..req(&[ReportItem::Mass], &[])
        };
        tables(&data(&export(&ws, &r)), "mass")[0]["notes"].to_string()
    };
    let apply = |op: Value| {
        let req = fune_service::dto::ApplyRequest {
            ops: vec![serde_json::from_value(op).unwrap()],
            base_revision: None,
            dry_run: false,
        };
        fune_service::edit::apply(&ws, &req).unwrap();
    };
    let named = "H_PCDU_RWX (length)";
    apply(
        serde_json::json!({ "op": "set_harness", "harness": { "id": "H_PCDU_RWX",
        "from": "PCDU.OUT3", "to": "RW_X.PWR", "nets": ["P12V"], "wire": "local/awg24_ptfe", "cores": 2 } }),
    );
    assert!(!notes(ReportLang::En).contains(named));
    apply(
        serde_json::json!({ "op": "set_setting", "path": "budget.policy.harness.allowance",
        "value": { "type": "number", "value": 0.0 } }),
    );
    for lang in [ReportLang::En, ReportLang::Ja] {
        assert!(notes(lang).contains(named), "{}", notes(lang));
    }
}

#[test]
fn mode_power_table_agrees_with_mode_load() {
    let ws = demo();
    let r = export(&ws, &req(&[ReportItem::ModePower], &[]));
    let d = data(&r);
    let table = tables(&d, "mode-power")[0];
    let run =
        analysis::run_analysis(&ws, "power.mode_load", &RunAnalysisRequest::default()).unwrap();
    let modes = run.output.unwrap()["modes"].as_array().unwrap().clone();
    assert_eq!(table["columns"].as_array().unwrap().len(), modes.len() + 1);
    let rows = table["rows"].as_array().unwrap();
    let with = rows
        .iter()
        .find(|r| r["cells"][0]["text"] == "Total (with growth margin)")
        .unwrap();
    let without = rows
        .iter()
        .find(|r| r["cells"][0]["text"] == "Total (without margin)")
        .unwrap();
    for (i, m) in modes.iter().enumerate() {
        assert_close(&with["cells"][i + 1]["si"], &m["total_with_growth"]);
        assert_close(&without["cells"][i + 1]["si"], &m["total"]);
    }
    // 機器の行は状態を添える
    let heater = rows
        .iter()
        .find(|r| {
            r["cells"][0]["text"]
                .as_str()
                .is_some_and(|t| t.contains("(HTR_BAT)"))
        })
        .unwrap();
    assert_eq!(heater["cells"][1]["detail"], "Off 80.0 %, On 20.0 %");
}

#[test]
fn link_budget_has_an_input_and_a_result_table_per_link() {
    let ws = demo();
    let r = export(&ws, &req(&[ReportItem::LinkBudget], &[]));
    let d = data(&r);
    let all = tables(&d, "link-budget");
    assert_eq!(all.len(), 6);
    let run =
        analysis::run_analysis(&ws, "comm.link_budget", &RunAnalysisRequest::default()).unwrap();
    let links = run.output.unwrap()["links"].as_array().unwrap().clone();
    for l in &links {
        let subject = format!(
            "{}@{}",
            l["name"].as_str().unwrap(),
            l["station"].as_str().unwrap()
        );
        let result = all
            .iter()
            .find(|t| t["subject"] == subject.as_str() && t["variant"] == "result")
            .unwrap();
        let margin = result["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["cells"][0]["text"] == "Link margin")
            .unwrap();
        assert_close(&margin["cells"][1]["si"], &l["margin_db"]);
        assert!(
            result["caption"]
                .as_str()
                .unwrap()
                .contains(l["name"].as_str().unwrap())
        );
        assert!(
            all.iter()
                .any(|t| t["subject"] == subject.as_str() && t["variant"] == "input")
        );
    }
    let first = all[0]["caption"].as_str().unwrap();
    assert!(first.starts_with("Link budget inputs: "), "{first}");
    assert!(
        all.iter()
            .any(|t| t["caption"].as_str().unwrap().contains("S band"))
    );
    assert!(
        all.iter()
            .any(|t| t["caption"].as_str().unwrap().contains("UHF band"))
    );
}

#[test]
fn thermal_result_agrees_with_the_analysis_per_case() {
    let ws = demo();
    let r = export(
        &ws,
        &req(&[ReportItem::ThermalResult], &["hot_imaging", "cold_safe"]),
    );
    let d = data(&r);
    for case in ["hot_imaging", "cold_safe"] {
        let table = tables(&d, "thermal-result")
            .into_iter()
            .find(|t| t["case"] == case)
            .unwrap();
        let run = analysis::run_analysis(
            &ws,
            "thermal.steady",
            &RunAnalysisRequest {
                case: Some(case.to_owned()),
                ..Default::default()
            },
        )
        .unwrap();
        let envelope = run.output.unwrap()["envelope"].as_array().unwrap().clone();
        let rows = table["rows"].as_array().unwrap();
        assert_eq!(rows.len(), envelope.len());
        let cols = table["columns"].as_array().unwrap().len();
        for (row, e) in rows.iter().zip(&envelope) {
            assert_eq!(row["cells"][0]["text"], e["node"]);
            assert_close(&row["cells"][cols - 4]["si"], &e["min"]);
            assert_close(&row["cells"][cols - 3]["si"], &e["max"]);
        }
        assert!(table["columns"][1]["unit"] == "°C");
    }
}

#[test]
fn figures_carry_the_case_eclipse_shading_and_limits() {
    let r = export(
        &demo(),
        &req(
            &[ReportItem::ThermalHistory, ReportItem::PowerHistory],
            &["eclipse_worst"],
        ),
    );
    let d = data(&r);
    let figs = d["figures"].as_array().unwrap();
    assert_eq!(figs.len(), 2);
    let thermal = figs
        .iter()
        .find(|f| f["item"] == "thermal-history")
        .unwrap();
    assert_eq!(thermal["case"], "eclipse_worst");
    assert!(thermal["shaded"].as_u64().unwrap() >= 4, "eclipse bands");
    assert_eq!(thermal["panels"][0]["series"].as_array().unwrap().len(), 14);
    let power = figs.iter().find(|f| f["item"] == "power-history").unwrap();
    assert_eq!(
        power["panels"].as_array().unwrap().len(),
        2,
        "power and state of charge"
    );
}

#[test]
fn japanese_headings_use_the_label_table() {
    let r = export(
        &demo(),
        &ReportRequest {
            lang: ReportLang::Ja,
            ..req(&[ReportItem::Mass], &[])
        },
    );
    let d = data(&r);
    assert_eq!(d["lang"], "ja");
    assert_eq!(tables(&d, "mass")[0]["caption"], "質量バジェット");
}

#[test]
fn missing_inputs_give_a_marked_item_and_not_a_failure() {
    let (tmp, ws) = demo_copy();
    std::fs::remove_dir_all(tmp.path().join("demo-6u/conditions/ground")).unwrap();
    let r = export(&ws, &req(&[ReportItem::Mass, ReportItem::LinkBudget], &[]));
    assert_eq!(r.unavailable.len(), 1);
    assert_eq!(r.unavailable[0].item, ReportItem::LinkBudget);
    let d = data(&r);
    let link = tables(&d, "link-budget")[0];
    assert!(
        link["unavailable"]
            .as_str()
            .unwrap()
            .starts_with("Not available: ")
    );
    assert!(tables(&d, "mass")[0]["unavailable"].is_null());
}

#[test]
fn unknown_case_and_item_are_input_errors() {
    let err = report::export(&demo(), &req(&[], &["no_such_case"])).unwrap_err();
    assert_eq!(err.kind(), fune_service::ErrorKind::NotFound);
    assert!(report::parse_item("mass").is_ok());
    let err = report::parse_item("pdf").unwrap_err();
    assert_eq!(err.kind(), fune_service::ErrorKind::InvalidInput);
    assert!(report::parse_lang("fr").is_err());
}

#[test]
fn export_does_not_touch_the_design() {
    let (tmp, ws) = demo_copy();
    let before = ws.snapshot().unwrap().design.revision;
    export(&ws, &ReportRequest::default());
    assert_eq!(ws.snapshot().unwrap().design.revision, before);
    assert!(!tmp.path().join("demo-6u/exports").exists());
    assert!(!tmp.path().join("demo-6u/.fune").exists());
}

/// 回線の結果表の「要求余裕」は、その回線 × 局に要求があればその値（判定に使う値）で、無ければ解析全体の値。
#[test]
fn link_required_margin_row_shows_the_per_link_requirement() {
    let (tmp, ws) = demo_copy();
    let path = tmp.path().join("demo-6u/requirements/R_LINK_S.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("value = 3.0"));
    std::fs::write(&path, text.replace("value = 3.0", "value = 7.0")).unwrap();
    let r = export(&ws, &req(&[ReportItem::LinkBudget], &[]));
    let d = data(&r);
    let required = |subject: &str| {
        let t = tables(&d, "link-budget")
            .into_iter()
            .find(|t| t["subject"] == subject && t["variant"] == "result")
            .unwrap();
        let row = t["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["cells"][0]["text"] == "Required margin")
            .unwrap();
        row["cells"][1]["si"].as_f64().unwrap()
    };
    assert_eq!(required("s_down@TOKYO_GS"), 7.0);
    assert_eq!(required("uhf_down@TOKYO_GS"), 3.0);
}

/// 表示名が空のとき、見出しは ID だけになる（前に空白のついた ` (ID)` や空の列見出しにならない）。
#[test]
fn empty_display_names_give_the_id_alone_in_headings() {
    let (tmp, ws) = demo_copy();
    let root = tmp.path().join("demo-6u");
    let edit = |rel: &str, from: &str, to: &str| {
        let path = root.join(rel);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{rel}");
        std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
    };
    edit(
        "modes/NOMINAL.toml",
        "label        = \"Nominal\"",
        "label        = \"\"",
    );
    edit(
        "cases/hot_imaging.toml",
        "label        = \"Hot (imaging)\"",
        "label        = \"  \"",
    );
    let gps = root.join("parts/aocs/GPS.toml");
    let text = std::fs::read_to_string(&gps).unwrap();
    std::fs::write(&gps, format!("label = \"\"\n{text}")).unwrap();

    let r = export(
        &ws,
        &req(
            &[
                ReportItem::Mass,
                ReportItem::ModePower,
                ReportItem::ThermalResult,
            ],
            &["hot_imaging"],
        ),
    );
    let d = data(&r);
    let power = tables(&d, "mode-power")[0];
    let heads: Vec<&str> = power["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["header"].as_str().unwrap())
        .collect();
    assert_eq!(heads[1], "NOMINAL");
    assert!(heads.iter().all(|h| !h.is_empty()));
    for item in ["mode-power", "mass"] {
        let rows: Vec<&str> = tables(&d, item)[0]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["cells"][0]["text"].as_str().unwrap())
            .collect();
        assert!(rows.contains(&"GPS"), "{item}: {rows:?}");
        assert!(rows.iter().all(|t| !t.starts_with(' ')), "{item}: {rows:?}");
    }
    let thermal = tables(&d, "thermal-result")[0];
    assert_eq!(thermal["caption"], "Thermal analysis results (hot_imaging)");
}

/// 回線の結果の表で、PFD の値と限度の単位は dBW/m²（基準帯域あたり）、余裕は dB。
#[test]
fn link_result_gives_the_pfd_unit_not_plain_db() {
    let d = data(&export(&demo(), &req(&[ReportItem::LinkBudget], &[])));
    let mut seen = 0;
    for t in tables(&d, "link-budget")
        .iter()
        .filter(|t| t["variant"] == "result")
    {
        for row in t["rows"].as_array().unwrap() {
            let unit = row["cells"][2]["text"].as_str().unwrap();
            match row["cells"][0]["text"].as_str().unwrap() {
                "Power flux density at the ground (PFD)" | "PFD limit" => {
                    assert_eq!(unit, "dBW/m² (per reference bandwidth)");
                    seen += 1;
                }
                "PFD margin" => assert_eq!(unit, "dB"),
                _ => {}
            }
        }
    }
    assert!(seen > 0, "the demo has a downlink with a PFD limit");
}

/// 角度を省いた固定の関節の「向ける方向か固定角」の欄は、モデルの解決が持つ既定値（0）から作り、表の他の角度と同じ書式で出す。
#[test]
fn a_fixed_joint_without_an_angle_shows_the_model_default() {
    let (_tmp, ws) = demo_copy();
    let op = serde_json::json!({ "op": "set_joint", "part": "SAP_PY", "joint": {
        "axis": { "x": 0.0, "y": 1.0, "z": 0.0 }, "law": "fixed" } });
    let req = fune_service::dto::ApplyRequest {
        ops: vec![serde_json::from_value(op).unwrap()],
        base_revision: None,
        dry_run: false,
    };
    fune_service::edit::apply(&ws, &req).expect("make the joint fixed");
    let d = data(&export(&ws, &req_joints()));
    let def = tables(&d, "joints")
        .into_iter()
        .find(|t| t["variant"] == "joints")
        .unwrap();
    let cells = &def["rows"][0]["cells"];
    assert_eq!(cells[2]["text"], "Fixed");
    assert_eq!(cells[3]["text"], "0°");
}

/// 電源の解析が使わない関節（太陽電池を動かさず、影も数えない）だけの設計では、角度の図は理由つきの「算出できません」になり、表は出る。
#[test]
fn a_joint_the_power_analysis_does_not_use_has_no_angle_figure() {
    let (tmp, ws) = demo_copy_without_joint();
    let power = tmp.path().join("demo-6u/analysis/power.toml");
    let text = std::fs::read_to_string(&power).unwrap();
    std::fs::write(&power, format!("shadowing = false\n{text}")).unwrap();
    let op = serde_json::json!({ "op": "set_joint", "part": "RW_X", "joint": {
        "axis": { "x": 0.0, "y": 1.0, "z": 0.0 }, "law": "fixed" } });
    let req = fune_service::dto::ApplyRequest {
        ops: vec![serde_json::from_value(op).unwrap()],
        base_revision: None,
        dry_run: false,
    };
    fune_service::edit::apply(&ws, &req).expect("add a joint to a wheel");
    let d = data(&export(&ws, &req_joints()));
    let figure = &d["figures"][0];
    let reason = figure["unavailable"].as_str().unwrap();
    assert!(
        reason.contains("the power analysis uses no joint"),
        "{reason}"
    );
    assert!(figure["file"].is_null());
    let def = tables(&d, "joints")
        .into_iter()
        .find(|t| t["variant"] == "joints")
        .unwrap();
    assert_eq!(def["rows"].as_array().unwrap().len(), 1);
}

/// 繰り返さない軌道では計算した期間の全体を描き、注記も「1 周」と言わない。繰り返す軌道の注記は最初の 1 周。
#[test]
fn the_joint_angle_figure_covers_the_whole_span_of_an_orbit_that_does_not_repeat() {
    let (tmp, ws) = demo_copy();
    let note = |ws: &_| {
        let d = data(&export(ws, &req(&[ReportItem::Joints], &["hot_imaging"])));
        let figure = d["figures"][0].clone();
        assert!(figure["unavailable"].is_null(), "{figure}");
        (figure["notes"][0].as_str().unwrap().to_owned(), figure)
    };
    assert!(note(&ws).0.contains("the first computed orbit"));
    let root = tmp.path().join("demo-6u");
    let state = r#"source   = "state"
epoch    = "2027-04-01T00:00:00Z"
central  = "earth"
position = { x = 6928.0, y = 0.0, z = 0.0, unit = "km" }
velocity = { x = 0.0, y = 0.0, z = 7.585, unit = "km/s" }
span     = { value = 5.0, unit = "h" }
"#;
    std::fs::write(root.join("conditions/orbit.toml"), state).unwrap();
    // β とフェーズを外し、ケースが設計の軌道をそのまま使うようにする
    let case = root.join("cases/hot_imaging.toml");
    let text = std::fs::read_to_string(&case).unwrap();
    let kept = text
        .lines()
        .filter(|l| !l.starts_with("beta") && !l.starts_with("phase"));
    std::fs::write(&case, kept.collect::<Vec<_>>().join("\n")).unwrap();
    let ws = fune_service::workspace::Workspace::open(&root).unwrap();
    let (text, figure) = note(&ws);
    assert!(text.contains("whole computed span") && !text.contains("first"));
    let request = RunAnalysisRequest {
        case: Some("hot_imaging".into()),
        ..Default::default()
    };
    let run = analysis::run_analysis(&ws, "power.orbit_generation", &request).unwrap();
    let t = run.output.unwrap()["series"]["t"].clone();
    let t = t.as_array().unwrap();
    assert!((t.last().unwrap().as_f64().unwrap() - 5.0 * 3600.0).abs() < 1.0);
    assert_eq!(figure["panels"][0]["series"][0]["points"], t.len());
}

fn req_joints() -> ReportRequest {
    req(&[ReportItem::Joints], &[])
}
