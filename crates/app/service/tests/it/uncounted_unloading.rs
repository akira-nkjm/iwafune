//! RCS のスラスタがタンクを名指しているのにアンロードの推薬を計算できないとき、質量を使う結果（質量のバジェット・要求の適合・打ち上げ適合・
//! 準静的荷重・有限要素・軌道維持）が、その推薬の無い軽い質量のまま適合と言わないこと。
//! デモの写しに 6 本の RCS とそのタンクを足し、姿勢則の数だけで、計算できる設計（1 つ）とできない設計（フェーズに複数）を作る。
use fune_service::dto::{
    BudgetKind, BudgetPropellant, BudgetRequest, BudgetView, NotVerifiedReason, RunAnalysisRequest,
    Verdict,
};
use fune_service::{Workspace, analysis, budget, requirements};
use serde_json::{Value, json};
use std::path::Path;

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// ±x・±y・±z まわりのトルクを出す 6 本（推力 10 mN、Isp 60 s、質量 50 g）と、その 5 L のタンク（200 g、300 kg/m³）。
fn write_rcs(root: &Path) {
    let dir = root.join("parts/propulsion");
    let thrusters = [
        ("ZP", 40.0, 0.0, "x = 0.0, y = 1.0, z = 0.0"),
        ("ZM", -40.0, 0.0, "x = 0.0, y = 1.0, z = 0.0"),
        ("XP", 0.0, 40.0, "x = 0.0, y = 0.0, z = 1.0"),
        ("XM", 0.0, -40.0, "x = 0.0, y = 0.0, z = 1.0"),
        ("YP", 40.0, 0.0, "x = 0.0, y = 0.0, z = 1.0"),
        ("YM", -40.0, 0.0, "x = 0.0, y = 0.0, z = 1.0"),
    ];
    for (id, x, y, direction) in thrusters {
        let text = format!(
            "kind = \"thruster\"\n\n[mount]\non = \"PANEL_MZ\"\n\n[pose]\nposition = {{ x = {x:?}, y = {y:?}, z = 0.0, unit = \"mm\" }}\n\n[attr]\nmass = {{ value = 50.0, unit = \"g\" }}\nthrust = {{ value = 10.0, unit = \"mN\" }}\nisp = {{ value = 60.0, unit = \"s\" }}\ndirection = {{ {direction} }}\npropellant = \"nitrogen\"\ntank = \"GN2_TANK\"\n"
        );
        std::fs::write(dir.join(format!("THR_{id}.toml")), text).unwrap();
    }
    std::fs::write(
        dir.join("GN2_TANK.toml"),
        "kind = \"propellant_tank\"\n\n[mount]\non = \"BUS_FRAME\"\n\n[attr]\nmass = { value = 0.2, unit = \"kg\" }\ntank_volume = { value = 5.0, unit = \"L\" }\npropellant = \"nitrogen\"\npropellant_density = { value = 300.0, unit = \"kg/m^3\" }\n",
    )
    .unwrap();
}

/// RCS を足したデモ。`one_law` なら姿勢則を NOMINAL だけにする（アンロードを計算できる）。
fn demo_with_rcs(tmp: &Path, one_law: bool) -> Workspace {
    let root = tmp.join(if one_law { "one" } else { "many" });
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"),
        &root,
    );
    write_rcs(&root);
    if one_law {
        let path = root.join("analysis/aocs.toml");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, only_nominal_law(&text)).unwrap();
    }
    Workspace::open(root).unwrap()
}

