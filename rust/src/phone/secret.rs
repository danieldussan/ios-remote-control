//! Secrets live in the app: it asks its owner and types them. Values never come here.

use std::time::Duration;

use anyhow::{anyhow, bail};
use serde_json::Value;

use super::Phone;
use crate::viewer_client::http;

const NO_APP: &str = "abre la app Ares Connect: ella guarda y escribe las claves";
const LIST_WITHIN: Duration = Duration::from_secs(5);
/// Covers the approval, the key store and the typing.
const TYPE_WITHIN: Duration = Duration::from_secs(140);

impl Phone {
    /// Without a body it is a `GET`.
    async fn ask_app(
        &self,
        route: &str,
        body: Option<Value>,
        within: Duration,
    ) -> anyhow::Result<Value> {
        let url = format!("{}{route}", self.agent_url);
        let key_path = self.config_path.with_file_name("access.key");
        let key = std::fs::read_to_string(key_path).map_err(|_| anyhow!(NO_APP))?;
        let cookie = format!("iosrc_auth={}", key.trim());
        let (ok, text) = tokio::task::spawn_blocking(move || {
            // An error status is an answer too: its `detail` is read.
            let http = http(within);
            let mut reply = match body {
                Some(body) => http
                    .post(url)
                    .config()
                    .http_status_as_error(false)
                    .build()
                    .header("Cookie", cookie)
                    .header("Content-Type", "application/json")
                    .send(body.to_string())?,
                None => http
                    .get(url)
                    .config()
                    .http_status_as_error(false)
                    .build()
                    .header("Cookie", cookie)
                    .call()?,
            };
            let ok = reply.status().is_success();
            Ok::<_, ureq::Error>((ok, reply.body_mut().read_to_string()?))
        })
        .await?
        .map_err(|_| anyhow!(NO_APP))?;
        let answer: Value = serde_json::from_str(&text).map_err(|_| anyhow!(NO_APP))?;
        if !ok {
            bail!("{}", answer["detail"].as_str().unwrap_or(NO_APP));
        }
        Ok(answer)
    }

    pub async fn secret_names(&self) -> anyhow::Result<Vec<String>> {
        let mut answer = self.ask_app("/api/secrets", None, LIST_WITHIN).await?;
        serde_json::from_value(answer["names"].take()).map_err(|_| anyhow!(NO_APP))
    }

    pub async fn type_secret(&self, name: &str) -> anyhow::Result<()> {
        let body = serde_json::json!({ "name": name });
        self.ask_app("/api/secret/type", Some(body), TYPE_WITHIN)
            .await
            .map(drop)
    }
}
