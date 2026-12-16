//! CLI と HTTP の取付荷重編集、表示、検査と正規形。

use super::common::{assert_same_files, cli_json, demo_copy, fune, get_json, post_json, run_cli};
use serde_json::json;

#[test]
fn mount_load_edit_and_removal_match() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_cli, cli_root) = demo_copy();
    let (_http, http_root) = demo_copy();
    let apply = |command| {
        let ops = post_json(&rt, &http_root, "/api/v1/ops/from_command", command);
        post_json(&rt, &http_root, "/api/v1/ops", json!({ "ops": ops }));
    };
    run_cli(
        &cli_root,
        &[
            "part",
            "mount-load",
            "SAP_PY",
            "--fastener-count",
            "4",
            "--allowable-shear",
            "80 N",
            "--allowable-tension",
            "120 N",
            "--ultimate-moment",
            "2 N*m",
        ],
    );
    apply(json!({
        "command": "part_mount_load", "part": "SAP_PY", "fastener_count": "4",
        "allowable_shear": "80 N", "allowable_tension": "120 N", "ultimate_moment": "2 N*m"
    }));
    assert_same_files(&cli_root, &http_root, "mount load");
    run_cli(&cli_root, &["fmt", "--check"]);
    let shown = cli_json(&cli_root, &["part", "show", "SAP_PY"]);
    let http = get_json(&rt, &http_root, "/api/v1/parts/SAP_PY");
    assert_eq!(
        shown["part"]["mount"]["load"],
        http["part"]["mount"]["load"]
    );
    assert_eq!(shown["part"]["mount"]["load"]["fastener_count"], 4);
    assert_eq!(
        shown["part"]["mount"]["load"]["ultimate_moment"]["value"],
        2.0
    );

    run_cli(
        &cli_root,
        &[
            "part",
            "place",
            "SAP_PY",
            "--on",
            "PANEL_PY",
            "--point",
            "HINGE",
            "--position",
            "0 0 1 mm",
        ],
    );
    assert_eq!(
        cli_json(&cli_root, &["part", "show", "SAP_PY"])["part"]["mount"]["load"],
        shown["part"]["mount"]["load"]
    );

    apply(
        json!({ "command": "part_place", "part": "SAP_PY", "on": "PANEL_PY", "point": "HINGE", "position": "0 0 1 mm" }),
    );
    assert_same_files(&cli_root, &http_root, "place after mount load");
    run_cli(&cli_root, &["part", "mount-load", "SAP_PY", "--rm"]);
    apply(json!({ "command": "part_mount_load", "part": "SAP_PY", "rm": true }));
    assert_same_files(&cli_root, &http_root, "remove mount load");
    assert!(cli_json(&cli_root, &["part", "show", "SAP_PY"])["part"]["mount"]["load"].is_null());
}

#[test]
fn invalid_mount_load_is_rejected() {
    let (_temp, root) = demo_copy();
    for (flag, value, reason) in [
        (
            "--fastener-count",
            "0",
            "Fastener count must be at least one",
        ),
        (
            "--allowable-shear",
            "-1 N",
            "allowable_shear must be finite and positive",
        ),
        ("--allowable-moment", "1 N", "Torque"),
    ] {
        let result = fune()
            .arg("-C")
            .arg(&root)
            .args(["part", "mount-load", "SAP_PY", flag, value])
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(reason),
            "{result:?}"
        );
    }
}
