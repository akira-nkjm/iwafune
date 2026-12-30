//! パリティテスト（CI 必須）: 部品の形状ファイル。CLI（`fune geometry shape --out`）と HTTP（`GET /api/v1/shapes/{file}`）が
//! 同じ中身を返し、同じものを断る。設計ファイルは変えない。

use crate::common;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use common::{demo_copy, fune, run_cli, snapshot_files};
use std::path::Path;
use tower::ServiceExt;

/// 見出しの長さが合う GLB（中身は空）。
fn glb(length: u32) -> Vec<u8> {
    let mut bytes = b"glTF".to_vec();
    bytes.extend(2u32.to_le_bytes());
    bytes.extend(length.to_le_bytes());
    bytes
}

fn get(root: &Path, file: &str) -> (StatusCode, Option<String>, Vec<u8>) {
    let ws = fune_service::Workspace::open(root).unwrap();
    let router = fune_server::router(std::sync::Arc::new(ws), fune_server::TokenAuth::DISABLED);
    let req = Request::get(format!("/api/v1/shapes/{file}"))
        .body(Body::empty())
        .unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let res = router.oneshot(req).await.unwrap();
        let mime = res
            .headers()
            .get(header::CONTENT_TYPE)
            .map(|v| v.to_str().unwrap().to_owned());
        let status = res.status();
        let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        (status, mime, bytes.to_vec())
    })
}

#[test]
fn a_shape_file_is_the_same_over_cli_and_http() {
    let (_t, root) = demo_copy();
    std::fs::create_dir(root.join("shapes")).unwrap();
    std::fs::write(root.join("shapes/stt.glb"), glb(12)).unwrap();
    let before = snapshot_files(&root);

    let (status, mime, body) = get(&root, "stt.glb");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mime.as_deref(), Some("model/gltf-binary"));
    assert_eq!(body, glb(12));

    let out = tempfile::tempdir().unwrap();
    let copy = out.path().join("copy.glb");
    run_cli(
        &root,
        &[
            "geometry",
            "shape",
            "stt.glb",
            "--out",
            copy.to_str().unwrap(),
        ],
    );
    assert_eq!(std::fs::read(copy).unwrap(), body);

    // 設計のファイルは置き換えない
    let refused = fune()
        .current_dir(&root)
        .args(["geometry", "shape", "stt.glb", "--out", "fune.toml"])
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert_eq!(snapshot_files(&root), before);
}

fn post(root: &Path, uri: &str, body: Vec<u8>) -> (StatusCode, String) {
    let ws = fune_service::Workspace::open(root).unwrap();
    let router = fune_server::router(std::sync::Arc::new(ws), fune_server::TokenAuth::DISABLED);
    let req = Request::post(format!("/api/v1/shapes/{uri}"))
        .header(header::HOST, "localhost")
        .body(Body::from(body))
        .unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let res = router.oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    })
}

/// 中身が違う、2 MiB（axum の既定の上限）を超える GLB。
fn large_glb() -> Vec<u8> {
    let length = 3 * 1024 * 1024;
    let mut bytes = glb(length);
    bytes.resize(length as usize, 0);
    bytes
}

#[test]
fn saving_a_shape_file_is_the_same_over_cli_and_http() {
    let (_a, cli_root) = demo_copy();
    let (_b, http_root) = demo_copy();
    let dir = tempfile::tempdir().unwrap();
    let (small, large) = (dir.path().join("stt.glb"), dir.path().join("large.glb"));
    std::fs::write(&small, glb(12)).unwrap();
    std::fs::write(&large, large_glb()).unwrap();
    let cli = |args: &[&str]| {
        fune()
            .arg("-C")
            .arg(&cli_root)
            .args(["geometry", "add-shape"])
            .args(args)
            .output()
            .unwrap()
    };
    let (small, large) = (small.to_str().unwrap(), large.to_str().unwrap());

    // 新しく置く。同じ中身ならもう一度でもよい
    for _ in 0..2 {
        assert!(cli(&[small]).status.success());
        let (status, body) = post(&http_root, "stt.glb", glb(12));
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains("\"replaced\":false"), "{body}");
    }
    // 違う中身は、断りなく置き換えない
    let refused = cli(&[large, "--name", "stt.glb"]);
    assert!(!refused.status.success());
    assert_eq!(
        post(&http_root, "stt.glb", large_glb()).0,
        StatusCode::CONFLICT
    );
    common::assert_same_files(&cli_root, &http_root, "a refused replacement");
    assert_eq!(get(&http_root, "stt.glb").2, glb(12));
    // 頼めば置き換える
    assert!(
        cli(&[large, "--name", "stt.glb", "--replace"])
            .status
            .success()
    );
    let (status, body) = post(&http_root, "stt.glb?replace=true", large_glb());
    assert_eq!(status, StatusCode::OK, "{body}");
    common::assert_same_files(&cli_root, &http_root, "a replacement");
    assert_eq!(get(&http_root, "stt.glb").2, large_glb());
    // GLB でないもの、設計の外を指す名前は保存しない
    assert!(!cli(&[small, "--name", "../stt.glb"]).status.success());
    for (name, body) in [("text.glb", b"solid".to_vec()), ("..%2Fstt.glb", glb(12))] {
        assert_eq!(
            post(&http_root, name, body).0,
            StatusCode::BAD_REQUEST,
            "{name}"
        );
    }
    common::assert_same_files(&cli_root, &http_root, "refused files");
}

#[test]
fn files_that_are_not_shape_files_are_refused() {
    let (_t, root) = demo_copy();
    std::fs::create_dir(root.join("shapes")).unwrap();
    std::fs::write(root.join("shapes/cut.glb"), glb(13)).unwrap();
    std::fs::write(root.join("shapes/text.glb"), "solid stt").unwrap();
    std::fs::write(root.join("outside.glb"), glb(12)).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("outside.glb"), root.join("shapes/link.glb")).unwrap();
    #[cfg(not(unix))]
    std::fs::create_dir(root.join("shapes/link.glb")).unwrap();

    for (file, encoded, status, message) in [
        (
            "none.glb",
            "none.glb",
            StatusCode::NOT_FOUND,
            "shapes/none.glb",
        ),
        (
            "cut.glb",
            "cut.glb",
            StatusCode::BAD_REQUEST,
            "not a complete GLB",
        ),
        (
            "text.glb",
            "text.glb",
            StatusCode::BAD_REQUEST,
            "not a complete GLB",
        ),
        (
            "link.glb",
            "link.glb",
            StatusCode::BAD_REQUEST,
            "not a regular file",
        ),
        (
            "../outside.glb",
            "..%2Foutside.glb",
            StatusCode::BAD_REQUEST,
            "not a shape file name",
        ),
        (
            "stt.step",
            "stt.step",
            StatusCode::BAD_REQUEST,
            "not a shape file name",
        ),
    ] {
        let (got, _, body) = get(&root, encoded);
        let body = String::from_utf8_lossy(&body).into_owned();
        assert_eq!(got, status, "{file}: {body}");
        assert!(body.contains(message), "{file}: {body}");
        let out = fune()
            .arg("-C")
            .arg(&root)
            .args(["geometry", "shape", file])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{file}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains(message), "{file}: {stderr}");
    }
}
