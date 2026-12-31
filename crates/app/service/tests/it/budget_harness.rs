//! 質量バジェットのハーネス（#968）: 記録から数えた質量と暫定見積もりの大きいほうを、乾燥と推薬込みの合計に一度だけ足す。
use fune_service::dto::{BudgetKind, BudgetPropellant, BudgetRequest, BudgetView};
use fune_service::{Workspace, budget};
use sat_analysis::spec::Verdict;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

use crate::common_report::copy_dir;

/// デモの部品の質量（成長余裕前と後）[kg]
const PARTS: f64 = 5.548;
const PARTS_WITH_GROWTH: f64 = 6.2349;
/// デモの記録の質量 [kg]: 0.35 m × 3.2 g/m × 2 芯 + 0.28 m × 3.2 g/m × 8 芯
const RECORDED: f64 = (0.35 * 2.0 + 0.28 * 8.0) * 3.2e-3;

fn demo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u")
}

fn demo() -> Workspace {
    Workspace::open(demo_root()).expect("demo")
}

fn mass(edit: Value) -> BudgetView {
    let req = BudgetRequest {
        case: None,
        ops: serde_json::from_value(edit).unwrap(),
    };
    budget::budget(&demo(), BudgetKind::Mass, &req).unwrap()
}

fn allowance(fraction: f64) -> Value {
    json!({ "op": "set_setting", "path": "budget.policy.harness.allowance",
            "value": { "type": "number", "value": fraction } })
}

fn harness(length: Value, wire: Value, cores: u32) -> Value {
    json!({ "op": "set_harness", "harness": { "id": "H_PCDU_RWX", "from": "PCDU.OUT3", "to": "RW_X.PWR",
            "nets": ["P12V"], "wire": wire, "cores": cores, "length": length } })
}

fn metres(value: f64) -> Value {
    json!({ "value": value, "unit": "m" })
}

fn assert_dry(v: &BudgetView, harness: f64) {
    let total = v.total.as_ref().unwrap().si;
    assert!(
        (total - PARTS_WITH_GROWTH - harness).abs() < 1e-9,
        "{total} {harness}"
    );
    let Some(BudgetPropellant::Counted { wet, loaded, .. }) = &v.propellant else {
        panic!("{:?}", v.propellant);
    };
    assert!((wet.total.si - total - loaded.si).abs() < 1e-9);
}

/// 記録が無くても、一部だけでも、見込みのほうが大きければ見込みを使う（1 本書いただけで合計が減らない）。
#[test]
fn a_few_records_do_not_remove_the_allowance() {
    let none = json!([
        { "op": "remove_harness", "id": "H_OBC_CAM" },
        { "op": "remove_harness", "id": "H_PCDU_RWX" },
    ]);
    let one = json!([{ "op": "remove_harness", "id": "H_OBC_CAM" }]);
    for (edit, recorded) in [
        (none, None),
        (one, Some(0.35 * 2.0 * 3.2e-3)),
        (json!([]), Some(RECORDED)),
    ] {
        let v = mass(edit);
        assert_dry(&v, PARTS * 0.05);
        assert!((v.harness_allowance.as_ref().unwrap().si - PARTS * 0.05).abs() < 1e-12);
        assert!(v.recorded_harness().is_none());
        assert_eq!(v.harness_records.is_some(), recorded.is_some());
        if let (Some(r), Some(kg)) = (&v.harness_records, recorded) {
            assert!((r.mass.si - kg).abs() < 1e-12, "{}", r.mass.si);
            assert!(!r.used && r.uncounted.is_empty());
        }
    }
}

/// 記録の質量のほうが大きければ、見込みの代わりに記録を使う。
#[test]
fn larger_records_replace_the_allowance() {
    let v = mass(json!([allowance(0.0)]));
    assert_dry(&v, RECORDED);
    assert!(v.harness_allowance.is_none());
    assert!((v.recorded_harness().unwrap().si - RECORDED).abs() < 1e-12);

    // 100 m × 3.2 g/m × 2 芯 = 0.64 kg は、見込み 0.2774 kg より大きい
    let long = mass(json!([harness(
        metres(100.0),
        json!("local/awg24_ptfe"),
        2
    )]));
    assert_dry(&long, 0.64 + 0.28 * 8.0 * 3.2e-3);
    assert!(long.harness_allowance.is_none());
}

/// 値の書かれていない線は 0 とみなさず、何が要るかと一緒に並べる。見込みを使わないときは要求を確かめられたことにしない。
#[test]
fn records_without_values_are_listed() {
    for (edit, needs) in [
        (
            harness(Value::Null, json!("local/awg24_ptfe"), 2),
            vec!["length"],
        ),
        (harness(metres(0.35), Value::Null, 2), vec!["wire"]),
        (harness(Value::Null, Value::Null, 2), vec!["length", "wire"]),
    ] {
        let v = mass(json!([edit]));
        let r = v.harness_records.as_ref().unwrap();
        assert_eq!(r.uncounted.len(), 1);
        assert_eq!(r.uncounted[0].harness, "H_PCDU_RWX");
        assert_eq!(r.uncounted[0].needs, needs);
        assert!(v.harness_gap().is_empty());
        assert_dry(&v, PARTS * 0.05);

        let v = mass(json!([edit, allowance(0.0)]));
        assert_eq!(v.harness_gap().len(), 1);
        assert_dry(&v, 0.28 * 8.0 * 3.2e-3);
    }
}

