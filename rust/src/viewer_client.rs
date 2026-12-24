//! Input through the viewer of the running app.
//!
//! iOS only takes touches while a video stream is open, and opening another one
//! cuts the app's. When the app is streaming, events are sent to it instead.

use std::{path::Path, time::Duration};

use anyhow::{Context, anyhow};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Status {
    stage: String,
    viewer_port: Option<u16>,
    viewer_token: Option<String>,
}

/// Everything is local: an environment proxy must never see the cookie.
pub(crate) fn http(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_global(Some(timeout))
        .build()
        .into()
}

#[derive(Clone)]
pub struct Viewer {
    http: ureq::Agent,
    base: String,
    cookie: String,
}

impl Viewer {
    /// The app's viewer, or `None` if no app is streaming.
    pub async fn find(agent_url: &str, key_path: &Path) -> Option<Viewer> {
        let url = format!("{agent_url}/api/status");
        let key = std::fs::read_to_string(key_path).ok()?;
        let cookie = format!("iosrc_auth={}", key.trim());
        let http = http(Duration::from_secs(5));
        let client = http.clone();
        let body = tokio::task::spawn_blocking(move || {
            client
                .get(&url)
                .header("Cookie", &cookie)
                .call()?
                .body_mut()
                .read_to_string()
        })
        .await
        .ok()?
        .ok()?;
        let status: Status = serde_json::from_str(&body).ok()?;
        if status.stage != "streaming" {
            return None;
        }
        Some(Viewer {
            http,
            base: format!("http://127.0.0.1:{}", status.viewer_port?),
            cookie: format!("iosrc={}", status.viewer_token?),
        })
    }

    async fn post(&self, route: &'static str, body: Value) -> anyhow::Result<()> {
        let viewer = self.clone();
        tokio::task::spawn_blocking(move || {
            viewer
                .http
                .post(format!("{}{route}", viewer.base))
                .header("Cookie", &viewer.cookie)
                .header("Content-Type", "application/json")
                .send(body.to_string())
                .map(drop)
        })
        .await
        .context("viewer request")?
        .map_err(|e| anyhow!("app viewer {route}: {e}"))
    }

    /// `kind` is `contact`, `release` or `tap`.
    pub async fn touch(&self, kind: &str, x: u16, y: u16) -> anyhow::Result<()> {
        self.post("/touch", json!({"type": kind, "x": x, "y": y}))
            .await
    }

    pub async fn keys(&self, usages: &[u8]) -> anyhow::Result<()> {
        self.post("/key", json!({ "usages": usages })).await
    }

    pub async fn button(&self, name: &str) -> anyhow::Result<()> {
        self.post("/button", json!({ "name": name })).await
    }

    pub async fn clipboard(&self, text: &str) -> anyhow::Result<()> {
        self.post("/clipboard", json!({ "text": text })).await
    }
}
