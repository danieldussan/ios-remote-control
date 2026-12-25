//! The iPhones this agent keeps. The only writer of `agent.json`: `write_private`
//! names its temporary file by pid, so two writers in one process would clash.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use anyhow::Context;
use tokio::sync::watch;

use crate::{
    config::{self, Config, DEFAULT_ID, Entry, MAX_DEVICES, Mode},
    device::lockdown::Which,
};

#[derive(Debug)]
pub enum Error {
    Limit,
    Duplicate,
    Unknown,
    Write(anyhow::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Limit => write!(f, "no se pueden registrar más de {MAX_DEVICES} iPhone"),
            Error::Duplicate => f.write_str("ese iPhone ya está registrado"),
            Error::Unknown => f.write_str("iPhone desconocido"),
            Error::Write(error) => write!(f, "{error:#}"),
        }
    }
}

impl std::error::Error for Error {}

fn new_id(devices: &[Entry]) -> String {
    loop {
        let id = uuid::Uuid::new_v4().simple().to_string()[..8].to_owned();
        if devices.iter().all(|d| d.id != id) {
            return id;
        }
    }
}

fn write(path: &Path, config: &Config) -> anyhow::Result<()> {
    config::write_private(path, &serde_json::to_vec_pretty(config)?)
}

fn entry<'a>(config: &'a mut Config, id: &str) -> Result<&'a mut Entry, Error> {
    config
        .devices
        .iter_mut()
        .find(|d| d.id == id)
        .ok_or(Error::Unknown)
}

fn taken(config: &Config, udid: &str, but: Option<&str>) -> bool {
    config
        .devices
        .iter()
        .any(|d| d.udid.as_deref() == Some(udid) && Some(d.id.as_str()) != but)
}

pub struct Registry {
    /// `None`: kept in memory only.
    path: Option<PathBuf>,
    config: Mutex<Config>,
    changed: watch::Sender<()>,
}