/// 書かれているのに使えない値は、足りない入力として合計を出さない。
#[test]
fn unusable_values_are_missing_inputs() {
    for (edit, path) in [
        (
            harness(metres(-1.0), json!("local/awg24_ptfe"), 2),
            "harness.H_PCDU_RWX.length",
        ),
        (
            harness(metres(0.35), json!("local/awg24_ptfe"), 0),
            "harness.H_PCDU_RWX.cores",
        ),
    ] {
        let v = mass(json!([edit]));
        let paths: Vec<&str> = v.missing.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(paths, [path]);
        assert!(v.total.is_none());
    }
}

/// 部品の質量が使えず合計が出ないときも、記録の内訳と足りない値は知らせる（合計に使ったことにはしない）。
#[test]
fn records_are_listed_without_a_total() {
    let tmp = tempfile::tempdir().unwrap();
    copy_dir(&demo_root(), tmp.path());
    let path = tmp.path().join("parts/propulsion/EPT.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let from = "[attr.mass]\nvalue       = 0.4";
    assert!(text.contains(from));
    let to = "[attr.mass]\nvalue       = \"unknown\"";
    std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
    let ws = Workspace::open(tmp.path()).unwrap();
    let ops = json!([
        harness(Value::Null, json!("local/awg24_ptfe"), 2),
        allowance(0.0)
    ]);
    let req = BudgetRequest {
        case: None,
        ops: serde_json::from_value(ops).unwrap(),
    };
    let v = budget::budget(&ws, BudgetKind::Mass, &req).unwrap();
    assert!(v.total.is_none() && !v.missing.is_empty());
    let r = v.harness_records.unwrap();
    assert!(!r.used && (r.mass.si - 0.28 * 8.0 * 3.2e-3).abs() < 1e-12);
    assert_eq!(r.uncounted[0].harness, "H_PCDU_RWX");
    assert_eq!(r.uncounted[0].needs, ["length"]);
}

/// 読めない記録・線材・線密度があるときも合計を出さない。値を消しただけなら、数えられない線として並べる。
#[test]
fn unreadable_files_are_missing_inputs() {
    let judge = |file: &str, from: &str, to: &str| {
        let tmp = tempfile::tempdir().unwrap();
        copy_dir(&demo_root(), tmp.path());
        let path = tmp.path().join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{file}: {from}");
        std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
        let ws = Workspace::open(tmp.path()).unwrap();
        budget::budget(&ws, BudgetKind::Mass, &BudgetRequest::default()).unwrap()
    };
    let wire = "catalog/awg24_ptfe.toml";
    let density = "{ value = 3.2, unit = \"g/m\" }";
    for (file, from, to, path) in [
        (
            "harness/H_PCDU_RWX.toml",
            "cores",
            "some_future_key",
            "harness.H_PCDU_RWX",
        ),
        (
            "harness/H_PCDU_RWX.toml",
            "\"m\"",
            "\"kg\"",
            "harness.H_PCDU_RWX.length",
        ),
        (
            wire,
            "kind ",
            "some_future_key = 1\nkind ",
            "local/awg24_ptfe",
        ),
        (
            wire,
            density,
            "{ value = 3.2, unit = \"g\" }",
            "harness.H_PCDU_RWX.wire",
        ),
        (wire, density, "{ size = 1 }", "harness.H_PCDU_RWX.wire"),
    ] {
        let v = judge(file, from, to);
        assert!(
            v.missing.iter().any(|m| m.path == path),
            "{path}: {:?}",
            v.missing
        );
        assert!(v.total.is_none(), "{path}");
        assert!(v.harness_records.is_none_or(|r| r.uncounted.is_empty()));
    }
    let v = judge(wire, "linear_density ", "# linear_density ");
    let r = v.harness_records.unwrap();
    assert!(r.uncounted.iter().all(|h| h.needs == ["linear_density"]) && r.uncounted.len() == 2);
}

/// 質量の要求は、見込みにも入っていない線があれば検証済みにしない。
#[test]
fn a_requirement_is_not_verified_with_an_unknown_harness() {
    let judge = |edit: Value| {
        let tmp = tempfile::tempdir().unwrap();
        copy_dir(&demo_root(), tmp.path());
        let ws = Workspace::open(tmp.path()).unwrap();
        let ops = serde_json::from_value(edit).unwrap();
        let req = fune_service::dto::ApplyRequest {
            ops,
            base_revision: None,
            dry_run: false,
        };
        fune_service::edit::apply(&ws, &req).unwrap();
        let report = fune_service::requirements::compliance(&ws).unwrap();
        let row = report
            .rows
            .iter()
            .find(|r| r.id == "R_MASS")
            .unwrap()
            .clone();
        (row.verdict, row.cases[0].detail.clone().unwrap_or_default())
    };
    let unknown = harness(Value::Null, json!("local/awg24_ptfe"), 2);
    assert_eq!(judge(json!([unknown])).0, Some(Verdict::Ok));
    let (verdict, detail) = judge(json!([unknown, allowance(0.0)]));
    assert_eq!(verdict, None);
    assert!(
        detail.contains("harness H_PCDU_RWX (needs length)"),
        "{detail}"
    );
}
