//! 起動トークンによる API の保護と、ブラウザーとの交換を確かめる。

mod common;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header, request};
use fune_server::TokenAuth;
use serde_json::json;
use tower::ServiceExt;

const TOKEN: &str = "dev-token_123";
const BEARER: &str = "Bearer dev-token_123";

async fn send(router: &Router, req: request::Builder) -> axum::response::Response {
    router
        .clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn api_rejects_missing_wrong_and_query_tokens() {
    let (_tmp, router) =
        common::demo_router_with_auth(TokenAuth::fixed(TOKEN.into(), 8787).unwrap());
    for uri in [
        "/api/v1",
        "/api/v1/session?token=dev-token_123",
        "/api/v1/design",
        "/api/v1/unknown",
        "/api/v1/design?token=dev-token_123",
    ] {
        let response = send(&router, Request::get(uri)).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{uri}");
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["error"]["message"],
            "A valid GUI token is required."
        );
    }
    let response = send(
        &router,
        Request::get("/api/v1/design").header(header::AUTHORIZATION, "Bearer wrong"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn api_accepts_bearer_token() {
    let (_tmp, router) =
        common::demo_router_with_auth(TokenAuth::fixed(TOKEN.into(), 8787).unwrap());
    let response = send(
        &router,
        Request::get("/api/v1/project").header(header::AUTHORIZATION, BEARER),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn exchange_sets_cookie_accepted_by_api() {
    let (_tmp, router) =
        common::demo_router_with_auth(TokenAuth::fixed(TOKEN.into(), 8787).unwrap());
    let exchange = Request::post("/api/v1/session");
    let response = send(&router, exchange).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(!response.headers().contains_key(header::SET_COOKIE));

    let response = send(
        &router,
        Request::post("/api/v1/session").header(header::AUTHORIZATION, BEARER),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
    let (credential, attributes) = cookie.split_once("; ").unwrap();
    assert_eq!(attributes, "HttpOnly; SameSite=Strict; Path=/");
    let session = credential.strip_prefix("fune_gui_session_8787=").unwrap();
    assert_ne!(session, TOKEN, "session and launch credentials must differ");

    let response = send(
        &router,
        Request::get("/api/v1/project").header(header::COOKIE, credential),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    for invalid in [
        Request::get("/api/v1/project")
            .header(header::COOKIE, format!("fune_gui_session_8787={TOKEN}")),
        Request::get("/api/v1/project").header(header::AUTHORIZATION, format!("Bearer {session}")),
    ] {
        assert_eq!(
            send(&router, invalid).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }

    let cookie_only = Request::post("/api/v1/session").header(header::COOKIE, credential);
    assert_eq!(
        send(&router, cookie_only).await.status(),
        StatusCode::FORBIDDEN
    );

    // 同じ固定トークンとポートで起動し直しても、前の Cookie は使えない。
    for port in [8787, 8788] {
        let (_other_tmp, other) =
            common::demo_router_with_auth(TokenAuth::fixed(TOKEN.into(), port).unwrap());
        let response = send(
            &other,
            Request::get("/api/v1/project").header(header::COOKIE, credential),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn browser_post_requires_the_receiving_origin() {
    let (_tmp, router) = common::demo_router_with_auth(TokenAuth::DISABLED);
    // セッション確認用の経路で、書き込みを行わずにブラウザー要求の境界を確かめる。
    for (host, origin, expected) in [
        (
            "localhost:8787",
            "http://localhost:8787",
            StatusCode::NO_CONTENT,
        ),
        (
            "localhost:8787",
            "http://localhost:8788",
            StatusCode::FORBIDDEN,
        ),
        (
            "localhost:8787",
            "http://127.0.0.1:8787",
            StatusCode::FORBIDDEN,
        ),
        (
            "localhost:8787",
            "https://localhost:8787",
            StatusCode::FORBIDDEN,
        ),
        (
            "localhost:8787",
            "http://localhost:8787:80",
            StatusCode::FORBIDDEN,
        ),
        ("localhost:8787", "null", StatusCode::FORBIDDEN),
        ("localhost:80", "http://localhost", StatusCode::NO_CONTENT),
        ("[::1]:8787", "http://[::1]:8787", StatusCode::NO_CONTENT),
    ] {
        let req = Request::post("/api/v1/session")
            .header(header::HOST, host)
            .header(header::ORIGIN, origin);
        assert_eq!(send(&router, req).await.status(), expected, "{origin}");
    }
}

#[tokio::test]
async fn same_origin_cookie_can_undo_an_edit() {
    let (_tmp, router) =
        common::demo_router_with_auth(TokenAuth::fixed(TOKEN.into(), 8787).unwrap());
    let ops = json!({ "ops": [{ "op": "set_value", "part": "RW_X", "attr": "mass",
        "value": { "type": "scalar", "data": { "value": 700.0, "unit": "g" } } }] });
    let request = Request::post("/api/v1/ops")
        .header(header::AUTHORIZATION, BEARER)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(ops.to_string()))
        .unwrap();
    let applied = router.clone().oneshot(request).await.unwrap();
    assert_eq!(applied.status(), StatusCode::OK);

    let exchange = send(
        &router,
        Request::post("/api/v1/session").header(header::AUTHORIZATION, BEARER),
    )
    .await;
    let cookie = exchange.headers()[header::SET_COOKIE].to_str().unwrap();
    let (credential, _) = cookie.split_once(';').unwrap();
    let undo = Request::post("/api/v1/undo")
        .header(header::HOST, "localhost:8787")
        .header(header::ORIGIN, "http://localhost:8787")
        .header(header::COOKIE, credential);
    assert_eq!(send(&router, undo).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn browser_post_uses_fetch_site_only_without_origin() {
    let (_tmp, router) = common::demo_router_with_auth(TokenAuth::DISABLED);
    for (site, origin, expected) in [
        ("same-origin", None, StatusCode::NO_CONTENT),
        ("same-site", None, StatusCode::FORBIDDEN),
        ("cross-site", None, StatusCode::FORBIDDEN),
        ("none", None, StatusCode::FORBIDDEN),
        ("same-origin", Some("null"), StatusCode::FORBIDDEN),
        (
            "cross-site",
            Some("http://localhost:8787"),
            StatusCode::NO_CONTENT,
        ),
    ] {
        let mut req = Request::post("/api/v1/session")
            .header(header::HOST, "localhost:8787")
            .header("sec-fetch-site", site);
        if let Some(origin) = origin {
            req = req.header(header::ORIGIN, origin);
        }
        assert_eq!(
            send(&router, req).await.status(),
            expected,
            "{site} {origin:?}"
        );
    }
}

#[tokio::test]
async fn bearer_requests_skip_the_origin_check_but_cookies_do_not() {
    let (_tmp, router) =
        common::demo_router_with_auth(TokenAuth::fixed(TOKEN.into(), 8787).unwrap());
    // ブラウザーは別 origin から Authorization を付けられない（preflight で拒まれる）ので、Bearer の要求は通す。
    let bearer = Request::post("/api/v1/session")
        .header(header::HOST, "localhost:8787")
        .header(header::ORIGIN, "http://localhost:5173")
        .header(header::AUTHORIZATION, BEARER);
    assert_eq!(send(&router, bearer).await.status(), StatusCode::NO_CONTENT);
    // 不正な Bearer は Origin の検査を通っても資格情報の検査で 401 になる。
    let wrong = Request::post("/api/v1/session")
        .header(header::HOST, "localhost:8787")
        .header(header::ORIGIN, "http://localhost:5173")
        .header(header::AUTHORIZATION, "Bearer wrong");
    assert_eq!(
        send(&router, wrong).await.status(),
        StatusCode::UNAUTHORIZED
    );

    let exchange = send(
        &router,
        Request::post("/api/v1/session").header(header::AUTHORIZATION, BEARER),
    )
    .await;
    let cookie = exchange.headers()[header::SET_COOKIE].to_str().unwrap();
    let (credential, _) = cookie.split_once(';').unwrap();
    // Cookie だけの要求は、別ポートの Origin でも、ブラウザーの情報が無くても通さない。
    for origin in [Some("http://localhost:5173"), None] {
        let mut req = Request::post("/api/v1/undo")
            .header(header::HOST, "localhost:8787")
            .header(header::COOKIE, credential);
        if let Some(origin) = origin {
            req = req.header(header::ORIGIN, origin);
        }
        assert_eq!(send(&router, req).await.status(), StatusCode::FORBIDDEN);
    }
}

#[tokio::test]
async fn dev_proxy_keeps_the_page_origin_and_host_together() {
    // Vite の proxy が Host を書き換えない（changeOrigin: false）場合の、5173 のページからの要求。
    let (_tmp, router) =
        common::demo_router_with_auth(TokenAuth::fixed(TOKEN.into(), 3000).unwrap());
    let exchange = send(
        &router,
        Request::post("/api/v1/session")
            .header(header::HOST, "localhost:5173")
            .header(header::ORIGIN, "http://localhost:5173")
            .header(header::AUTHORIZATION, BEARER),
    )
    .await;
    assert_eq!(exchange.status(), StatusCode::NO_CONTENT);
    let cookie = exchange.headers()[header::SET_COOKIE].to_str().unwrap();
    let (credential, _) = cookie.split_once(';').unwrap();
    let followup = Request::post("/api/v1/session")
        .header(header::HOST, "localhost:5173")
        .header(header::ORIGIN, "http://localhost:5173")
        .header("sec-fetch-site", "same-origin")
        .header(header::COOKIE, credential);
    assert_eq!(
        send(&router, followup).await.status(),
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn no_token_allows_api_without_credentials() {
    let (_tmp, router) = common::demo_router_with_auth(TokenAuth::DISABLED);
    assert_eq!(
        send(&router, Request::get("/api/v1/project"))
            .await
            .status(),
        StatusCode::OK
    );
    let response = send(&router, Request::post("/api/v1/session")).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(!response.headers().contains_key(header::SET_COOKIE));
}
