//! `agent.json` and the files next to it, shared with the Python agent.

mod folder;

use std::{
    collections::HashSet,
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::Context;
use serde::{Deserialize, Serialize};

const FOLDER: &str = "ares-connect";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Usb,
    Network,
    /// USB when there is a cable, the network otherwise.
    Auto,
}

pub const MAX_DEVICES: usize = 10;
/// The id of a file not migrated yet: only `serve` gives an entry a real one.
pub const DEFAULT_ID: &str = "default";
pub const DEFAULT_PORT: u16 = 49152;
const DEFAULT_VIEWER_PORT: u16 = 8766;

/// One iPhone.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub name: Option<String>,
    /// `None`: unassigned, takes the first iPhone on the cable that no other entry has.
    pub udid: Option<String>,
    pub mode: Mode,
    pub host: Option<String>,
    pub port: u16,
    /// Unlock it with its PIN, which is in the key store and nowhere else.
    pub auto_unlock: bool,
    /// Type that PIN in the passcode prompts of apps too. Never without `auto_unlock`.
    pub complete_prompts: bool,
    /// Take no picture of it unless a person asks. Not the viewer's light mode.
    pub data_saver: bool,
}

impl Default for Entry {
    fn default() -> Self {
        Entry {
            id: DEFAULT_ID.into(),
            name: None,
            udid: None,
            mode: Mode::Usb,
            host: None,
            port: DEFAULT_PORT,
            auto_unlock: false,
            complete_prompts: false,
            data_saver: false,
        }
    }
}

/// Ids become file names: nothing else is accepted.
pub fn valid_id(id: &str) -> bool {
    id == DEFAULT_ID
        || (id.len() == 8 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub viewer_port: u16,
    /// Never empty.
    pub devices: Vec<Entry>,
    /// Whether the activity log is written to disk.
    pub keep_activity: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            viewer_port: DEFAULT_VIEWER_PORT,
            devices: vec![Entry::default()],
            keep_activity: false,
        }
    }
}

/// The file as read: `devices`, or the single iPhone of 1.x at the top level.
#[derive(Deserialize)]
struct Raw {
    viewer_port: Option<u16>,
    devices: Option<Vec<Entry>>,
    #[serde(default)]
    keep_activity: bool,
    #[serde(flatten)]
    old: Entry,
}

/// The file as written: the top level repeats the first iPhone, for 1.x readers.
#[derive(Serialize)]
struct Stored<'a> {
    viewer_port: u16,
    keep_activity: bool,
    devices: &'a [Entry],
    mode: &'a Mode,
    host: &'a Option<String>,
    port: u16,
    udid: &'a Option<String>,
    name: &'a Option<String>,
}

impl Serialize for Config {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let first = self.first();
        Stored {
            viewer_port: self.viewer_port,
            keep_activity: self.keep_activity,
            devices: &self.devices,
            mode: &first.mode,
            host: &first.host,
            port: first.port,
            udid: &first.udid,
            name: &first.name,
        }
        .serialize(serializer)
    }
}

/// At most 10, with ids and UDIDs that do not repeat and one unassigned.
fn valid(devices: &[Entry]) -> bool {
    let mut ids = HashSet::new();
    let mut udids = HashSet::new();
    devices.len() <= MAX_DEVICES
        && devices
            .iter()
            .all(|d| valid_id(&d.id) && ids.insert(&d.id) && udids.insert(&d.udid))
}

impl Config {
    /// `None` when the file cannot be used. The flag says it is of 1.x.
    pub(crate) fn parse(bytes: &[u8]) -> Option<(Config, bool)> {
        let raw: Raw = serde_json::from_slice(bytes).ok()?;
        let old = raw.devices.is_none();
        let mut devices = raw.devices.unwrap_or_else(|| {
            let mut only = Entry {
                id: DEFAULT_ID.into(),
                ..raw.old
            };
            // 1.x over USB used whichever iPhone was cabled, whatever UDID it had stored.
            if only.mode == Mode::Usb {
                only.udid = None;
            }
            vec![only]
        });
        if devices.is_empty() {
            devices.push(Entry::default());
        }
        let config = Config {
            viewer_port: raw.viewer_port.unwrap_or(DEFAULT_VIEWER_PORT),
            devices,
            keep_activity: raw.keep_activity,
        };
        valid(&config.devices).then_some((config, old))
    }