impl Registry {
    /// Reads the file, migrating a 1.x one and setting a broken one aside.
    pub fn open(path: PathBuf) -> anyhow::Result<Registry> {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            // Not replaced by defaults: the file may be fine.
            Err(e) => return Err(e).context("cannot read the settings"),
        };
        let parsed = bytes.as_deref().and_then(Config::parse);
        match (&bytes, &parsed) {
            (Some(_), None) => std::fs::rename(&path, path.with_file_name("agent.bad.json"))
                .context("cannot set the broken settings aside")?,
            (Some(old), Some((_, true))) => {
                // The first one stands: after going back to 1.x it is the older, fuller one.
                let backup = path.with_file_name("agent.v1.json");
                if !backup.exists() {
                    config::write_private(&backup, old)?;
                }
            }
            _ => {}
        }
        let (mut config, old) = parsed.unwrap_or_else(|| (Config::default(), true));
        let mut save = old;
        for n in 0..config.devices.len() {
            if config.devices[n].id == DEFAULT_ID {
                config.devices[n].id = new_id(&config.devices);
                save = true;
            }
        }
        if save {
            write(&path, &config)?;
        }
        Ok(Registry::of(Some(path), config))
    }

    /// Never reads or writes a file: for the fake iPhones of a replay.
    pub fn in_memory(config: Config) -> Registry {
        Registry::of(None, config)
    }

    fn of(path: Option<PathBuf>, config: Config) -> Registry {
        Registry {
            path,
            config: Mutex::new(config),
            changed: watch::Sender::new(()),
        }
    }

    /// Told after every change.
    pub fn subscribe(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    pub fn config(&self) -> Config {
        self.config
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn list(&self) -> Vec<Entry> {
        self.config().devices
    }

    /// The iPhone on the cable that belongs to this entry.
    pub fn which(&self, id: &str) -> Which {
        let devices = self.list();
        match devices
            .iter()
            .find(|d| d.id == id)
            .and_then(|d| d.udid.clone())
        {
            Some(udid) => Which::Udid(udid),
            None => Which::Unclaimed(devices.into_iter().filter_map(|d| d.udid).collect()),
        }
    }

    /// Saves first: a change that cannot be written does not happen.
    fn change<T>(&self, edit: impl FnOnce(&mut Config) -> Result<T, Error>) -> Result<T, Error> {
        let mut current = self.config.lock().unwrap_or_else(PoisonError::into_inner);
        let mut next = current.clone();
        let done = edit(&mut next)?;
        if next != *current {
            if let Some(path) = &self.path {
                write(path, &next).map_err(Error::Write)?;
            }
            *current = next;
            self.changed.send_replace(());
        }
        Ok(done)
    }

    pub fn set_keep_activity(&self, on: bool) -> Result<(), Error> {
        self.change(|config| {
            config.keep_activity = on;
            Ok(())
        })
    }

    pub fn add(&self, udid: String, name: Option<String>) -> Result<Entry, Error> {
        self.change(|config| {
            if taken(config, &udid, None) {
                return Err(Error::Duplicate);
            }
            if config.devices.len() >= MAX_DEVICES {
                return Err(Error::Limit);
            }
            let added = Entry {
                id: new_id(&config.devices),
                udid: Some(udid),
                name,
                ..Entry::default()
            };
            config.devices.push(added.clone());
            Ok(added)
        })
    }

    pub fn rename(&self, id: &str, name: String) -> Result<Entry, Error> {
        self.change(|config| {
            let entry = entry(config, id)?;
            entry.name = Some(name);
            Ok(entry.clone())
        })
    }

    /// Removing the last one leaves one unassigned.
    pub fn remove(&self, id: &str) -> Result<(), Error> {
        self.change(|config| {
            entry(config, id)?;
            config.devices.retain(|d| d.id != id);
            if config.devices.is_empty() {
                config.devices.push(Entry {
                    id: new_id(&[]),
                    ..Entry::default()
                });
            }
            Ok(())
        })
    }

    pub fn set_auto_unlock(&self, id: &str, on: bool) -> Result<(), Error> {
        self.change(|config| {
            let entry = entry(config, id)?;
            entry.auto_unlock = on;
            entry.complete_prompts &= on;
            Ok(())
        })
    }

    pub fn set_complete_prompts(&self, id: &str, on: bool) -> Result<(), Error> {
        self.change(|config| {
            let entry = entry(config, id)?;
            entry.complete_prompts = on && entry.auto_unlock;
            Ok(())
        })
    }

    pub fn set_data_saver(&self, id: &str, on: bool) -> Result<(), Error> {
        self.change(|config| {
            entry(config, id)?.data_saver = on;
            Ok(())
        })
    }

    pub fn set_connection(
        &self,
        id: &str,
        mode: Mode,
        host: Option<String>,
        port: u16,
    ) -> Result<Entry, Error> {
        self.change(|config| {
            let entry = entry(config, id)?;
            (entry.mode, entry.host, entry.port) = (mode, host, port);
            Ok(entry.clone())
        })
    }

    /// Gives the entry its iPhone. A chosen name stays while the iPhone does.
    pub fn claim(&self, id: &str, udid: String, name: String) -> Result<Entry, Error> {
        self.change(|config| {
            if taken(config, &udid, Some(id)) {
                return Err(Error::Duplicate);
            }
            let entry = entry(config, id)?;
            if entry.udid.as_ref() != Some(&udid) || entry.name.is_none() {
                entry.name = Some(name);
            }
            entry.udid = Some(udid);
            Ok(entry.clone())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::config::{Config, Mode};

    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Dir {
            let dir = std::env::temp_dir().join(format!("iosrc-registry-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }
        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
        fn open(&self, contents: &str) -> Registry {
            std::fs::write(self.file("agent.json"), contents).unwrap();
            Registry::open(self.file("agent.json")).unwrap()
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn saved(dir: &Dir) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(dir.file("agent.json")).unwrap()).unwrap()
    }

    #[test]
    fn a_1x_file_becomes_one_iphone_once() {
        let files = [
            r#"{"mode":"usb","host":null,"port":49152,"udid":null,"name":null,"viewer_port":8766}"#,
            r#"{"mode":"auto","host":"100.1.1.1","port":50000,"udid":"0000-A","name":"Ana","viewer_port":9000}"#,
        ];
        for original in files {
            let dir = Dir::new();
            std::fs::write(dir.file("agent.json"), original).unwrap();
            assert_eq!(
                Config::load(&dir.file("agent.json")).devices[0].id,
                "default"
            );
            let entry = dir.open(original).list().remove(0);
            let old: serde_json::Value = serde_json::from_str(original).unwrap();
            let new = serde_json::to_value(&entry).unwrap();
            for field in ["mode", "host", "port", "udid", "name"] {
                assert_eq!(new[field], old[field], "{field}");
            }
            assert!(crate::config::valid_id(&entry.id) && entry.id != "default");
            assert_eq!(saved(&dir)["viewer_port"], old["viewer_port"]);
            assert_eq!(
                std::fs::read(dir.file("agent.v1.json")).unwrap(),
                original.as_bytes()
            );
            let again = Registry::open(dir.file("agent.json")).unwrap();
            assert_eq!(again.list(), [entry]);
        }
    }

    // Back to 1.x and forward again: the first backup is the one worth keeping.
    #[test]
    fn an_existing_1x_backup_is_never_overwritten() {
        let dir = Dir::new();
        dir.open(r#"{"mode":"auto","host":"first","udid":"A"}"#);
        dir.open(r#"{"mode":"auto","host":"second","udid":"A"}"#);
        let kept = std::fs::read_to_string(dir.file("agent.v1.json")).unwrap();
        assert!(kept.contains("first"), "{kept}");
    }

    // 1.x over USB used whichever iPhone was cabled, whatever UDID it had stored.
    #[test]
    fn a_1x_usb_iphone_is_left_unassigned() {
        let dir = Dir::new();
        let usb = dir.open(r#"{"mode":"usb","udid":"0000-A","name":"Ana"}"#);
        assert_eq!(usb.list()[0].udid, None);
        let dir = Dir::new();
        let auto = dir.open(r#"{"mode":"auto","host":"h","udid":"0000-A"}"#);
        assert_eq!(auto.list()[0].udid.as_deref(), Some("0000-A"));
    }

    #[test]
    fn a_missing_file_gets_an_id_that_stays() {
        let dir = Dir::new();
        let first = Registry::open(dir.file("agent.json")).unwrap().list();
        assert_ne!(first[0].id, "default");
        let again = Registry::open(dir.file("agent.json")).unwrap();
        assert_eq!(again.list(), first);
        assert!(!dir.file("agent.v1.json").exists());
    }

    #[test]
    fn a_broken_file_is_set_aside() {
        let two_alike =
            r#"{"devices":[{"id":"aaaaaaaa","udid":"U"},{"id":"bbbbbbbb","udid":"U"}]}"#;
        let bad_id = r#"{"devices":[{"id":"../x"}]}"#;
        for broken in ["{not json", two_alike, bad_id] {
            let dir = Dir::new();
            let registry = dir.open(broken);
            assert_eq!(registry.list().len(), 1);
            assert_eq!(registry.list()[0].udid, None);
            assert_eq!(
                std::fs::read(dir.file("agent.bad.json")).unwrap(),
                broken.as_bytes()
            );
        }
    }

    #[test]
    fn the_top_level_mirrors_the_first_iphone_and_is_ignored_on_load() {
        let dir = Dir::new();
        let registry = dir.open(
            r#"{"devices":[{"id":"aaaaaaaa","udid":"A"},{"id":"bbbbbbbb","udid":"B","name":"Beto"}],"udid":"stale"}"#,
        );
        assert_eq!(registry.list()[0].udid.as_deref(), Some("A"));
        let id = registry.list()[0].id.clone();
        registry.rename(&id, "Ana".into()).unwrap();
        registry
            .set_connection(&id, Mode::Auto, Some("h".into()), 5)
            .unwrap();
        let file = saved(&dir);
        for field in ["mode", "host", "port", "udid", "name"] {
            assert_eq!(file[field], file["devices"][0][field], "{field}");
        }
        registry.remove(&id).unwrap();
        assert_eq!(saved(&dir)["name"], "Beto");
    }

    #[test]
    fn limits_and_duplicates_are_refused() {
        let dir = Dir::new();
        let registry = Registry::open(dir.file("agent.json")).unwrap();
        let mut changed = registry.subscribe();
        for n in 1..10 {
            registry.add(format!("U{n}"), None).unwrap();
        }
        assert!(changed.has_changed().unwrap());
        changed.borrow_and_update();
        assert!(matches!(
            registry.add("U10".into(), None),
            Err(Error::Limit)
        ));
        let first = registry.list()[0].id.clone();
        registry.remove(&registry.list()[9].id).unwrap();
        assert!(matches!(
            registry.add("U1".into(), None),
            Err(Error::Duplicate)
        ));
        assert!(matches!(
            registry.claim(&first, "U1".into(), "x".into()),
            Err(Error::Duplicate)
        ));
        assert!(matches!(registry.remove("nope"), Err(Error::Unknown)));
    }

    #[test]
    fn removing_the_last_leaves_one_unassigned() {
        let dir = Dir::new();
        let registry = dir.open(r#"{"devices":[{"id":"aaaaaaaa","udid":"A","mode":"auto"}]}"#);
        registry.remove("aaaaaaaa").unwrap();
        let left = registry.list();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].udid, None);
        assert_ne!(left[0].id, "aaaaaaaa");
    }

    #[test]
    fn a_claim_keeps_a_chosen_name_and_tells_which_iphone_to_use() {
        let dir = Dir::new();
        let registry = Registry::open(dir.file("agent.json")).unwrap();
        let id = registry.list()[0].id.clone();
        registry.add("B".into(), None).unwrap();
        assert_eq!(registry.which(&id), Which::Unclaimed(vec!["B".into()]));
        registry.claim(&id, "A".into(), "iPhone".into()).unwrap();
        assert_eq!(registry.which(&id), Which::Udid("A".into()));
        registry.rename(&id, "Mine".into()).unwrap();
        let entry = registry.claim(&id, "A".into(), "iPhone".into()).unwrap();
        assert_eq!(entry.name.as_deref(), Some("Mine"));
        let entry = registry.claim(&id, "C".into(), "Other".into()).unwrap();
        assert_eq!(entry.name.as_deref(), Some("Other"));
    }
}
