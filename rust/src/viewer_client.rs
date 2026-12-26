//! Input through the viewer of the running app.
//!
//! iOS only takes touches while a video stream is open, and opening another one
//! cuts the app's. When the app is streaming, events are sent to it instead.

use std::{path::Path, time::Duration};

use anyhow::{Context, anyhow};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{device::arrival::QUEUED_WITHIN, stats::Reason};

const STATUS_WITHIN: Duration = Duration::from_secs(5);
/// Above any picture of a screen.
const PICTURE_LIMIT: u64 = 64 << 20;
/// The app may have to open the video stream before it can send the input.
const INPUT_WITHIN: Duration = Duration::from_secs(25);

/// What the app says of one iPhone.
#[derive(Deserialize)]
pub(crate) struct Seen {
    #[serde(default)]
    id: String,
    pub(crate) stage: String,
    #[serde(default)]
    link_down: bool,
    pub(crate) busy: Option<String>,
    pub(crate) locked: Option<bool>,
    pub(crate) model: Option<String>,
    viewer_port: Option<u16>,
    viewer_token: Option<String>,
}

impl Seen {
    pub(crate) fn connected(&self) -> bool {
        self.stage == "streaming" && !self.link_down
    }
}

#[derive(Deserialize)]
pub(crate) struct Status {
    /// Absent in a 1.x app, which has one iPhone, at the top level.
    devices: Option<Vec<Seen>>,
    #[serde(flatten)]
    top: Seen,
}

impl Status {
    /// A 2.0 app: it says which iPhones it has.
    pub(crate) fn lists(&self) -> bool {
        self.devices.is_some()
    }

    /// The iPhone `id`. `alone` says it is the only one registered here: only
    /// then is the iPhone of a 1.x app known to be it.
    pub(crate) fn of(&self, id: &str, alone: bool) -> Option<&Seen> {
        match &self.devices {
            Some(devices) => devices.iter().find(|d| d.id == id),
            None => alone.then_some(&self.top),
        }
    }
}

/// `None` if no app answers.
pub(crate) async fn status(agent_url: &str, key_path: &Path) -> Option<Status> {
    let url = format!("{agent_url}/api/status");
    let key = std::fs::read_to_string(key_path).ok()?;
    let cookie = format!("iosrc_auth={}", key.trim());
    let client = http(STATUS_WITHIN);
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
    serde_json::from_str(&body).ok()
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
    /// The app's viewer of the iPhone `id`, or `None` if the app is not streaming it.
    pub async fn find(agent_url: &str, key_path: &Path, id: &str, alone: bool) -> Option<Viewer> {
        let status = status(agent_url, key_path).await?;
        let seen = status.of(id, alone)?;
        if seen.stage != "streaming" {
            return None;
        }
        let path = match status.devices {
            Some(_) => format!("/d/{id}"),
            None => String::new(),
        };
        Some(Viewer {
            http: http(INPUT_WITHIN),
            base: format!("http://127.0.0.1:{}{path}", seen.viewer_port?),
            cookie: format!("iosrc={}", seen.viewer_token.as_ref()?),
        })
    }

    /// The screen as the app takes it. `None` when this app cannot give it, an error
    /// when the iPhone stopped sending: that one must not be tried again.
    /// `full`: as the iPhone encodes it, never from its video.
    pub async fn still(&self, full: bool) -> anyhow::Result<Option<Vec<u8>>> {
        let viewer = self.clone();
        let query = if full { "?full=1" } else { "" };
        let answer = tokio::task::spawn_blocking(move || {
            http(QUEUED_WITHIN)
                .get(format!("{}/still{query}", viewer.base))
                .header("Cookie", &viewer.cookie)
                .call()?
                .body_mut()
                .with_config()
                .limit(PICTURE_LIMIT)
                .read_to_vec()
        })
        .await
        .context("viewer request")?;
        match answer {
            Ok(image) => Ok(Some(image)),
            Err(ureq::Error::StatusCode(504) | ureq::Error::Timeout(_)) => {
                Err(Reason::Stalled.into())
            }
            Err(_) => Ok(None),
        }
    }

    async fn post(&self, route: &'static str, body: Value) -> anyhow::Result<()> {
        let viewer = self.clone();
        tokio::task::spawn_blocking(move || {
            viewer
                .http
                .post(format!("{}{route}", viewer.base))
                .header("Cookie", &viewer.cookie)
                .header("Content-Type", "application/json")
                // This process holds the iPhone's lock: the app must not take it for a person.
                .header("x-ares-actor", "ai")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_whose_link_dropped_is_not_connected() {
        let seen = |link_down: &str| {
            let text = format!(r#"{{"stage":"streaming"{link_down}}}"#);
            serde_json::from_str::<Seen>(&text).unwrap().connected()
        };
        assert!(seen(""));
        assert!(!seen(r#","link_down":true"#));
    }
}
