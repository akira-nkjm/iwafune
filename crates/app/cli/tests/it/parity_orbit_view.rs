//! パリティテスト（CI 必須）: 軌道ビューア。`fune orbit view --json` は HTTP の `GET /orbit/view` と同じ JSON（同じ service の関数）。
//! 読み取りだけなので、どちらもファイルを書かない。遷移のフェーズを足した設計（日心の軌道・印）でも同じ。

use crate::common;

use common::{cli_json, demo_copy, fune, get_json, run_cli, snapshot_files};
use serde_json::Value;

fn same(rt: &tokio::runtime::Runtime, root: &std::path::Path) -> Value {
    let cli = cli_json(root, &["orbit", "view"]);
    assert_eq!(cli, get_json(rt, root, "/api/v1/orbit/view"));
    cli
}

#[test]
fn orbit_view_equals_http_on_the_demo_and_on_a_dated_transfer() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_t, root) = demo_copy();
    let before = snapshot_files(&root);
    let v = same(&rt, &root);
    assert_eq!(v["phases"].as_array().unwrap().len(), 3);
    // 回転座標系: デモは地球まわりの周期的な軌道だけなので太陽–地球の座標系 1 つ（JSON は HTTP と同じ）
    let frames = v["rotating_frames"].as_array().unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0]["name"]["label_en"], "Sun–Earth rotating frame");
    assert_eq!(frames[0]["origin"], "earth");
    let text = fune()
        .arg("-C")
        .arg(&root)
        .args(["orbit", "view"])
        .output()
        .unwrap();
    assert!(text.status.success());
    assert!(
        String::from_utf8(text.stdout)
            .unwrap()
            .contains("Sun–Earth rotating frame")
    );
    // 読み取りはファイルを書かない
    assert_eq!(before, snapshot_files(&root));
    run_cli(
        &root,
        &[
            "maneuver",
            "add",
            "MV_MARS",
            "--category",
            "insertion",
            "--method",
            "impulsive",
            "--body",
            "mars",
            "--perigee-altitude",
            "300 km",
            "--depart",
            "2028-12-10T00:00:00Z",
            "--arrive",
            "2029-09-25T00:00:00Z",
        ],
    );
    run_cli(&root, &["phase", "add", "CRUISE", "--order", "5"]);
    for (path, value) in [("orbit.maneuver", "MV_MARS"), ("orbit.source", "transfer")] {
        run_cli(&root, &["phase", "set-field", "CRUISE", path, value]);
    }
    let v = same(&rt, &root);
    let cruise = v["phases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "CRUISE")
        .unwrap();
    assert_eq!(cruise["central"], "sun");
    assert_eq!(v["events"].as_array().unwrap().len(), 2);
}
