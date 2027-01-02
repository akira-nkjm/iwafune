//! パリティテスト（CI 必須）: 部品の形状ファイル。CLI（`fune geometry shape --out`）と HTTP（`GET /api/v1/shapes/{file}`）が
//! 同じ中身を返し、同じものを断る。設計ファイルは変えない。

use crate::common;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use common::{demo_copy, fune, run_cli, snapshot_files};
use std::path::Path;
use tower::ServiceExt;

/// JSON のチャンクだけの、最も小さい GLB。
fn glb() -> Vec<u8> {
    glb_with(24, 4, b"JSON")
}

/// 見出しの長さ・最初のチャンクの長さ・種類を選べる GLB（実際の長さは 24 バイト）。
fn glb_with(total: u32, chunk: u32, kind: &[u8; 4]) -> Vec<u8> {
    let mut bytes = b"glTF".to_vec();
    for word in [2, total, chunk] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(kind);
    bytes.extend(b"{}  ");
    bytes
}

/// 正しい GLB の後ろに `tail` を足し、全体の長さを合わせたもの。
fn glb_followed_by(tail: &[u8]) -> Vec<u8> {
    let mut bytes = glb_with(24 + u32::try_from(tail.len()).unwrap(), 4, b"JSON");
    bytes.extend(tail);
    bytes
}

/// JSON のチャンクの中身が JSON でない GLB。
fn glb_with_broken_json() -> Vec<u8> {
    let mut bytes = glb();
    bytes[20..].copy_from_slice(b"xxxx");
    bytes
}

/// チャンクが 1 つも無い、見出しだけのファイル。
fn header_only() -> Vec<u8> {
    let mut bytes = b"glTF".to_vec();
    bytes.extend(2u32.to_le_bytes());
    bytes.extend(12u32.to_le_bytes());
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
    std::fs::write(root.join("shapes/stt.glb"), glb()).unwrap();
    let before = snapshot_files(&root);

    let (status, mime, body) = get(&root, "stt.glb");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mime.as_deref(), Some("model/gltf-binary"));
    assert_eq!(body, glb());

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

    // JSON の後ろに、中身の収まったチャンクが続くものも読める
    let with_bin = glb_followed_by(b"\x04\0\0\0BIN\0xyzw");
    std::fs::write(root.join("shapes/stt.glb"), &with_bin).unwrap();
    assert_eq!(get(&root, "stt.glb").2, with_bin);
    std::fs::write(root.join("shapes/stt.glb"), glb()).unwrap();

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

/// axum の既定の上限（2 MB）より大きい GLB。JSON のあとを詰めもので埋める。
fn large_glb() -> Vec<u8> {
    let length = 3 * 1024 * 1024;
    let mut bytes = glb_with(length, 4, b"JSON");
    bytes.resize(length as usize, 0);
    bytes
}

