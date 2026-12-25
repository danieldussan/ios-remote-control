//! Where the activity of each iPhone goes: memory, and `activity/<id>.json` beside
//! `agent.json` only while the owner keeps it.

use std::{
    path::{Path, PathBuf},
    sync::{PoisonError, atomic::Ordering},
};

use tokio::time::{Duration, Instant};

use super::{
    gate,
    state::{DeviceState, Shared},
};
use crate::{
    activity::{Entry, Kind},
    config, turn,
};

const EVERY: Duration = Duration::from_secs(5);

/// Ids become file names.
fn file(dir: &Path, id: &str) -> Option<PathBuf> {
    config::valid_id(id).then(|| dir.join(format!("{id}.json")))
}

/// A file that does not parse is deleted.
pub(super) fn read(dir: &Path, id: &str) -> Vec<Entry> {
    let Some(path) = file(dir, id) else {
        return Vec::new();
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return Vec::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        let _ = std::fs::remove_file(&path);
        Vec::new()
    })
}

fn write(dir: &Path, id: &str, entries: &[Entry]) -> anyhow::Result<()> {
    let Some(path) = file(dir, id) else {
        return Ok(());
    };
    config::write_private(&path, &serde_json::to_vec(entries)?)
}

impl DeviceState {
    /// Nothing is recorded while the account is closed: it was just erased.
    pub fn record(&self, kind: Kind) {
        if gate::is_open(&self.shared.account()) {
            self.kept.activity().add(kind, turn::now_ms());
        }
    }

    /// Puts `last_activity` in the status, at most every 5 s so that a drag does not
    /// flood `/ws`.
    pub fn publish_activity(&self) {
        let at = self.kept.activity().last_action();
        let mut published = self
            .published
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if published.is_none_or(|last| last.elapsed() >= EVERY) && self.set_last_activity(at) {
            *published = Some(Instant::now());
        }
    }
}

impl Shared {
    pub fn keeps_activity(&self) -> bool {
        self.keep.load(Ordering::SeqCst)
    }

    /// Turning it off deletes the files.
    pub fn set_keep_activity(&self, on: bool) {
        let was = self.keep.swap(on, Ordering::SeqCst);
        if !on {
            self.delete_files();
        } else if !was {
            for device in self.each() {
                let stored = device.kept.activity().list();
                if stored.is_empty() {
                    let dir = self.history.as_deref();
                    let old = dir.map(|dir| read(dir, &device.id())).unwrap_or_default();
                    device.kept.activity().restore(old);
                }
                self.save(&device, true);
            }
        }
    }

    /// `now` skips the 5 s of rest, as on exit.
    pub fn save_activity(&self, now: bool) {
        for device in self.each() {
            self.save(&device, now);
        }
    }

    fn save(&self, device: &DeviceState, now: bool) {
        // Held while writing: two writers would share a temporary file, and a
        // deletion must not be undone.
        let mut saved = self.saved.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(dir) = self.history.as_deref().filter(|_| self.keeps_activity()) else {
            return;
        };
        let id = device.id();
        if !now && saved.get(&id).is_some_and(|at| at.elapsed() < EVERY) {
            return;
        }
        if self.device(&id).is_none() {
            return;
        }
        let entries = match device.kept.activity().take_changes() {
            Some(entries) => entries,
            None if now => device.kept.activity().list(),
            None => return,
        };
        if entries.is_empty() {
            return;
        }
        match write(dir, &id, &entries) {
            Ok(()) => drop(saved.insert(id, Instant::now())),
            Err(error) => eprintln!("activity: {error:#}"),
        }
    }

    /// Of one iPhone, in memory and on disk.
    pub fn forget_activity_of(&self, id: &str) {
        let _saved = self.saved.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(device) = self.device(id) {
            device.kept.activity().clear();
            device.set_last_activity(None);
        }
        if let Some(path) = self.history.as_deref().and_then(|dir| file(dir, id)) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Of every iPhone: the account was closed.
    pub fn forget_activity(&self) {
        for device in self.each() {
            device.kept.activity().clear();
            device.set_last_activity(None);
        }
        self.delete_files();
    }

    fn delete_files(&self) {
        let _saved = self.saved.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(dir) = &self.history {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{
        account::{State, Status},
        activity::Actor,
    };

    const ID: &str = "a1b2c3d4";
    const USED: Kind = Kind::Used { by: Actor::Person };

    fn shared(root: &Path) -> Arc<Shared> {
        let shared = Arc::new(Shared::locked_in(root.join("locks")));
        shared.set_account(Status {
            state: State::Active { grace_until: None },
            contact_url: None,
        });
        shared
    }

    #[test]
    fn kept_only_when_asked_read_back_and_deleted() {
        let root = std::env::temp_dir().join(format!("iosrc-history-{}", uuid::Uuid::new_v4()));
        let path = root.join("activity").join(format!("{ID}.json"));
        let first = shared(&root);
        let device = first.add(ID, None);
        device.record(USED);
        first.save_activity(true);
        assert!(!path.exists(), "off by default");

        first.set_keep_activity(true);
        assert!(path.exists());
        let again = shared(&root);
        again.set_keep_activity(true);
        let read_back = again.add(ID, None);
        assert_eq!(read_back.kept.activity().list().len(), 1);

        first.set_keep_activity(false);
        assert!(!path.exists());

        first.set_keep_activity(true);
        first.remove(ID);
        assert!(!path.exists(), "removed");

        let device = first.add(ID, None);
        device.record(USED);
        first.save_activity(true);
        first.forget_activity();
        assert!(!path.exists() && device.kept.activity().list().is_empty());
        first.set_account(Status {
            state: State::SignedOut,
            contact_url: None,
        });
        device.record(USED);
        assert!(device.kept.activity().list().is_empty(), "closed account");

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{not json").unwrap();
        assert!(read(path.parent().unwrap(), ID).is_empty());
        assert!(!path.exists(), "broken");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn last_activity_is_published_at_most_every_5_seconds() {
        let root = std::env::temp_dir().join(format!("iosrc-history-{}", uuid::Uuid::new_v4()));
        let shared = shared(&root);
        let device = shared.add(ID, None);
        let at = || shared.snapshot().devices[0].last_activity;
        device.kept.activity().add(USED, 1_000);
        device.publish_activity();
        assert_eq!(at(), Some(1_000));
        device.kept.activity().add(USED, 2_000);
        device.publish_activity();
        assert_eq!(at(), Some(1_000));
        tokio::time::advance(EVERY).await;
        device.publish_activity();
        assert_eq!(at(), Some(2_000));
    }
}