/// `[law.*]`（とその下の表）のうち NOMINAL 以外を落とす。
fn only_nominal_law(text: &str) -> String {
    let mut keep = true;
    let mut out = String::new();
    for line in text.lines() {
        if line.starts_with('[') {
            let name = line.trim_matches(|c| c == '[' || c == ']');
            keep = !name.starts_with("law.") || name.split('.').nth(1) == Some("NOMINAL");
        }
        if keep {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn ops(v: Value) -> Vec<fune_service::dto::Op> {
    serde_json::from_value(v).unwrap()
}

/// 質量の上限（要求 `R_MASS`）を変える編集。
fn limit(kg: f64) -> Value {
    json!({ "op": "set_requirement", "requirement": {
        "id": "R_MASS", "statement": "The mass shall not exceed the limit.", "quantity": "Mass",
        "constraint": { "kind": "at_most", "value": { "value": kg, "unit": "kg" } },
        "verify": { "budget": "mass" } } })
}

fn mass(ws: &Workspace, v: Value) -> BudgetView {
    let req = BudgetRequest {
        case: None,
        ops: ops(v),
    };
    budget::budget(ws, BudgetKind::Mass, &req).unwrap()
}

/// 推薬込みの (合計 kg, 判定, 数えられなかったか)。
fn wet(v: &BudgetView) -> (f64, Verdict, bool) {
    let Some(BudgetPropellant::Counted {
        wet,
        uncounted_unloading,
        ..
    }) = &v.propellant
    else {
        panic!("{:?}", v.propellant);
    };
    (
        wet.total.si,
        wet.verdict.unwrap(),
        uncounted_unloading.is_some(),
    )
}

/// 解析の判定（キー → 判定）と出力。
fn run(ws: &Workspace, id: &str, v: Value) -> (Vec<(String, Verdict)>, Value) {
    let req = RunAnalysisRequest {
        ops: ops(v),
        ..RunAnalysisRequest::default()
    };
    let r = analysis::run_analysis(ws, id, &req).unwrap();
    assert!(r.missing.is_empty(), "{id}: {:?}", r.missing);
    let checks = r
        .checks
        .iter()
        .map(|c| (c.key.clone(), c.verdict))
        .collect();
    (checks, r.output.unwrap())
}

fn verdict(checks: &[(String, Verdict)], key: &str) -> Option<Verdict> {
    checks.iter().find(|c| c.0 == key).map(|c| c.1)
}

/// 計算できる設計はアンロードの推薬（約 3 kg）を数える。計算できない設計はその分だけ軽く、上限がその間にあっても適合にしない。
/// 軽い質量でも上限を超えるなら違反のまま。
#[test]
fn the_mass_budget_is_not_ok_without_the_unloading_propellant() {
    let tmp = tempfile::tempdir().unwrap();
    let (known, unknown) = (
        demo_with_rcs(tmp.path(), true),
        demo_with_rcs(tmp.path(), false),
    );
    let (heavy, _, gap) = wet(&mass(&known, json!([])));
    assert!(!gap);
    let (light, _, gap) = wet(&mass(&unknown, json!([])));
    assert!(gap && heavy - light > 1.0, "{heavy} {light}");
    // システム余裕 10 %: 使える量が 2 つの合計の中間になる上限
    let between = json!([limit((heavy + light) / 2.0 / 0.9)]);
    let v = mass(&known, between.clone());
    assert_eq!(wet(&v).1, Verdict::Violation);
    let v = mass(&unknown, between.clone());
    assert_eq!(wet(&v).1, Verdict::Warning);
    assert_eq!(
        v.headline.as_ref().unwrap().total.verdict,
        Some(Verdict::Warning)
    );
    assert!(budget::failure::fails(&v));
    let below = mass(&unknown, json!([limit(light * 0.9)]));
    assert_eq!(wet(&below).1, Verdict::Violation);
    // 搭載量を書けば、その量で確かめられる
    let written = json!([limit((heavy + light) / 2.0 / 0.9), { "op": "set_value", "part": "GN2_TANK",
        "attr": "propellant_mass", "value": { "type": "scalar", "data": { "value": 0.5, "unit": "kg" } } },
        { "op": "set_value", "part": "XE_TANK", "attr": "propellant_mass",
        "value": { "type": "scalar", "data": { "value": 100.0, "unit": "g" } } }]);
    let v = mass(&unknown, written);
    assert_eq!((wet(&v).1, wet(&v).2), (Verdict::Ok, false));
    assert!(!budget::failure::fails(&v));
    // 別のタンクにだけ書いても、RCS のタンクの分は足りないまま。打ち上げの解析も同じ
    let other = json!([limit((heavy + light) / 2.0 / 0.9), { "op": "set_value", "part": "XE_TANK",
        "attr": "propellant_mass", "value": { "type": "scalar", "data": { "value": 100.0, "unit": "g" } } }]);
    let v = mass(&unknown, other.clone());
    assert_eq!((wet(&v).1, wet(&v).2), (Verdict::Warning, true));
    assert!(budget::failure::fails(&v));
    let (checks, _) = run(&unknown, "structure.launch_fit", other.clone());
    let key = "unloading_propellant";
    assert_eq!(verdict(&checks, key), Some(Verdict::Warning));
}

/// 書いた搭載量で質量が決まるときの打ち上げ適合: 推薬の解析を計算できなくても（RCS のタンクの容積が無い・マヌーバが無い）止まらず、質量の判定だけを
/// 警告にし、収納外形は判定する。書いていないタンクを名指す RCS が無ければ、注意も出ない。
#[test]
fn launch_fit_goes_on_when_the_propellant_cannot_be_computed() {
    let tmp = tempfile::tempdir().unwrap();
    let key = "unloading_propellant";
    let fit = |root: &Path| {
        let write = json!([{ "op": "set_value", "part": "XE_TANK", "attr": "propellant_mass",
            "value": { "type": "scalar", "data": { "value": 100.0, "unit": "g" } } }]);
        let ws = Workspace::open(root).unwrap();
        run(&ws, "structure.launch_fit", write).0
    };
    let root = tmp.path().join("one");
    let before = fit(demo_with_rcs(tmp.path(), true).root());
    let envelope = |c: &[(String, Verdict)]| -> Vec<_> {
        let of = |k: &str| k != "mass" && k != key && !k.starts_with("frequency");
        c.iter().filter(|c| of(&c.0)).cloned().collect()
    };
    assert!(!envelope(&before).is_empty(), "{before:?}");
    let held = |c: &[(String, Verdict)]| {
        assert_eq!(verdict(c, key), Some(Verdict::Warning), "{c:?}");
        assert_eq!(verdict(c, "mass"), Some(Verdict::Warning), "{c:?}");
        assert_eq!(envelope(c), envelope(&before));
    };
    let edit = |file: &str, from: &str, to: &str| {
        let path = root.join("parts/propulsion").join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{file}: {from}");
        std::fs::write(&path, text.replace(from, to)).unwrap();
    };
    let volume = "tank_volume = { value = 5.0, unit = \"L\" }\n";
    edit("GN2_TANK.toml", volume, "");
    held(&fit(&root));
    edit("GN2_TANK.toml", "[attr]\n", &format!("[attr]\n{volume}"));
    let maneuvers = root.join("maneuvers");
    std::fs::rename(&maneuvers, tmp.path().join("maneuvers")).unwrap();
    held(&fit(&root));
    // マヌーバが無くても、どのフェーズの期間も 0 ならアンロードの推薬は 0 と分かる
    let days = [
        ("LEOP", "duration      = { value = 30.0"),
        ("NOMINAL_OPS", "duration = { value = 730.0"),
        ("DISPOSAL", "duration = { value = 180.0"),
    ];
    let phase = |id: &str, from: &str, to: &str| {
        let path = root.join("phases").join(format!("{id}.toml"));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{id}: {from}");
        std::fs::write(&path, text.replace(from, to)).unwrap();
    };
    for (id, written) in days {
        phase(id, written, "duration = { value = 0.0");
    }
    assert_eq!(fit(&root), before);
    // 読めないフェーズがあれば、残りの期間が 0 でも分からない（読めないフェーズを無いものとして 0 としない）
    let (label, unknown_key) = ("label ", "some_future_key = 1\nlabel ");
    phase("NOMINAL_OPS", label, unknown_key);
    held(&fit(&root));
    phase("NOMINAL_OPS", unknown_key, label);
    // 1 つでも期間があれば分からない
    let (id, written) = days[1];
    phase(id, "duration = { value = 0.0", written);
    held(&fit(&root));
    // 1 本だけ、タンクの値の形が誤っている（どのタンクか分からない）
    let tank = "tank = \"GN2_TANK\"\n";
    for id in ["ZP", "ZM", "XP", "XM", "YP"] {
        edit(&format!("THR_{id}.toml"), tank, "");
    }
    let malformed = "tank = { unit = \"kg\" }\n";
    edit("THR_YM.toml", tank, malformed);
    held(&fit(&root));
    edit("THR_YM.toml", malformed, "");
    assert_eq!(verdict(&fit(&root), key), None);
}

/// 要求の適合: 収まって見える質量は未確認（入力不足）。
#[test]
fn the_mass_requirement_is_not_verified() {
    let tmp = tempfile::tempdir().unwrap();
    let unknown = demo_with_rcs(tmp.path(), false);
    let table = requirements::compliance(&unknown).unwrap();
    let row = table.rows.iter().find(|r| r.id == "R_MASS").unwrap();
    assert_eq!(row.verdict, None);
    assert_eq!(row.reason, Some(NotVerifiedReason::MissingInputs));
    let detail = row.detail.as_deref().unwrap();
    assert!(detail.contains("RCS unloading propellant"), "{detail}");
}

/// 打ち上げと軌道維持の解析も注意を出し、質量が増えると悪くなる判定を適合にしない。計算できる設計では注意は出ない。
#[test]
fn the_analyses_that_use_the_mass_say_so() {
    let tmp = tempfile::tempdir().unwrap();
    let (known, unknown) = (
        demo_with_rcs(tmp.path(), true),
        demo_with_rcs(tmp.path(), false),
    );
    let ids = [
        "structure.launch_fit",
        "structure.static_load",
        "structure.modal_estimate",
        "structure.modal_fem",
        "orbit.decay",
        "propulsion.mass_properties",
    ];
    for id in ids {
        let key = "unloading_propellant";
        assert_eq!(verdict(&run(&known, id, json!([])).0, key), None, "{id}");
        let (checks, _) = run(&unknown, id, json!([]));
        assert_eq!(verdict(&checks, key), Some(Verdict::Warning), "{id}");
        if id == "structure.launch_fit" {
            assert_eq!(verdict(&checks, "mass"), Some(Verdict::Warning));
        }
    }
    let (_, out) = run(&unknown, "propulsion.propellant", json!([]));
    assert_eq!(out["uncounted_load"]["reason"], "inputs_missing");
    assert_eq!(out["uncounted_load"]["tanks"], json!(["GN2_TANK"]));
}
