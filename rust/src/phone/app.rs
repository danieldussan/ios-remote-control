//! Talking to the running Ares Connect app.

use std::time::{Duration, Instant};

use anyhow::anyhow;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

use super::Phone;
use crate::agent::VAULT_TIMEOUT;

pub(super) const NO_APP: &str = "abre la app Ares Connect: ella guarda y escribe las claves";
/// A note for the activity log must not slow the tool down.
const NOTE_WITHIN: Duration = Duration::from_secs(2);
/// What the app accepts as the name of an app.
const APP_LIMIT: usize = 64;
const NO_ANSWER: &str =
    "la app Ares Connect no respondió a tiempo: toma otra captura antes de repetir la acción";
/// Longer than the app may wait for the key store, then waking it, typing the PIN and
/// waiting for it to open.
const UNLOCK_WITHIN: Duration = VAULT_TIMEOUT.saturating_add(Duration::from_secs(60));

/// No connection to the app: nobody is there.
#[derive(Debug)]
struct Unreached;

impl std::fmt::Display for Unreached {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(NO_APP)
    }
}

impl std::error::Error for Unreached {}

/// The app answered, and said no.
#[derive(Debug)]
struct Refusal {
    code: String,
    detail: String,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for Refusal {}

impl Phone {
    /// Without a body it is a `GET`. Async down to the socket: dropping this closes the
    /// connection, which is how the app learns that nobody waits any more.
    pub(super) async fn ask_app(
        &self,
        route: &str,
        body: Option<Value>,
        within: Duration,
    ) -> anyhow::Result<Value> {
        let key_path = self.config_path.with_file_name("access.key");
        let key = std::fs::read_to_string(key_path).map_err(|_| Unreached)?;
        let host = self.agent_url.strip_prefix("http://").ok_or(Unreached)?;
        let host = host.trim_end_matches('/');
        let (method, body) = match body {
            Some(body) => ("POST", body.to_string()),
            None => ("GET", String::new()),
        };
        // What types is only called holding the iPhone's lock: the app must not take it again.
        let request = format!(
            "{method} {route} HTTP/1.1\r\nHost: {host}\r\nCookie: iosrc_auth={}\r\n\
             x-ares-actor: ai\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            key.trim(),
            body.len(),
        );
        // ponytail: enough for our own agent, which sends the whole body and closes.
        let asked = Instant::now();
        let Ok(Ok(mut stream)) = timeout(within, TcpStream::connect(host)).await else {
            return Err(Unreached.into());
        };
        let exchange = async {
            stream.write_all(request.as_bytes()).await?;
            let mut reply = String::new();
            stream.read_to_string(&mut reply).await?;
            Ok::<_, std::io::Error>(reply)
        };
        let reply = timeout(within.saturating_sub(asked.elapsed()), exchange)
            .await
            .map_err(|_| anyhow!(NO_ANSWER))?
            .map_err(|_| anyhow!(NO_APP))?;
        // An error status is an answer too: its `detail` is read.
        let (head, text) = reply
            .split_once("\r\n\r\n")
            .ok_or_else(|| anyhow!(NO_APP))?;
        let ok = head
            .split(' ')
            .nth(1)
            .is_some_and(|status| status.starts_with('2'));
        let answer: Value = serde_json::from_str(text).map_err(|_| anyhow!(NO_APP))?;
        if !ok {
            let text = |key: &str, or: &str| answer[key].as_str().unwrap_or(or).to_owned();
            return Err(Refusal {
                code: text("code", ""),
                detail: text("detail", NO_APP),
            }
            .into());
        }
        Ok(answer)
    }

    /// Asks the app to unlock it. Whether it was locked; `None` when the app cannot
    /// say, and then the tool acts as if nobody had asked.
    pub async fn ensure_unlocked(&self) -> anyhow::Result<Option<bool>> {
        self.unlock_within(UNLOCK_WITHIN).await
    }

    /// Asks the app to type the PIN in the prompt on screen. Every refusal is an error.
    pub async fn complete_passcode(&self) -> anyhow::Result<()> {
        let route = format!("/api/devices/{}/prompt", self.id);
        // It may wait 30 s for the owner first.
        let within = UNLOCK_WITHIN + Duration::from_secs(30);
        self.ask_app(&route, Some(json!({})), within).await?;
        Ok(())
    }

    async fn unlock_within(&self, within: Duration) -> anyhow::Result<Option<bool>> {
        let route = format!("/api/devices/{}/unlock", self.id);
        match self.ask_app(&route, Some(json!({})), within).await {
            Ok(answer) => Ok(answer["was_locked"].as_bool()),
            Err(error) if error.is::<Unreached>() => Ok(None),
            Err(error) => match error.downcast_ref::<Refusal>() {
                Some(refusal) if matches!(&*refusal.code, "lock_unknown" | "not_connected") => {
                    Ok(None)
                }
                _ => Err(error),
            },
        }
    }

    /// For the app's activity log; a failure changes nothing.
    async fn note(&self, entry: Value) {
        let route = format!("/api/devices/{}/activity", self.id);
        let _ = self.ask_app(&route, Some(entry), NOTE_WITHIN).await;
    }

    /// Named as the last `list_apps` did, else by its bundle id.
    pub async fn note_launch(&self, bundle_id: &str) {
        let name = self
            .names
            .lock()
            .ok()
            .and_then(|names| names.get(bundle_id).cloned());
        let app: String = name
            .unwrap_or_else(|| bundle_id.into())
            .chars()
            .take(APP_LIMIT)
            .collect();
        self.note(json!({ "kind": "app_opened", "app": app })).await;
    }

    pub async fn note_moved(&self) {
        self.note(json!({ "kind": "apps_moved" })).await;
    }
}

#[cfg(test)]
mod tests {
    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn only_an_app_that_cannot_be_reached_lets_the_tool_act() {
        let dir = std::env::temp_dir().join(format!("iosrc-app-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("access.key"), "key").unwrap();
        // It takes the connection and never answers, as while the key store asks.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let phone = Phone::new(dir.join("agent.json"), &url, "a1b2c3d4");
        let within = Duration::from_millis(300);
        assert!(phone.unlock_within(within).await.is_err());
        drop(listener);
        assert_eq!(phone.unlock_within(within).await.unwrap(), None);
        // The app waits this long for the key store before it even starts.
        assert!(UNLOCK_WITHIN > VAULT_TIMEOUT);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
