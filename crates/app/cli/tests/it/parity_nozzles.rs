//! パリティテスト（CI 必須）: ノズル（`nozzles`）と円錐の頂点（`cone_apex`）の書き込み。`fune set`・`fune catalog set` と、GUI が使う
//! `POST /ops/from_text` が、バイト単位で同じファイルを書き、`fune fmt --check` を通る。

use crate::common;

use common::{assert_same_files, demo_copy, post_json, run_cli};
use serde_json::{Value, json};
use std::path::Path;

fn http_text(rt: &tokio::runtime::Runtime, root: &Path, body: Value) -> Value {
    let op = post_json(rt, root, "/api/v1/ops/from_text", body);
    post_json(rt, root, "/api/v1/ops", json!({ "ops": [op.clone()] }));
    op
}

#[test]
fn nozzles_and_the_cone_apex_match_between_cli_and_http() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_a, cli) = demo_copy();
    let (_b, http) = demo_copy();
    let nozzles = "straight: exhaust 0 0 -1, position 20 0 -30 mm, half_angle 20 deg; tilted: exhaust 0 0.6 -0.8";
    for (path, value) in [("EPT.nozzles", nozzles), ("EPT.cone_apex", "0 0 -30 mm")] {
        run_cli(&cli, &["set", path, value]);
        http_text(&rt, &http, json!({ "path": path, "value": value }));
    }
    let item = json!({ "item": "local/stt_nano", "path": "cone_apex", "value": "0 0 40 mm" });
    run_cli(
        &cli,
        &["catalog", "set", "local/stt_nano", "cone_apex", "0 0 40 mm"],
    );
    let op = http_text(&rt, &http, item);
    assert_eq!(op["value"]["type"], "vec3", "{op}");
    assert_same_files(&cli, &http, "nozzles and cone_apex");
    let part = std::fs::read_to_string(http.join("parts/propulsion/EPT.toml")).unwrap();
    assert!(part.contains("[attr.nozzles]"), "{part}");
    assert!(
        part.contains("{ exhaust = { x = 0.0, y = 0.6, z = -0.8 } }"),
        "{part}"
    );
    run_cli(&cli, &["fmt", "--check"]);
    run_cli(&cli, &["check"]);
    // 1 本に書き直せば、書いたものだけが残る
    let one = "only: exhaust 0 0 -1";
    run_cli(&cli, &["set", "EPT.nozzles", one]);
    http_text(&rt, &http, json!({ "path": "EPT.nozzles", "value": one }));
    assert_same_files(&cli, &http, "one nozzle");
    run_cli(&cli, &["fmt", "--check"]);
}
