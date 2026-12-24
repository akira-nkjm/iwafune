//! CLI の通常出力と JSON の回帰テスト。

use crate::common::{cli_json, demo_copy, fune, run_cli};
use std::path::Path;

fn table(root: &Path, args: &[&str], code: i32) -> String {
    let out = fune().arg("-C").arg(root).args(args).output().unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn unbounded_mass_totals_have_no_success_mark() {
    let (_tmp, root) = demo_copy();
    run_cli(&root, &["requirement", "rm", "R_MASS"]);
    let text = table(&root, &["budget", "mass"], 0);
    for label in ["Dry total", "Total with propellant"] {
        let line = text.lines().find(|line| line.contains(label)).unwrap();
        assert!(line.starts_with(label), "{line}");
    }
}

#[cfg(unix)]
#[test]
fn data_fetch_stdout_is_only_json() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let curl = tmp.path().join("curl");
    std::fs::write(
        &curl,
        r#"#!/bin/sh
while [ "$1" != "--output" ]; do
    [ "$#" -gt 0 ] || exit 1
    shift
done
cat > "$2" <<'CSV'
DATE,AP_AVG,F10.7_OBS,F10.7_DATA_TYPE,F10.7_OBS_CENTER81
2030-01-01,5,100.0,OBS,101.0
2030-01-02,6,102.0,PRD,103.0
CSV
"#,
    )
    .unwrap();
    std::fs::set_permissions(curl, std::fs::Permissions::from_mode(0o700)).unwrap();
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let search = std::env::join_paths(
        [tmp.path().to_path_buf()]
            .into_iter()
            .chain(std::env::split_paths(&paths)),
    )
    .unwrap();
    let out = fune()
        .env("PATH", search)
        .env("IWAFUNE_DATA_DIR", tmp.path().join("data"))
        .args(["--json", "data", "fetch", "space_weather"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let value: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"));
    assert!(value["items"].as_array().unwrap().iter().any(|item| {
        item["id"] == "space_weather" && item["present"] == true && item["verified"] == true
    }));
}

/// 自己更新の成果物がある環境（`Platform::current` と同じ条件）。
const SELF_UPDATE_SUPPORTED: bool = cfg!(any(
    all(target_os = "linux", target_arch = "x86_64"),
    target_os = "macos"
));

#[test]
fn self_update_check_recommends_the_requested_version() {
    let out = fune()
        .args(["self-update", "--check", "--version", "0.0.1"])
        .output()
        .unwrap();
    if SELF_UPDATE_SUPPORTED {
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(
            text.contains("Run: fune self-update --version 0.0.1"),
            "{text}"
        );
    } else {
        // リリースのバイナリが無い環境では、ソースからのビルドを案内して失敗する。
        assert!(!out.status.success(), "{out:?}");
        let text = String::from_utf8(out.stderr).unwrap();
        assert!(text.contains("Build from source instead"), "{text}");
    }
}

#[test]
fn gui_warns_when_binding_beyond_loopback() {
    let (_tmp, root) = demo_copy();
    let out = fune()
        .arg("-C")
        .arg(&root)
        .args(["gui", "--host", "192.0.2.1", "--port", "0", "--no-open"])
        .timeout(std::time::Duration::from_secs(3))
        .output()
        .unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("unencrypted HTTP"), "{stderr}");
}

#[test]
fn net_port_references_ignore_surrounding_whitespace() {
    let (_tmp, root) = demo_copy();
    run_cli(
        &root,
        &[
            "net",
            "add",
            "PADDED",
            "--kind",
            "data",
            "--master",
            " OBC.CAN1 ",
        ],
    );
    run_cli(&root, &["net", "set", "PADDED", "--source", " OBC.CAN1 "]);
    let text = std::fs::read_to_string(root.join("nets/PADDED.toml")).unwrap();
    assert!(text.contains(r#"master = "OBC.CAN1""#), "{text}");
    assert!(text.contains(r#"source = "OBC.CAN1""#), "{text}");
}

#[test]
fn net_add_and_replace_accept_a_negative_rail() {
    let (_tmp, root) = demo_copy();
    for (verb, voltage) in [("add", "-5 V"), ("replace", "-12 V")] {
        run_cli(
            &root,
            &["net", verb, "NEG", "--kind", "power", "--rail", voltage],
        );
    }
}

#[test]
fn aocs_violation_is_visible_without_color() {
    let (_tmp, root) = demo_copy();
    run_cli(
        &root,
        &[
            "catalog",
            "set",
            "local/rw_10mNms",
            "max_momentum",
            "0.00001 mN*m*s",
        ],
    );
    let text = table(&root, &["mode", "view", "aocs", "--analyzed"], 1);
    let nominal = text.lines().find(|line| line.contains("NOMINAL")).unwrap();
    assert_eq!(
        nominal.split_whitespace().nth(2),
        Some("violation"),
        "{nominal}"
    );
}

#[test]
fn phase_tables_show_the_selected_configuration() {
    let (_tmp, root) = demo_copy();
    run_cli(
        &root,
        &["phase", "set", "NOMINAL_OPS", "--configuration", "STOWED"],
    );
    for args in [&["phase", "show", "NOMINAL_OPS"][..], &["phase", "ls"][..]] {
        let text = table(&root, args, 0);
        assert!(text.contains("STOWED"), "{args:?}: {text}");
    }
}

#[test]
fn mode_table_shows_an_eclipse_only_assignment() {
    let (_tmp, root) = demo_copy();
    run_cli(&root, &["mode", "unset", "NOMINAL", "UHF_TRX"]);
    run_cli(
        &root,
        &["mode", "set", "NOMINAL", "UHF_TRX", "off", "--eclipse"],
    );
    let text = table(&root, &["mode", "table"], 0);
    let trx = text.lines().find(|line| line.contains("UHF_TRX")).unwrap();
    assert!(trx.contains("not specified [eclipse=off]"), "{trx}");
}

#[test]
fn thermal_tables_include_node_temperature_extremes() {
    let (_tmp, root) = demo_copy();
    let args = ["thermal", "tables"];
    let json = cli_json(&root, &args);
    let battery = json["temperatures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["node"] == "BAT")
        .unwrap();
    let text = table(&root, &args, 0);
    let (_, temperatures) = text.split_once("Node temperatures").expect(&text);
    assert!(
        temperatures.lines().any(|row| row.contains("BAT")
            && row.contains(battery["min"]["display"].as_str().unwrap())
            && row.contains(battery["max"]["display"].as_str().unwrap())),
        "{temperatures}"
    );
}

#[test]
fn logarithmic_units_do_not_show_a_linear_factor() {
    let (_tmp, root) = demo_copy();
    let text = table(&root, &["units", "ls", "--dimension", "Power"], 0);
    let dbm = text.lines().find(|line| line.contains("dBm")).unwrap();
    assert!(dbm.contains("logarithmic") && !dbm.contains('×'), "{dbm}");
}

#[test]
fn parse_errors_respect_the_json_flag() {
    for args in [["--json", "part", "rm"], ["part", "rm", "--json"]] {
        let out = fune().args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        let json: serde_json::Value =
            serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"));
        assert_eq!(json["error"]["code"], "cli_error");
        assert!(
            json["error"]["message"]
                .as_str()
                .unwrap()
                .contains("required")
        );
    }
    for flag in ["--help", "--version"] {
        fune().args(["--json", flag]).assert().success();
    }
    // 通常のビルドの表示は版だけ（self-update が取得したバイナリの表示と照合する）。
    let out = fune().arg("--version").output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        format!("fune {}", env!("CARGO_PKG_VERSION"))
    );
    // オプションの終端より後は位置引数として扱う。
    let out = fune()
        .args(["part", "rm", "--", "--json", "extra"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty(), "{out:?}");
}

#[test]
fn uncounted_parts_use_the_common_name_and_id_order() {
    let (_tmp, root) = demo_copy();
    run_cli(
        &root,
        &[
            "part",
            "add",
            "SPARE",
            "--kind",
            "obc",
            "--label",
            "Spare controller",
        ],
    );
    let out = fune()
        .arg("-C")
        .arg(&root)
        .args(["budget", "mass"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.contains("Spare controller (SPARE)"), "{text}");
}

#[test]
fn net_creation_accepts_the_same_surrounding_whitespace_as_field_edits() {
    let (_tmp, root) = demo_copy();
    run_cli(&root, &["net", "set", "P12V", "--source", " PCDU.OUT3 "]);
    for verb in ["add", "replace"] {
        run_cli(
            &root,
            &[
                "net",
                verb,
                "P_TEST",
                "--kind",
                "power",
                "--source",
                " PCDU.OUT3 ",
            ],
        );
    }
}
