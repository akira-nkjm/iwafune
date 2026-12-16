//! 外部データの API（`/data/status`・`/data/{id}/fetch`・`/data/space_weather`）。

mod common;

use axum::http::StatusCode;
use common::{call, demo_router};
use serde_json::json;

// 並行して同じディレクトリに入った取得を記録し、実データは取得しない。
#[cfg(unix)]
const DOWNLOAD_STUB: &str = r#"#!/bin/sh
for dir do :; done
touch "$IWAFUNE_DATA_DIR/attempts/$$"
if mkdir "$dir/active" 2>/dev/null; then
    for step in 1 2 3 4 5 6 7 8 9 10; do
        [ -e "$IWAFUNE_DATA_DIR/overlap" ] && break
        sleep 0.1
    done
else
    touch "$IWAFUNE_DATA_DIR/overlap"
fi
echo 'test download' >&2
exit 1
"#;

#[cfg(unix)]
#[tokio::test]
async fn concurrent_fetches_keep_download_workspaces_separate() {
    use std::{env, fs, os::unix::fs::PermissionsExt, process::Command};

    // 取得のコマンドとキャッシュだけを差し替え、親プロセスの環境に影響させない。
    const CHILD: &str = "FUNE_TEST_CONCURRENT_FETCH";
    const TEST: &str = "concurrent_fetches_keep_download_workspaces_separate";
    if let Some(cache) = env::var_os(CHILD) {
        let cache = std::path::PathBuf::from(cache);
        let (_tmp, router) = demo_router();
        let uri = "/api/v1/data/de440/fetch";
        let (a, b) = tokio::join!(
            call(&router, "POST", uri, None),
            call(&router, "POST", uri, None)
        );
        for (_, body) in [a, b] {
            assert_eq!(
                body["error"]["message"],
                "External data: gh release download failed: test download"
            );
        }
        assert!(
            !cache.join("overlap").exists(),
            "downloads shared a workspace"
        );
        assert_eq!(fs::read_dir(cache.join("attempts")).unwrap().count(), 2);
        return;
    }

    let tmp = tempfile::tempdir().unwrap();
    let fake = tmp.path().join("gh");
    let cache = tmp.path().join("cache");
    fs::create_dir_all(cache.join("attempts")).unwrap();
    fs::write(&fake, DOWNLOAD_STUB).unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    let path = env::join_paths(
        std::iter::once(tmp.path().to_path_buf())
            .chain(env::split_paths(&env::var_os("PATH").unwrap_or_default())),
    )
    .unwrap();
    let output = Command::new(env::current_exe().unwrap())
        .args(["--exact", TEST])
        .env(CHILD, &cache)
        .env("IWAFUNE_DATA_DIR", &cache)
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[tokio::test]
async fn data_status() {
    let (_tmp, r) = demo_router();
    let (s, d) = call(&r, "GET", "/api/v1/data/status", None).await;
    assert_eq!(s, StatusCode::OK, "{d}");
    let ids: Vec<&str> = d["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids[0], "de440");
    // 放射線帯のデータ（マップ・古い地磁気モデル・IGRF）は表の行で、宇宙天気はその後ろ
    for id in [
        "ap8min",
        "ap8max",
        "ae8min",
        "ae8max",
        "jensen_cain_1960",
        "gsfc_1966",
        "igrf14",
    ] {
        assert!(ids.contains(&id), "{id} is missing from {ids:?}");
    }
    assert_eq!(*ids.last().unwrap(), "space_weather");
    let ap8 = d["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == "ap8min")
        .unwrap();
    assert!(ap8["license"].as_str().unwrap().contains("PT-11B"));
    let (s, e) = call(&r, "POST", "/api/v1/data/nope/fetch", None).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");
}

#[tokio::test]
async fn space_weather_lookup() {
    let (_tmp, r) = demo_router();
    // 表（1957 年から）の前の日付は、キャッシュの有無によらずプリセット
    let (s, w) = call(
        &r,
        "GET",
        "/api/v1/data/space_weather?date=1950-01-01&activity=high",
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{w}");
    assert_eq!(
        (&w["weather"]["f107_source"], &w["weather"]["f107"]),
        (&json!("preset"), &json!(250.0))
    );
    let (s, e) = call(
        &r,
        "GET",
        "/api/v1/data/space_weather?date=2003-10-29&activity=x",
        None,
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
}

/// 問い合わせの形が違えば、axum の素の文ではなく `{error}` の JSON で 400 を返す（`date` が無い）。
#[tokio::test]
async fn space_weather_bad_query_is_error_envelope() {
    let (_tmp, r) = demo_router();
    let (s, e) = call(&r, "GET", "/api/v1/data/space_weather?activity=high", None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert!(
        e["error"]["code"].is_string() && e["error"]["message"].is_string(),
        "{e}"
    );
}
