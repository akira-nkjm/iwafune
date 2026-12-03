//! パリティテスト（CI 必須）: 姿勢則の新しい欄（`target`・`secondary_reference`・`secondary_target`）。
//! 解析の設定は `fune set` と `POST /ops/from_text`、フェーズの上書きは `fune phase set-field` と `POST /ops/from_command`
//! が同じ service の関数を通るので、書かれるファイルはバイト単位で一致し、正規の形（`fune fmt --check`）で読み戻せる。
//! 綴りの違う天体は、どちらの入口でも書き込まれずに拒まれる。

use crate::common;

use common::{assert_same_files, demo_copy, post_json, run_cli};
use serde_json::json;

#[test]
fn body_pointing_keys_match_cli_for_settings_and_phase_overrides() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t1, cli_root) = demo_copy();
    let (_t2, http_root) = demo_copy();
    let settings = [
        ("law", "body_pointing"),
        ("target", "earth"),
        ("secondary_reference", "body"),
        ("secondary_target", "sun"),
        ("secondary_reference", "velocity"),
    ];
    for (key, value) in settings {
        let path = format!("analysis.aocs.law.SAFE.{key}");
        // 途中の状態（向け先がまだ無い・基準の天体が余る）は警告で、書き込みは通る
        run_cli(&cli_root, &["set", &path, value]);
        let op = post_json(
            &rt,
            &http_root,
            "/api/v1/ops/from_text",
            json!({ "path": path, "value": value }),
        );
        post_json(&rt, &http_root, "/api/v1/ops", json!({ "ops": [op] }));
        assert_same_files(&cli_root, &http_root, &format!("set {path} {value}"));
    }
    let text = std::fs::read_to_string(http_root.join("analysis/aocs.toml")).unwrap();
    assert!(
        text.contains("law                 = \"body_pointing\"")
            && text.contains("target              = \"earth\"")
            && text.contains("secondary_reference = \"velocity\""),
        "{text}"
    );
    run_cli(&http_root, &["fmt", "--check"]);

    let phase_edits = [
        ("law.NOMINAL.law", "body_pointing"),
        ("law.NOMINAL.target", "moon"),
        ("law.NOMINAL.secondary_reference", "sun"),
    ];
    for root in [&cli_root, &http_root] {
        run_cli(
            root,
            &[
                "phase",
                "add",
                "PH_BODY",
                "--duration",
                "10 d",
                "--modes",
                "NOMINAL",
            ],
        );
    }
    for (path, value) in phase_edits {
        run_cli(&cli_root, &["phase", "set-field", "PH_BODY", path, value]);
        let ops = post_json(
            &rt,
            &http_root,
            "/api/v1/ops/from_command",
            json!({ "command": "phase_field", "phase": "PH_BODY", "path": path, "value": value }),
        );
        post_json(&rt, &http_root, "/api/v1/ops", json!({ "ops": ops }));
        assert_same_files(&cli_root, &http_root, &format!("phase set-field {path}"));
    }
    let text = std::fs::read_to_string(http_root.join("phases/PH_BODY.toml")).unwrap();
    assert!(
        text.contains("target              = \"moon\"")
            && text.contains("secondary_reference = \"sun\""),
        "{text}"
    );
    run_cli(&http_root, &["fmt", "--check"]);
}

#[test]
fn an_unknown_body_is_refused_by_both_entries_without_writing() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy();
    let file = root.join("analysis/aocs.toml");
    let before = std::fs::read_to_string(&file).unwrap();
    let out = common::fune()
        .arg("-C")
        .arg(&root)
        .args(["set", "analysis.aocs.law.SAFE.target", "atlantis"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    // HTTP: 文字列を Op にするのは通り、適用が検査で拒まれる
    let op = post_json(
        &rt,
        &root,
        "/api/v1/ops/from_text",
        json!({ "path": "analysis.aocs.law.SAFE.target", "value": "atlantis" }),
    );
    let (status, _) = common::post_json_response(&rt, &root, "/api/v1/ops", json!({ "ops": [op] }));
    assert!(!status.is_success(), "{status}");
    assert_eq!(before, std::fs::read_to_string(&file).unwrap());
}
