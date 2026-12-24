//! `agent.json` and the files next to it, shared with the Python agent.

use std::{
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::Context;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Usb,
    Network,
    /// USB when there is a cable, the network otherwise.
    Auto,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Config {
    pub mode: Mode,
    pub host: Option<String>,
    pub port: u16,
    pub udid: Option<String>,
    pub name: Option<String>,
    pub viewer_port: u16,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            mode: Mode::Usb,
            host: None,
            port: 49152,
            udid: None,
            name: None,
            viewer_port: 8766,
        }
    }
}

impl Config {
    /// A missing or unreadable file means the defaults, as in Python.
    pub fn load(path: &Path) -> Config {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        write_private(path, &serde_json::to_vec_pretty(self)?)
    }
}

pub fn path() -> PathBuf {
    let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(path) = env("IOSRC_CONFIG") {
        return path.into();
    }
    env("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            // Windows has no HOME. Same order as the desktop app, which reads the access key.
            let home = env("HOME").or_else(|| env("USERPROFILE"));
            PathBuf::from(home.unwrap_or_default()).join(".config")
        })
        .join("ios-remote-control")
        .join("agent.json")
}

/// Atomic write of a file only the user can read.
pub fn write_private(path: &Path, contents: &[u8]) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).context("cannot create the settings folder")?;
    }
    let temporary = path.with_extension(format!("tmp{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(&temporary)
        .and_then(|mut file| {
            file.write_all(contents)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&temporary, path))
        .with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_default_unknown_are_ignored_and_the_file_is_private() {
        let dir = std::env::temp_dir().join(format!("iosrc-config-{}", std::process::id()));
        let path = dir.join("agent.json");
        assert_eq!(Config::load(&path), Config::default());
        write_private(&path, br#"{"mode":"auto","host":"h","extra":1}"#).unwrap();
        let config = Config::load(&path);
        assert_eq!((config.mode.clone(), config.port), (Mode::Auto, 49152));
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path), config);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
