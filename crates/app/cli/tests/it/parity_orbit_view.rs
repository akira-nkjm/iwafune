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
    // デモの compact JSON はオーバーレイ追加前に 88,891 バイト（設計によらない海岸線のデータは除いて数える）。
    let mut own = v.clone();
    for key in ["coastline", "coastline_unit_sphere"] {
        let coastline = own.as_object_mut().unwrap().remove(key).unwrap();
        assert!(!coastline.as_array().unwrap().is_empty());
    }
    let bytes = serde_json::to_vec(&own).unwrap().len();
    assert!(bytes < 2 * 88_891, "{bytes} bytes");
    let first = &v["phases"][0];
    let samples = first["path"]["t_s"].as_array().unwrap().len();
    assert_eq!(
        first["readouts"]["dates"].as_array().unwrap().len(),
        samples
    );
    let overlay = &first["earth_overlay"];
    assert_eq!(overlay["rotation_rad"].as_array().unwrap().len(), samples);
    assert_eq!(
        overlay["visibility"][0]["station_id"],
        v["stations"][0]["id"]
    );
    assert!(
        !overlay["visibility"][0]["intervals"]
            .as_array()
            .unwrap()
            .is_empty()
    );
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
    let summary = String::from_utf8(text.stdout).unwrap();
    assert!(summary.contains("Sun–Earth rotating frame"));
    assert!(summary.contains("Ground station visibility over sampled spans"));
    assert!(summary.contains("Total visible"));
    assert!(summary.contains("Maneuvers without a date"), "{summary}");
    assert!(summary.contains("DEORBIT"), "{summary}");
    assert!(
        summary.contains(
            overlay["visibility"][0]["total_visible"]["display"]
                .as_str()
                .unwrap()
        )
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
    assert!(cruise["earth_overlay"].is_null());
    let distances = &cruise["readouts"]["distances"];
    let samples = cruise["path"]["t_s"].as_array().unwrap().len();
    for body in ["sun", "earth", "light_time"] {
        let values = distances[body].as_array().unwrap();
        assert_eq!(values.len(), samples);
        assert_ne!(values.first(), values.last());
    }
    assert_eq!(v["events"].as_array().unwrap().len(), 2);
    // 表には、遠方の区間だけの距離と光の伝搬時間の範囲が出る
    let text = fune()
        .arg("-C")
        .arg(&root)
        .args(["orbit", "view"])
        .output()
        .unwrap();
    let summary = String::from_utf8(text.stdout).unwrap();
    assert!(summary.contains("One-way light time"), "{summary}");
    assert!(summary.contains("Hidden by the Sun"), "{summary}");
    assert!(summary.contains("never"), "{summary}");
    let farthest = distances["light_time_range"]["max"]["display"]
        .as_str()
        .unwrap();
    assert!(summary.contains(farthest), "{summary}");
}

/// 軌跡が作れても不足入力が残る区間（期間の単位が不正）は、表の下に不足入力の理由を出す（`--json` だけで診断を取らせない）。
#[test]
fn orbit_view_text_names_the_missing_inputs_of_a_phase_that_has_a_path() {
    let (_t, root) = demo_copy();
    let path = root.join("phases/NOMINAL_OPS.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("unit = \"d\"", "unit = \"kg\"")).unwrap();
    let v = cli_json(&root, &["orbit", "view"]);
    let phase = v["phases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "NOMINAL_OPS")
        .unwrap();
    assert!(!phase["path"].is_null(), "{phase}");
    assert!(!phase["missing"].as_array().unwrap().is_empty(), "{phase}");
    let out = fune()
        .arg("-C")
        .arg(&root)
        .args(["orbit", "view"])
        .output()
        .unwrap();
    let summary = String::from_utf8(out.stdout).unwrap();
    assert!(summary.contains("missing inputs:"), "{summary}");
    assert!(summary.contains("duration"), "{summary}");
}