#[test]
fn saving_a_shape_file_is_the_same_over_cli_and_http() {
    let (_a, cli_root) = demo_copy();
    let (_b, http_root) = demo_copy();
    let dir = tempfile::tempdir().unwrap();
    let (small, large) = (dir.path().join("stt.glb"), dir.path().join("large.glb"));
    std::fs::write(&small, glb()).unwrap();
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
        let (status, body) = post(&http_root, "stt.glb", glb());
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains("\"replaced\":false"), "{body}");
    }
    // ファイル名の長さの上限まで使う名前でも置ける
    let long = format!("{}.glb", "a".repeat(251));
    assert!(cli(&[small, "--name", &long]).status.success());
    assert_eq!(post(&http_root, &long, glb()).0, StatusCode::OK);
    // 違う中身は、断りなく置き換えない
    let refused = cli(&[large, "--name", "stt.glb"]);
    assert!(!refused.status.success());
    assert_eq!(
        post(&http_root, "stt.glb", large_glb()).0,
        StatusCode::CONFLICT
    );
    common::assert_same_files(&cli_root, &http_root, "a refused replacement");
    assert_eq!(get(&http_root, "stt.glb").2, glb());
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
    for (name, body) in [("text.glb", b"solid".to_vec()), ("..%2Fstt.glb", glb())] {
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
    std::fs::write(root.join("shapes/cut.glb"), glb_with(25, 4, b"JSON")).unwrap();
    std::fs::write(root.join("shapes/header.glb"), header_only()).unwrap();
    std::fs::write(root.join("shapes/chunk.glb"), glb_with(24, 5, b"JSON")).unwrap();
    std::fs::write(root.join("shapes/bin.glb"), glb_with(24, 4, b"BIN\0")).unwrap();
    std::fs::write(root.join("shapes/json.glb"), glb_with_broken_json()).unwrap();
    std::fs::write(root.join("shapes/tail.glb"), glb_followed_by(b"x")).unwrap();
    std::fs::write(
        root.join("shapes/short.glb"),
        glb_followed_by(b"\x04\0\0\0BIN\0xy"),
    )
    .unwrap();
    std::fs::write(
        root.join("shapes/twice.glb"),
        glb_followed_by(b"\x04\0\0\0JSON{}  "),
    )
    .unwrap();
    std::fs::write(root.join("shapes/text.glb"), "solid stt").unwrap();
    std::fs::write(root.join("outside.glb"), glb()).unwrap();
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
            "header.glb",
            "header.glb",
            StatusCode::BAD_REQUEST,
            "not a complete GLB",
        ),
        (
            "chunk.glb",
            "chunk.glb",
            StatusCode::BAD_REQUEST,
            "not a complete GLB",
        ),
        (
            "bin.glb",
            "bin.glb",
            StatusCode::BAD_REQUEST,
            "not a complete GLB",
        ),
        (
            "json.glb",
            "json.glb",
            StatusCode::BAD_REQUEST,
            "not a complete GLB",
        ),
        (
            "tail.glb",
            "tail.glb",
            StatusCode::BAD_REQUEST,
            "not a complete GLB",
        ),
        (
            "short.glb",
            "short.glb",
            StatusCode::BAD_REQUEST,
            "not a complete GLB",
        ),
        (
            "twice.glb",
            "twice.glb",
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
        assert_refused(&root, file, encoded, status, message);
    }
}

/// `shapes` がリンクなら、先が設計の外でも中でもたどらない。
#[cfg(unix)]
#[test]
fn a_linked_shapes_directory_is_refused() {
    let (_t, root) = demo_copy();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("stt.glb"), glb()).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("shapes")).unwrap();
    assert_refused(
        &root,
        "stt.glb",
        "stt.glb",
        StatusCode::BAD_REQUEST,
        "shapes is not a regular directory",
    );
}

/// カタログの品目に書いた形状ファイルは、その品目を使う部品の値になる。
#[test]
fn a_part_takes_the_shape_file_of_its_catalog_item() {
    let (_t, root) = demo_copy();
    run_cli(
        &root,
        &["catalog", "set", "local/stt_nano", "shape_file", "stt.glb"],
    );
    run_cli(
        &root,
        &[
            "catalog",
            "set",
            "local/stt_nano",
            "shape_file_offset",
            "0 0 5 mm",
        ],
    );
    let ws = fune_service::Workspace::open(&root).unwrap();
    let design = fune_service::query::design_view(&ws).unwrap();
    let stt = design.parts.iter().find(|p| p.id == "STT").unwrap();
    assert!(stt.values.contains_key("shape_file"));
    assert!(stt.values.contains_key("shape_file_offset"));
}

/// HTTP と CLI の両方が、同じ理由で断る。
fn assert_refused(root: &Path, file: &str, encoded: &str, status: StatusCode, message: &str) {
    let (got, _, body) = get(root, encoded);
    let body = String::from_utf8_lossy(&body).into_owned();
    assert_eq!(got, status, "{file}: {body}");
    assert!(body.contains(message), "{file}: {body}");
    let out = fune()
        .arg("-C")
        .arg(root)
        .args(["geometry", "shape", file])
        .output()
        .unwrap();
    assert!(!out.status.success(), "{file}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(message), "{file}: {stderr}");
}
