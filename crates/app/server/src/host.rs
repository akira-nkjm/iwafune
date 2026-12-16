//! Host ヘッダーの許可リスト（DNS リバインディング対策）。ローカルの API は設計ファイルを書けるので、
//! ブラウザがほかのサイトの名前で 127.0.0.1 に送ってきた要求を 403 で拒む。
//!
//! 許可するのは `localhost`・`127.0.0.1`・`[::1]`（ポートは問わない）と、明示した名前（`--host` の IP・`--allow-host`）。
//! 状態を変えるブラウザー要求では、ポートを含む受信オリジンも検証する。

use crate::error::ApiError;
use axum::extract::Request;
use axum::http::{Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::net::IpAddr;
use std::sync::Arc;

/// 常に許可する名前。
const LOCAL_HOSTS: &[&str] = &["localhost", "127.0.0.1", "[::1]"];

/// 許可する Host の一覧。
#[derive(Debug, Clone, Default)]
pub struct HostPolicy {
    extra: Vec<String>,
}

impl HostPolicy {
    /// ローカルホストだけ。
    pub fn local_only() -> Self {
        Self::default()
    }

    /// 名前か IP を足す（`100.64.0.1`・`fd00::1`・`my-pc.tailnet.ts.net`）。
    pub fn allow(mut self, host: &str) -> Self {
        let h = normalize(host.trim());
        if !h.is_empty() && !self.extra.contains(&h) {
            self.extra.push(h);
        }
        self
    }

    /// 待ち受けのアドレスと `--allow-host` から作る（`0.0.0.0`・`::` は名前にならないので足さない）。
    pub fn for_bind(host: IpAddr, allow: &[String]) -> Self {
        let mut p = Self::local_only();
        if !host.is_unspecified() {
            p = p.allow(&host.to_string());
        }
        allow.iter().fold(p, |p, h| p.allow(h))
    }

    /// Host ヘッダーの値（`name:port` か `[v6]:port`）を許すか。
    pub fn allows(&self, host_header: &str) -> bool {
        let name = normalize(strip_port(host_header.trim()));
        LOCAL_HOSTS.contains(&name.as_str()) || self.extra.contains(&name)
    }
}

/// 小文字にし、IPv6 の生の表記は `[...]` で囲む。
fn normalize(host: &str) -> String {
    let lower = host.to_ascii_lowercase();
    if !lower.starts_with('[') && lower.parse::<std::net::Ipv6Addr>().is_ok() {
        format!("[{lower}]")
    } else {
        lower
    }
}

/// `example.com:8787` → `example.com`、`[::1]:8787` → `[::1]`。
fn strip_port(host: &str) -> &str {
    if host.starts_with('[') {
        return host.find(']').map_or(host, |end| &host[..=end]);
    }
    match host.rsplit_once(':') {
        Some((name, port)) if port.chars().all(|c| c.is_ascii_digit()) => name,
        _ => host,
    }
}

/// 許可されない Host やオリジンの要求を 403 で拒む。
pub async fn check(policy: Arc<HostPolicy>, req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .or_else(|| req.uri().authority().map(|a| a.as_str()));
    match host {
        Some(h) if !policy.allows(h) => ApiError::new(
            StatusCode::FORBIDDEN,
            "host_not_allowed",
            format!("Requests from Host `{h}` are not accepted (allow it with `fune gui --allow-host <name>`)"),
        )
        .into_response(),
        _ if !matches!(*req.method(), Method::GET | Method::HEAD) && !accepts_origin(&req, host) => {
            ApiError::new(
                StatusCode::FORBIDDEN,
                "origin_not_allowed",
                "This request must come from the same origin as the server.",
            )
            .into_response()
        }
        _ => next.run(req).await,
    }
}

fn accepts_origin(req: &Request, host: Option<&str>) -> bool {
    let headers = req.headers();
    // Authorization は、ブラウザーが別 origin のページから勝手に付けられない（CORS の preflight で拒まれる。
    // 許す要求ヘッダーは Content-Type だけ）。Cookie と違って自動では付かないので、Origin の検査は省く。
    // 値の正しさは後段の資格情報の検査が見る（無効な Bearer は Cookie に戻らず 401）。
    if headers.contains_key(header::AUTHORIZATION) {
        return true;
    }
    let origins = headers.get_all(header::ORIGIN);
    let mut origins = origins.iter();
    if let Some(origin) = origins.next() {
        // Host の許可リストとは異なり、オリジンの比較ではポートも照合する。
        return origins.next().is_none()
            && host.is_some_and(|host| {
                origin
                    .to_str()
                    .ok()
                    .and_then(|value| value.strip_prefix("http://"))
                    .and_then(http_authority)
                    .zip(http_authority(host.trim()))
                    .is_some_and(|((source, source_port), (target, target_port))| {
                        source_port == target_port && source.eq_ignore_ascii_case(target)
                    })
            });
    }
    let sites = headers.get_all("sec-fetch-site");
    let mut sites = sites.iter();
    if let Some(site) = sites.next() {
        return site == "same-origin" && sites.next().is_none();
    }
    // ブラウザーの情報が無い場合、Cookie だけに頼る要求は通さない。
    !headers.contains_key(header::COOKIE)
}

fn http_authority(authority: &str) -> Option<(&str, u16)> {
    let host = strip_port(authority);
    if host.is_empty() || (host.contains(':') && !host.starts_with('[')) {
        return None;
    }
    let port = match &authority[host.len()..] {
        "" => 80,
        suffix => suffix.strip_prefix(':')?.parse().ok()?,
    };
    Some((host, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_names_with_any_port() {
        let p = HostPolicy::local_only();
        for h in [
            "localhost",
            "localhost:8787",
            "127.0.0.1:5173",
            "[::1]:8787",
            "[::1]",
            "LOCALHOST",
        ] {
            assert!(p.allows(h), "{h}");
        }
        for h in [
            "evil.example",
            "evil.example:8787",
            "127.0.0.1.evil.example",
            "100.64.0.1:8787",
        ] {
            assert!(!p.allows(h), "{h}");
        }
    }

    #[test]
    fn bind_address_and_extra_names() {
        let p = HostPolicy::for_bind(
            "0.0.0.0".parse().unwrap(),
            &["100.64.0.1".into(), "fd00::1".into()],
        );
        assert!(p.allows("100.64.0.1:8787"));
        assert!(p.allows("[fd00::1]:8787"));
        assert!(!p.allows("0.0.0.0:8787"));
        let p = HostPolicy::for_bind("192.168.1.5".parse().unwrap(), &[]);
        assert!(p.allows("192.168.1.5:8787"));
    }
}
