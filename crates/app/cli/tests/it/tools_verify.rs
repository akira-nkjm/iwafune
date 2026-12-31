//! 自作の解析による要求の判定（`fune requirement compliance` と `--run-tools`）。

use crate::tools::Project;
use serde_json::Value;

const SETTINGS: &str = r#"bin = "limit.sh"
[inputs]
mass = { analysis = "structure.mass_properties", value = "total_mass" }
"#;

/// 動いた回数を `ran` に残し、`limit:a` は良、`limit:b` は注意の判定を返す。
const LIMIT: &str = r#"#!/bin/sh
echo run >> "$TEST_OUT/ran"
echo '{"protocol":"fune-tool/1","status":"ok","output":{},"checks":[
{"key":"limit:a","verdict":"ok","message":"A holds"},
{"key":"limit:b","verdict":"warning","message":"B is close"}]}' > "$FUNE_TOOL_RESPONSE"
"#;

/// 要求 `R_<check>` が解析 `drag` の判定 `check` を指すデモ。
fn project(script: &str, checks: &[&str]) -> Project {
    let p = Project::new(SETTINGS, &[("limit.sh", script)]);
    for check in checks {
        let id = format!("R_{}", check.replace(':', "_"));
        let (code, _, err) = p.fune(&[
            "requirement",
            "add",
            &id,
            "--statement",
            "The drag shall stay small.",
            "--quantity",
            "Force",
            "--kind",
            "at_most",
            "--value",
            "1 N",
            "--analysis",
            "tools.drag",
            "--check",
            check,
        ]);
        assert_eq!(code, 0, "{err}");
    }
    p
}

/// 適合表の、要求 `id` の行。
fn row(p: &Project, id: &str, flags: &[&str]) -> Value {
    let args = [&["--json", "requirement", "compliance"], flags].concat();
    let (_, out, err) = p.fune(&args);
    let report: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}{err}"));
    let mut rows = report["rows"].as_array().unwrap().iter();
    rows.find(|r| r["id"] == id).cloned().unwrap()
}

fn assert_not_run(p: &Project, detail: &str) {
    let row = row(p, "R_limit", &[]);
    assert_eq!(
        (&row["verdict"], &row["reason"]),
        (&Value::Null, &"not_run".into())
    );
    let shown = row["detail"].as_str().unwrap();
    assert!(shown.contains(detail), "{shown}");
}

/// 頼まれなければ、適合表はコードを動かさない。使うのは、許可したコードの、今の入力の結果だけ。
#[test]
fn the_compliance_table_uses_only_results_of_approved_code() {
    let p = project(LIMIT, &["limit", "limit:a", "other"]);
    let (code, out, _) = p.fune(&["check"]);
    assert_eq!(code, 0, "{out}");
    assert_not_run(&p, "not approved");
    let strict = ["requirement", "compliance", "--deny-unverified"];
    assert_eq!(p.fune(&strict).0, 1);
    p.fune(&["tool", "approve", "drag"]);
    assert_not_run(&p, "fune analyze tools.drag");
    assert_eq!(p.runs(), 0);

    let (code, _, err) = p.fune(&["analyze", "tools.drag"]);
    assert_eq!((code, p.runs()), (0, 1), "{err}");
    let all = row(&p, "R_limit", &[]);
    assert_eq!(all["verdict"], "warning");
    assert_eq!(all["message"], "B is close");
    assert_eq!(row(&p, "R_limit_a", &[])["verdict"], "ok");
    assert_eq!(row(&p, "R_other", &[])["reason"], "key_not_produced");

    p.fune(&["set", "CAM.mass", "1 kg"]);
    assert_not_run(&p, "no result for the present inputs");
    p.write("limit.sh", &LIMIT.replace("warning", "ok"));
    assert_not_run(&p, "not approved");
    assert_eq!(p.runs(), 1);
}

/// `--run-tools` は許可を求めずに 1 回だけ動かし、許可は残さない。許可の無いコードの残っている結果は使わない。
#[test]
fn run_tools_runs_the_code_for_this_table_only() {
    let p = project(LIMIT, &["limit", "limit:a"]);
    assert_eq!(row(&p, "R_limit", &["--run-tools"])["verdict"], "warning");
    assert_eq!(p.runs(), 1);
    assert_not_run(&p, "not approved");
    row(&p, "R_limit", &["--run-tools"]);
    assert_eq!(p.runs(), 2);
    p.fune(&["tool", "approve", "drag"]);
    row(&p, "R_limit", &["--run-tools"]);
    assert_eq!(p.runs(), 2);
}

/// 動かせなかった解析に頼る要求は、確かめられないままになる。
#[test]
fn a_failed_run_verifies_nothing() {
    let p = project("#!/bin/sh\nexit 3\n", &["limit"]);
    let failed = row(&p, "R_limit", &["--run-tools"]);
    assert_eq!(
        (&failed["verdict"], &failed["reason"]),
        (&Value::Null, &"failed".into())
    );
    std::fs::remove_file(p.root.join("tools/drag/limit.sh")).unwrap();
    let gone = row(&p, "R_limit", &["--run-tools"]);
    assert_eq!(gone["reason"], "failed", "{gone}");
    std::fs::remove_dir_all(p.root.join("tools")).unwrap();
    let gone = row(&p, "R_limit", &["--run-tools"]);
    assert_eq!(gone["reason"], "unknown_target", "{gone}");
    let (code, out, err) = p.fune(&["check"]);
    assert!(code == 1 && format!("{out}{err}").contains("ref.analysis"));
}
