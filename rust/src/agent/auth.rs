//! The panel is public; whatever controls the iPhone needs the access key,
//! sent as a cookie.

use std::{path::Path, sync::Arc};

use anyhow::Context;
use axum::{
    extract::{Request, State, WebSocketUpgrade, ws},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use super::api::{Api, error};
use crate::{config, viewer::http::same};

pub const COOKIE: &str = "iosrc_auth";
const WS_UNAUTHORIZED: u16 = 4401;

/// Created once: the desktop app and the MCP read it from disk.
pub fn ensure_access_key(config_path: &Path) -> anyhow::Result<String> {
    let path = config_path.with_file_name("access.key");
    if let Ok(key) = std::fs::read_to_string(&path) {
        let key = key.trim();
        if key.len() >= 24 {
            return Ok(key.to_string());
        }
    }
    let random = crate::viewer::random_token;
    let key = format!("{}{}", random(), random());
    config::write_private(&path, key.as_bytes()).context("cannot create the access key")?;
    Ok(key)
}

pub fn set_cookie(key: &str, request: &HeaderMap) -> String {
    let https = request
        .get("x-forwarded-proto")
        .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"https"));
    let secure = if https { "; Secure" } else { "" };
    format!("{COOKIE}={key}; Path=/; HttpOnly; SameSite=Lax; Max-Age=31536000{secure}")
}

fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

/// Whether a page served from somewhere else sent this. `SameSite` ignores the
/// port, so the cookie alone does not tell. Programs send no `Origin`.
fn foreign(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return false;
    };
    let from = origin
        .to_str()
        .ok()
        .and_then(|o| Some(o.split_once("://")?.1));
    let to = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    !matches!((from, to), (Some(from), Some(to)) if from.eq_ignore_ascii_case(to))
}

/// The same address without `key`, if the query carries the right one.
fn login_redirect(path: &str, query: &str, key: &str) -> Option<String> {
    let mut valid = false;
    let rest: Vec<&str> = query
        .split('&')
        .filter(|pair| match pair.strip_prefix("key=") {
            Some(value) => {
                valid |= same(value, key);
                false
            }
            None => !pair.is_empty(),
        })
        .collect();
    let separator = if rest.is_empty() { "" } else { "?" };
    // A path starting with `//` would leave this origin.
    let path = format!("/{}", path.trim_start_matches(['/', '\\']));
    valid.then(|| format!("{path}{separator}{}", rest.join("&")))
}

pub async fn guard(State(api): State<Arc<Api>>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_string();
    let control = path.starts_with("/api") || path.starts_with("/ws");
    if !control
        && let Some(location) =
            login_redirect(&path, request.uri().query().unwrap_or_default(), &api.key)
    {
        let cookie = set_cookie(&api.key, request.headers());
        return (
            StatusCode::FOUND,
            [(header::LOCATION, location), (header::SET_COOKIE, cookie)],
        )
            .into_response();
    }
    let socket = matches!(path.as_str(), "/ws" | "/ws/decoder");
    let acts = !matches!(*request.method(), Method::GET | Method::HEAD) || socket;
    if control && acts && foreign(request.headers()) {
        return error(StatusCode::FORBIDDEN, "origin");
    }
    if control
        && path != "/api/auth/login"
        && path != "/api/version"
        && !cookie(request.headers()).is_some_and(|value| same(value, &api.key))
    {
        if socket {
            return refuse_socket(request).await;
        }
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    next.run(request).await
}

/// The panel tells a bad key from a dead agent by this close code.
async fn refuse_socket(request: Request) -> Response {
    use axum::extract::FromRequestParts;
    let (mut parts, _) = request.into_parts();
    match WebSocketUpgrade::from_request_parts(&mut parts, &()).await {
        Ok(upgrade) => upgrade.on_upgrade(async |mut socket| {
            let close = ws::CloseFrame {
                code: WS_UNAUTHORIZED,
                reason: "unauthorized".into(),
            };
            let _ = socket.send(ws::Message::Close(Some(close))).await;
        }),
        Err(_) => error(StatusCode::UNAUTHORIZED, "unauthorized"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_key_redirects_and_it_is_stripped() {
        let redirect = |path, query| login_redirect(path, query, "secret");
        assert_eq!(redirect("/", "key=secret&x=1").as_deref(), Some("/?x=1"));
        assert_eq!(redirect("/a", "key=secret").as_deref(), Some("/a"));
        assert_eq!(redirect("//evil", "key=secret").as_deref(), Some("/evil"));
        assert_eq!(redirect("/", "key=wrong"), None);
        assert_eq!(redirect("/", "x=1"), None);
    }

    #[test]
    fn the_cookie_is_secure_only_behind_https() {
        let mut headers = HeaderMap::new();
        assert!(!set_cookie("k", &headers).contains("Secure"));
        headers.insert("x-forwarded-proto", "HTTPS".parse().unwrap());
        assert!(set_cookie("k", &headers).ends_with("; Secure"));
    }

    #[test]
    fn the_access_key_is_created_once_and_private() {
        let dir = std::env::temp_dir().join(format!("iosrc-key-{}", std::process::id()));
        let config = dir.join("agent.json");
        let key = ensure_access_key(&config).unwrap();
        assert!(key.len() >= 32);
        assert_eq!(ensure_access_key(&config).unwrap(), key);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("access.key"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
