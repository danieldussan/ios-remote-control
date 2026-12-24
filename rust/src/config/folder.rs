//! Brings the settings folder of an install under the previous name.

use std::path::Path;

use anyhow::Context;

use super::{FOLDER, base, env, write_new};

const OLD_FOLDER: &str = "ios-remote-control";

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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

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
}