    /// A missing or unreadable file means the defaults, as in Python. Never writes.
    pub fn load(path: &Path) -> Config {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| Config::parse(&bytes))
            .map(|(config, _)| config)
            .unwrap_or_default()
    }

    /// For the MCP, which acts on what it reads: the defaults only stand for a file
    /// that never existed, never for one that is gone, broken or unreadable.
    pub fn read(path: &Path) -> anyhow::Result<Config> {
        let unusable = || {
            anyhow::anyhow!(
                "no se pudo leer la configuración de Ares Connect: abre la app y vuelve a intentarlo"
            )
        };
        match std::fs::read(path) {
            Ok(bytes) => Config::parse(&bytes)
                .map(|(config, _)| config)
                .ok_or_else(unusable),
            // `serve` leaves one of these next to every file it has replaced.
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound
                    && !["agent.bad.json", "agent.v1.json"]
                        .iter()
                        .any(|left| path.with_file_name(left).exists()) =>
            {
                Ok(Config::default())
            }
            Err(_) => Err(unusable()),
        }
    }

    pub fn first(&self) -> &Entry {
        &self.devices[0]
    }
}

pub use folder::migrate;

pub fn path() -> PathBuf {
    if let Some(path) = env("IOSRC_CONFIG") {
        return path.into();
    }
    base().join(FOLDER).join("agent.json")
}

fn env(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).filter(|v| !v.is_empty())
}

/// The folder that holds the settings folders.
fn base() -> PathBuf {
    env("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            // Windows has no HOME. Same order as the desktop app, which reads the access key.
            let home = env("HOME").or_else(|| env("USERPROFILE"));
            PathBuf::from(home.unwrap_or_default()).join(".config")
        })
}

fn write_new(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(contents)?;
    file.sync_all()
}

/// Atomic write of a file only the user can read.
pub fn write_private(path: &Path, contents: &[u8]) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).context("cannot create the settings folder")?;
    }
    let temporary = path.with_extension(format!("tmp{}", std::process::id()));
    write_new(&temporary, contents)
        .and_then(|()| std::fs::rename(&temporary, path))
        .with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strict_read_means_default_only_for_a_file_that_never_existed() {
        let dir = std::env::temp_dir().join(format!("iosrc-read-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("agent.json");
        assert_eq!(Config::read(&path).unwrap(), Config::default());
        std::fs::write(&path, r#"{"mode":"auto"}"#).unwrap();
        assert_eq!(Config::read(&path).unwrap().first().mode, Mode::Auto);
        std::fs::write(&path, "{not json").unwrap();
        assert!(Config::read(&path).is_err());
        std::fs::remove_file(&path).unwrap();
        for left in ["agent.bad.json", "agent.v1.json"] {
            std::fs::write(dir.join(left), "{}").unwrap();
            assert!(Config::read(&path).is_err(), "{left}");
            std::fs::remove_file(dir.join(left)).unwrap();
        }
        // Unreadable.
        std::fs::create_dir(&path).unwrap();
        assert!(Config::read(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_fields_default_unknown_are_ignored_and_the_file_is_private() {
        let dir = std::env::temp_dir().join(format!("iosrc-config-{}", std::process::id()));
        let path = dir.join("agent.json");
        assert_eq!(Config::load(&path), Config::default());
        write_private(&path, br#"{"mode":"auto","host":"h","extra":1}"#).unwrap();
        let config = Config::load(&path);
        let first = config.first();
        assert_eq!((&first.mode, first.port), (&Mode::Auto, DEFAULT_PORT));
        write_private(&path, &serde_json::to_vec(&config).unwrap()).unwrap();
        assert_eq!(Config::load(&path), config);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn data_saving_is_off_unless_saved() {
        let (mut config, _) = Config::parse(br#"{"devices":[{"id":"a1b2c3d4"}]}"#).unwrap();
        assert!(!config.first().data_saver);
        config.devices[0].data_saver = true;
        let (again, _) = Config::parse(&serde_json::to_vec(&config).unwrap()).unwrap();
        assert!(again.first().data_saver);
    }
}
