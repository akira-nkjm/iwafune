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
