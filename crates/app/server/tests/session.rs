//! 起動トークンによる API の保護と、ブラウザーとの交換を確かめる。

mod common;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header, request};
use fune_server::TokenAuth;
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
    assert!(credential.starts_with("fune_gui_session_8787="));

    let response = send(
        &router,
        Request::get("/api/v1/project").header(header::COOKIE, credential),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    let (_other_tmp, other) =
        common::demo_router_with_auth(TokenAuth::fixed(TOKEN.into(), 8788).unwrap());
    let response = send(
        &other,
        Request::get("/api/v1/project").header(header::COOKIE, credential),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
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
