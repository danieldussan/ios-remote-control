//! `agent.json` and the files next to it, shared with the Python agent.

use std::{
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::Context;
use serde::{Deserialize, Serialize};

const FOLDER: &str = "ares-connect";
const OLD_FOLDER: &str = "ios-remote-control";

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

/// Brings the settings of an install under the previous name.
pub fn migrate() -> anyhow::Result<()> {
    migrate_unless(env("IOSRC_CONFIG").is_some(), &base())
}

fn migrate_unless(custom_settings: bool, base: &Path) -> anyhow::Result<()> {
    if custom_settings {
        return Ok(());
    }
    migrate_in(base)
}

/// Copies, never moves: processes and skills from before the rename still read the old folder.
fn migrate_in(base: &Path) -> anyhow::Result<()> {
    let (old, new) = (base.join(OLD_FOLDER), base.join(FOLDER));
    if !old.exists() {
        return Ok(());
    }
    if new.exists() {
        return fill_in(&old, &new);
    }
    // A sibling, renamed once complete: nobody sees half a folder.
    let temporary = base.join(format!("{FOLDER}.tmp-{}", uuid::Uuid::new_v4()));
    let copied = copy_files(&old, &temporary).and_then(|()| std::fs::rename(&temporary, &new));
    if copied.is_err() {
        let _ = std::fs::remove_dir_all(&temporary);
        // Another process won.
        if new.exists() {
            return Ok(());
        }
    }
    copied.with_context(|| {
        format!(
            "cannot copy the settings from {} to {}",
            old.display(),
            new.display()
        )
    })
}

/// The folder can exist before any settings do (someone keeps other files there).
fn fill_in(old: &Path, new: &Path) -> anyhow::Result<()> {
    if new.join("agent.json").exists() || new.join("account.json").exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(old)? {
        let source = entry?.path();
        let Some(name) = source.file_name().filter(|_| source.is_file()) else {
            continue;
        };
        let target = new.join(name);
        // agent.json and account.json are only absent here, so nothing newer is replaced by them.
        if !target.exists() {
            write_new(&target, &std::fs::read(&source)?)?;
        }
    }
    Ok(())
}

fn copy_files(from: &Path, to: &Path) -> std::io::Result<()> {
    let entries = std::fs::read_dir(from)?;
    // Only Unix has a mode to set.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut folder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    folder.create(to)?;
    for entry in entries {
        let source = entry?.path();
        let Some(name) = source.file_name().filter(|_| source.is_file()) else {
            continue;
        };
        write_new(&to.join(name), &std::fs::read(&source)?)?;
    }
    Ok(())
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

    /// A base folder holding an old settings folder with two files and a subfolder.
    fn old_install(label: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("iosrc-{label}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(base.join("ios-remote-control/sub")).unwrap();
        std::fs::write(base.join("ios-remote-control/agent.json"), "{}").unwrap();
        std::fs::write(base.join("ios-remote-control/access.key"), "secret").unwrap();
        base
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn assert_migrated(base: &Path) {
        assert_eq!(names(base), ["ares-connect", "ios-remote-control"]);
        let new = base.join("ares-connect");
        assert_eq!(names(&new), ["access.key", "agent.json"]);
        assert_eq!(std::fs::read(new.join("access.key")).unwrap(), b"secret");
        #[cfg(unix)]
        for name in names(&new) {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(new.join(name))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert_eq!(
            names(&base.join("ios-remote-control")),
            ["access.key", "agent.json", "sub"]
        );
    }

    #[test]
    fn migrate_fills_a_folder_that_has_no_settings_yet() {
        let base = old_install("fill");
        let new = base.join("ares-connect");
        std::fs::create_dir(&new).unwrap();
        std::fs::write(new.join("access.key"), "newer").unwrap();
        migrate_in(&base).unwrap();
        assert_eq!(names(&new), ["access.key", "agent.json"]);
        assert_eq!(std::fs::read(new.join("access.key")).unwrap(), b"newer");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn migrate_copies_the_files_once_and_keeps_the_old_folder() {
        let base = old_install("migrate");
        migrate_in(&base).unwrap();
        assert_migrated(&base);
        std::fs::write(base.join("ares-connect/agent.json"), "new").unwrap();
        migrate_in(&base).unwrap();
        assert_eq!(
            std::fs::read(base.join("ares-connect/agent.json")).unwrap(),
            b"new"
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn two_migrations_at_once_leave_one_complete_folder() {
        for _ in 0..20 {
            let base = old_install("race");
            std::thread::scope(|scope| {
                let both = [(); 2].map(|()| scope.spawn(|| migrate_in(&base)));
                for one in both {
                    one.join().unwrap().unwrap();
                }
            });
            assert_migrated(&base);
            std::fs::remove_dir_all(base).unwrap();
        }
    }

    #[test]
    fn migrate_is_skipped_with_a_settings_file_of_your_own() {
        let base = old_install("custom");
        migrate_unless(true, &base).unwrap();
        assert!(!base.join("ares-connect").exists());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_failed_copy_is_an_error_and_leaves_no_new_folder() {
        let base = old_install("failed");
        std::fs::remove_dir_all(base.join("ios-remote-control")).unwrap();
        std::fs::write(base.join("ios-remote-control"), "not a folder").unwrap();
        let error = migrate_in(&base).unwrap_err().to_string();
        assert!(error.contains("cannot copy the settings"), "{error}");
        assert_eq!(names(&base), ["ios-remote-control"]);
        std::fs::remove_dir_all(base).unwrap();
    }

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
