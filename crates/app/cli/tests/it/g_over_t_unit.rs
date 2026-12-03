//! 地上局の `g_over_t` は単位 `dB/K` で書ける。`dB` と同じ解析結果になり、`dB` で書いたファイルは `fmt` で書き換えない。

use crate::common;

use common::{cli_json_any_verdict, demo_copy, run_cli};

const PATH: &str = "conditions.ground.TOKYO_GS.link.s_band.g_over_t";

#[test]
fn g_over_t_accepts_db_per_kelvin_like_db() {
    let (_t, root) = demo_copy();
    run_cli(&root, &["fmt", "--check"]);
    let file = root.join("conditions/ground/TOKYO_GS.toml");
    let before_text = std::fs::read_to_string(&file).unwrap();
    assert!(before_text.contains("unit = \"dB\""));
    let before = cli_json_any_verdict(&root, &["analyze", "comm.link_budget"]);
    // デモの値（9 dB）と同じ値を `dB/K` で書く
    run_cli(&root, &["set", PATH, "9 dB/K"]);
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(
        written.contains("{ value = 9.0, unit = \"dB/K\" }"),
        "{written}"
    );
    run_cli(&root, &["fmt", "--check"]);
    run_cli(&root, &["check"]);
    let after = cli_json_any_verdict(&root, &["analyze", "comm.link_budget"]);
    assert_eq!(before, after);
    // 別の次元の単位は断る（G/T は無次元の比）
    let out = common::fune()
        .arg("-C")
        .arg(&root)
        .args(["set", PATH, "9 dBW"])
        .output()
        .unwrap();
    assert!(!out.status.success());
}
