//! Secrets live in the app: it asks its owner and types them. Values never come here.

use std::time::Duration;

use anyhow::{anyhow, bail};
use serde_json::Value;

use super::{Phone, app::NO_APP};
use crate::config::Config;

const OLD_APP: &str = "actualiza la app Ares Connect: esta versión no sabe en qué iPhone escribir";
const LIST_WITHIN: Duration = Duration::from_secs(5);
/// Covers the approval, the key store and the typing.
const TYPE_WITHIN: Duration = Duration::from_secs(140);

impl Phone {
    pub async fn secret_names(&self) -> anyhow::Result<Vec<String>> {
        let mut answer = self.ask_app("/api/secrets", None, LIST_WITHIN).await?;
        serde_json::from_value(answer["names"].take()).map_err(|_| anyhow!(NO_APP))
    }

    /// `true` when the value went through the pasteboard, so it may not have landed.
    pub async fn type_secret(&self, name: &str) -> anyhow::Result<bool> {
        // A 1.x app ignores `device` and would type on its own iPhone.
        if Config::read(&self.config_path)?.devices.len() > 1 {
            let status = self.ask_app("/api/status", None, LIST_WITHIN).await?;
            let knows = |devices: &Vec<Value>| devices.iter().any(|d| d["id"] == self.id.as_str());
            if !status["devices"].as_array().is_some_and(knows) {
                bail!(OLD_APP);
            }
        }
        let body = serde_json::json!({ "name": name, "device": self.id });
        self.ask_app("/api/secret/type", Some(body), TYPE_WITHIN)
            .await
            .map(|answer| answer["pasted"] == true)
    }
}
