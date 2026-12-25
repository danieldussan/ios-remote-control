//! The registered iPhones: which one a call means, and its `Phone`.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::bail;

use crate::{
    config::{self, Config, Entry},
    device::model,
    phone::Phone,
    viewer_client,
};

const DEFAULT_AGENT_URL: &str = "http://127.0.0.1:8765";

/// `connected`, `busy` and `locked` are `null` while no app can tell.
#[derive(serde::Serialize)]
pub struct Listed {
    id: String,
    name: Option<String>,
    /// "iPhone" or "iPad"; `null` while no app can tell.
    kind: Option<&'static str>,
    connected: Option<bool>,
    busy: Option<String>,
    locked: Option<bool>,
}

/// Reads the settings on each call: the app changes them while this runs.
pub struct Phones {
    config_path: PathBuf,
    agent_url: String,
    open: Mutex<HashMap<String, Arc<Phone>>>,
    /// The settings file has been there while this process ran.
    seen: AtomicBool,
}

fn named<'a>(devices: impl IntoIterator<Item = &'a Entry>) -> String {
    let each: Vec<String> = devices
        .into_iter()
        .map(|d| format!("{} ({})", d.name.as_deref().unwrap_or("iPhone"), d.id))
        .collect();
    each.join(", ")
}

/// An id, or a name that only one has. Never a guess.
fn choose<'a>(devices: &'a [Entry], asked: Option<&str>) -> anyhow::Result<&'a Entry> {
    let Some(asked) = asked else {
        match devices {
            [only] => return Ok(only),
            _ => bail!("hay varios iPhone, indica device: {}", named(devices)),
        }
    };
    if let Some(entry) = devices.iter().find(|d| d.id == asked) {
        return Ok(entry);
    }
    let wanted = asked.to_lowercase();
    let matches: Vec<&Entry> = devices
        .iter()
        .filter(|d| d.name.as_ref().is_some_and(|n| n.to_lowercase() == wanted))
        .collect();
    match matches.as_slice() {
        [one] => Ok(one),
        [] => bail!("no hay ningún iPhone \"{asked}\": {}", named(devices)),
        _ => bail!(
            "varios iPhone se llaman \"{asked}\", usa el id: {}",
            named(matches.iter().copied())
        ),
    }
}

impl Phones {
    pub fn new(config_path: PathBuf, agent_url: impl Into<String>) -> Phones {
        Phones {
            config_path,
            agent_url: agent_url.into(),
            open: Mutex::default(),
            seen: AtomicBool::new(false),
        }
    }

    pub fn from_env() -> Phones {
        let url = std::env::var("IOSRC_AGENT_URL").unwrap_or_else(|_| DEFAULT_AGENT_URL.into());
        Phones::new(config::path(), url)
    }

    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    /// The settings, never the defaults in place of a file that was there.
    fn config(&self) -> anyhow::Result<Config> {
        if self.config_path.exists() {
            self.seen.store(true, Ordering::Relaxed);
        } else if self.seen.load(Ordering::Relaxed) {
            bail!("la configuración de Ares Connect ha desaparecido: abre la app");
        }
        Config::read(&self.config_path)
    }

    /// Refuses an iPhone that the running app does not have.
    pub async fn listed_by_app(&self, id: &str) -> anyhow::Result<()> {
        let key_path = self.config_path.with_file_name("access.key");
        let status = viewer_client::status(&self.agent_url, &key_path).await;
        let alone = self.config()?.devices.len() == 1;
        // A 1.x app lists none: with one iPhone here, it is that one.
        if status.is_some_and(|s| s.lists() && s.of(id, alone).is_none()) {
            bail!("la app no tiene ese iPhone: usa list_devices");
        }
        Ok(())
    }

    pub fn get(&self, asked: Option<&str>) -> anyhow::Result<Arc<Phone>> {
        let config = self.config()?;
        let id = &choose(&config.devices, asked)?.id;
        Ok(self.phone(&config, id))
    }

    /// For what concerns no iPhone in particular.
    pub fn any(&self) -> Arc<Phone> {
        let config = Config::load(&self.config_path);
        self.phone(&config, &config.first().id)
    }

    fn phone(&self, config: &Config, id: &str) -> Arc<Phone> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.retain(|id, _| config.devices.iter().any(|d| &d.id == id));
        let phone = open
            .entry(id.into())
            .or_insert_with(|| Arc::new(Phone::new(self.config_path.clone(), &self.agent_url, id)));
        phone.clone()
    }

    pub async fn list(&self) -> anyhow::Result<Vec<Listed>> {
        let key_path = self.config_path.with_file_name("access.key");
        let status = viewer_client::status(&self.agent_url, &key_path).await;
        let devices = self.config()?.devices;
        let alone = devices.len() == 1;
        let listed = devices
            .into_iter()
            .map(|entry| {
                let seen = status.as_ref().and_then(|s| s.of(&entry.id, alone));
                Listed {
                    connected: seen.map(viewer_client::Seen::connected),
                    busy: seen.and_then(|s| s.busy.clone()),
                    locked: seen.and_then(|s| s.locked),
                    kind: seen
                        .and_then(|s| s.model.as_deref())
                        .map(|m| model::kind(Some(m))),
                    id: entry.id,
                    name: entry.name,
                }
            })
            .collect();
        Ok(listed)
    }

    /// The `ProductType` of the iPhone or iPad `id`, as the app says it.
    pub async fn model(&self, id: &str) -> Option<String> {
        let key_path = self.config_path.with_file_name("access.key");
        let status = viewer_client::status(&self.agent_url, &key_path).await?;
        let alone = self.config().ok()?.devices.len() == 1;
        status.of(id, alone)?.model.clone()
    }

    /// Drops every tunnel, after whatever is using it has finished.
    pub async fn close(&self) {
        let open: Vec<_> = {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            open.drain().map(|(_, phone)| phone).collect()
        };
        for phone in open {
            phone.close().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_that_went_missing_or_broke_are_not_one_default_iphone() {
        let dir = std::env::temp_dir().join(format!("iosrc-phones-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("agent.json");
        let phones = Phones::new(path.clone(), "http://127.0.0.1:9");
        std::fs::write(&path, r#"{"devices":[{"id":"aaaaaaaa"}]}"#).unwrap();
        assert!(phones.get(None).is_ok());
        std::fs::remove_file(&path).unwrap();
        assert!(phones.get(None).is_err());
        std::fs::write(&path, "{not json").unwrap();
        assert!(phones.get(None).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
