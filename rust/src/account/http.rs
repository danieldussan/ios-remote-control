//! The calls to the sign-in server and the service. All of them block.
//! Errors never carry a token, a code or a body.

use std::{path::PathBuf, time::Duration};

use anyhow::{Context, anyhow};
use serde::Deserialize;
use serde_json::json;

use super::store::Tokens;

const ISSUER: &str = "https://api.aresbot.app";
const SERVICE: &str = "https://connect.aresbot.app/v1";
const LEASE_KEYS: &[&str] = &["MhgkdkBaFDe96l-IiFe-BOTONkyjFOTX3AjOGviwdx0"];
const LIMIT: u64 = 64 * 1024;

#[derive(Clone)]
pub struct Settings {
    pub issuer: String,
    /// The protected resource; `/session` hangs from it.
    pub service: String,
    pub keys: Vec<String>,
    pub path: PathBuf,
}

impl Settings {
    pub fn from_env() -> Settings {
        // A release build must not be pointed at another server or key.
        let over = |name: &str| {
            cfg!(debug_assertions)
                .then(|| std::env::var(name).ok())
                .flatten()
                .filter(|v| !v.is_empty())
        };
        Settings {
            issuer: over("IOSRC_ACCOUNT_ISSUER").unwrap_or_else(|| ISSUER.into()),
            service: over("IOSRC_ACCOUNT_SERVICE").unwrap_or_else(|| SERVICE.into()),
            keys: over("IOSRC_LEASE_KEYS")
                .map(|keys| keys.split(',').map(str::to_owned).collect())
                .unwrap_or_else(|| LEASE_KEYS.iter().map(|k| k.to_string()).collect()),
            path: crate::config::path().with_file_name("account.json"),
        }
    }
}

pub enum Session {
    Entitled {
        lease: String,
        contact_url: Option<String>,
    },
    NotEntitled {
        contact_url: Option<String>,
    },
    Suspended,
    Unauthorized,
    Unclear,
}

pub enum TokenError {
    /// The sign-in is over.
    Rejected,
    /// Try again another time.
    Unclear(anyhow::Error),
}

#[derive(Deserialize)]
struct SessionReply {
    entitled: bool,
    lease: Option<String>,
    contact_url: Option<String>,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .user_agent(concat!("ares-connect/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn read(
    reply: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> anyhow::Result<(u16, String)> {
    let mut reply = reply.context("the server cannot be reached")?;
    let body = reply
        .body_mut()
        .with_config()
        .limit(LIMIT)
        .read_to_string()
        .context("unreadable answer")?;
    Ok((reply.status().as_u16(), body))
}

pub fn session(settings: &Settings, access_token: &str) -> Session {
    let reply = agent()
        .get(format!("{}/session", settings.service))
        .header("Authorization", format!("Bearer {access_token}"))
        .call();
    let Ok((status, body)) = read(reply) else {
        return Session::Unclear;
    };
    match status {
        200 => match serde_json::from_str::<SessionReply>(&body) {
            Ok(SessionReply {
                entitled: true,
                lease: Some(lease),
                contact_url,
            }) => Session::Entitled { lease, contact_url },
            Ok(SessionReply {
                entitled: false,
                contact_url,
                ..
            }) => Session::NotEntitled { contact_url },
            _ => Session::Unclear,
        },
        401 => Session::Unauthorized,
        403 if body.contains("org_suspended") => Session::Suspended,
        _ => Session::Unclear,
    }
}

/// The id of a new public client.
pub fn register(settings: &Settings, redirect_uri: &str) -> anyhow::Result<String> {
    let request = json!({
        "client_name": "Ares Connect",
        "redirect_uris": [redirect_uri],
        "token_endpoint_auth_method": "none",
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
    });
    let reply = agent()
        .post(format!("{}/oauth/register", settings.issuer))
        .header("Content-Type", "application/json")
        .send(request.to_string());
    let (status, body) = read(reply)?;
    serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .filter(|_| matches!(status, 200 | 201))
        .and_then(|v| v["client_id"].as_str().map(str::to_owned))
        .ok_or_else(|| anyhow!("registration refused (HTTP {status})"))
}

pub fn token(
    settings: &Settings,
    client_id: &str,
    grant: &[(&str, &str)],
    now: u64,
) -> Result<Tokens, TokenError> {
    let mut form = grant.to_vec();
    form.push(("client_id", client_id));
    form.push(("resource", &settings.service));
    let reply = agent()
        .post(format!("{}/oauth/token", settings.issuer))
        .send_form(form);
    let (status, body) = read(reply).map_err(TokenError::Unclear)?;
    if status == 200
        && let Ok(reply) = serde_json::from_str::<TokenReply>(&body)
    {
        return Ok(Tokens {
            client_id: client_id.to_owned(),
            access_token: reply.access_token,
            refresh_token: reply.refresh_token,
            access_expires: now.saturating_add(reply.expires_in),
        });
    }
    let code = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v["error"].as_str().map(str::to_owned));
    match code.as_deref() {
        Some("invalid_grant" | "invalid_client" | "invalid_target") if status < 500 => {
            Err(TokenError::Rejected)
        }
        _ => Err(TokenError::Unclear(anyhow!(
            "the token was not issued (HTTP {status})"
        ))),
    }
}

pub fn revoke(settings: &Settings, tokens: &Tokens) {
    let _ = agent()
        .post(format!("{}/oauth/revoke", settings.issuer))
        .send_form([
            ("token", tokens.refresh_token.as_str()),
            ("client_id", tokens.client_id.as_str()),
        ]);
}
