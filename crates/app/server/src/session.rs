//! GUI の起動トークンの生成、検証、ブラウザーのセッションへの交換。

use crate::error::ApiError;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

pub(crate) const API_BASE: &str = "/api/v1";

/// GUI の起動トークンの設定と読み込みのエラー。
#[derive(Debug, thiserror::Error)]
pub enum TokenError {
    #[error("FUNE_GUI_TOKEN must be non-empty and use only letters, digits, or -_.~")]
    InvalidToken,
    #[error("Could not generate a GUI token: {0}")]
    Random(getrandom::Error),
}

/// ひとつのサーバー起動に対応する HTTP 認証設定。
pub struct TokenAuth(Option<Token>);

struct Token {
    launch: String,
    launch_digest: blake3::Hash,
    session_digest: blake3::Hash,
    cookie_name: String,
    cookie: HeaderValue,
}

impl TokenAuth {
    /// 認証を明示的に無効にする設定。
    pub const DISABLED: Self = Self(None);

    /// 環境変数で指定したトークンを使うか、OS の乱数で新しく作る。
    pub fn from_env(disabled: bool, port: u16) -> Result<Self, TokenError> {
        if disabled {
            return Ok(Self::DISABLED);
        }
        match std::env::var("FUNE_GUI_TOKEN") {
            Ok(token) => Self::fixed(token, port),
            Err(std::env::VarError::NotPresent) => Self::fixed(random_credential()?, port),
            Err(std::env::VarError::NotUnicode(_)) => Err(TokenError::InvalidToken),
        }
    }

    /// URL と Bearer 用の起動トークンを設定し、Cookie 用の資格情報を別に生成する。
    pub fn fixed(launch: String, port: u16) -> Result<Self, TokenError> {
        if launch.is_empty()
            || !launch
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b))
        {
            return Err(TokenError::InvalidToken);
        }
        let session = random_credential()?;
        // Cookie はポートを区別しないので、別ポートの起動と上書きし合わない名前にする。
        let cookie_name = format!("fune_gui_session_{port}");
        let cookie = HeaderValue::from_str(&format!(
            "{cookie_name}={session}; HttpOnly; SameSite=Strict; Path=/"
        ))
        .map_err(|_| TokenError::InvalidToken)?;
        let launch_digest = blake3::hash(launch.as_bytes());
        Ok(Self(Some(Token {
            launch,
            launch_digest,
            session_digest: blake3::hash(session.as_bytes()),
            cookie_name,
            cookie,
        })))
    }

    /// ブラウザーで開く URL に付けるトークン。
    pub fn launch_token(&self) -> Option<&str> {
        self.0.as_ref().map(|token| token.launch.as_str())
    }

    pub(crate) fn exchange(&self) -> Response {
        let mut response = session_response();
        if let Some(token) = &self.0 {
            response
                .headers_mut()
                .insert(header::SET_COOKIE, token.cookie.clone());
        }
        response
    }
}

fn random_credential() -> Result<String, TokenError> {
    let mut random = [0_u8; 32];
    getrandom::fill(&mut random).map_err(TokenError::Random)?;
    Ok(blake3::Hash::from_bytes(random).to_hex().to_string())
}

/// 認証を通ったブラウザーのセッションを確認する。
pub(crate) async fn status() -> Response {
    session_response()
}

fn session_response() -> Response {
    (
        StatusCode::NO_CONTENT,
        [(header::CACHE_CONTROL, "no-store")],
    )
        .into_response()
}

/// API のルーターに掛ける検証。Bearer または Cookie の資格情報が無効なら 401 を返す。
pub(crate) async fn check(auth: Arc<TokenAuth>, req: Request, next: Next) -> Response {
    if let Some(token) = &auth.0
        && !token.accepts(req.headers())
    {
        let mut response = ApiError::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "A valid GUI token is required.",
        )
        .into_response();
        response
            .headers_mut()
            .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        return response;
    }
    next.run(req).await
}

impl Token {
    fn accepts(&self, headers: &HeaderMap) -> bool {
        // 明示された Bearer が無効なら Cookie に戻らない。
        if let Some(value) = headers.get(header::AUTHORIZATION) {
            return value
                .to_str()
                .ok()
                .and_then(|s| s.split_once(' '))
                .is_some_and(|(scheme, token)| {
                    scheme.eq_ignore_ascii_case("Bearer") && matches(&self.launch_digest, token)
                });
        }
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|h| h.to_str().ok())
            .flat_map(|s| s.split(';'))
            .any(|entry| {
                entry.trim().split_once('=').is_some_and(|(name, value)| {
                    name == self.cookie_name && matches(&self.session_digest, value)
                })
            })
    }
}

fn matches(digest: &blake3::Hash, candidate: &str) -> bool {
    // 長さに関係なく固定長のダイジェストを比較する。
    *digest == blake3::hash(candidate.as_bytes())
}
