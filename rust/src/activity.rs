//! What was done with one iPhone. Private by construction: no entry has room for
//! typed text, clipboard, coordinates, keys or an error message.

use std::{
    borrow::Cow,
    collections::VecDeque,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use serde::{Deserialize, Serialize};

pub const LIMIT: usize = 200;
const MERGE_WITHIN_MS: u64 = 5 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Actor {
    Ai,
    Person,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    Usb,
    Network,
    Replay,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    Used {
        by: Actor,
    },
    Text {
        by: Actor,
    },
    AppOpened {
        by: Actor,
        app: String,
    },
    AppsMoved {
        by: Actor,
    },
    TookControl {
        by: Actor,
    },
    Locked {
        by: Actor,
    },
    /// `name` of the secret; `outcome` is `ok` or an error code.
    Secret {
        name: String,
        outcome: Cow<'static, str>,
    },
    Unlocked {
        by: Actor,
    },
    /// The PIN asked for in an app's prompt; `outcome` is `ok` or an error code.
    Prompt {
        by: Actor,
        outcome: Cow<'static, str>,
    },
    UnlockFailed {
        by: Actor,
    },
    Connected {
        link: Link,
    },
    Disconnected,
}

impl Kind {
    /// Somebody did something with the iPhone: what `last_activity` tells.
    fn is_action(&self) -> bool {
        matches!(
            self,
            Kind::Used { .. }
                | Kind::Text { .. }
                | Kind::AppOpened { .. }
                | Kind::AppsMoved { .. }
                | Kind::Secret { .. }
                | Kind::Unlocked { .. }
                | Kind::Prompt { .. }
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Unix milliseconds of the last time it happened.
    pub at: u64,
    pub count: u32,
    #[serde(flatten)]
    pub kind: Kind,
}

#[derive(Default)]
struct Inner {
    /// Newest first.
    entries: VecDeque<Entry>,
    /// Changed since `take_changes`.
    changed: bool,
}

#[derive(Default)]
pub struct Activity {
    inner: Mutex<Inner>,
    /// Whether it may record. Unset: always.
    open: OnceLock<Box<dyn Fn() -> bool + Send + Sync>>,
}

impl Activity {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every entry is refused while `open` says no, whoever adds it.
    pub fn record_only_while(&self, open: impl Fn() -> bool + Send + Sync + 'static) {
        let _ = self.open.set(Box::new(open));
    }

    /// The same thing again within 5 minutes only counts it.
    pub fn add(&self, kind: Kind, now: u64) {
        let mut inner = self.lock();
        // Asked under the lock: an erase that follows a closure cannot be overtaken.
        if self.open.get().is_some_and(|open| !open()) {
            return;
        }
        let same = inner
            .entries
            .iter()
            .position(|e| e.kind == kind && now.saturating_sub(e.at) <= MERGE_WITHIN_MS);
        let before = same.and_then(|at| inner.entries.remove(at));
        let count = before.map_or(1, |e| e.count.saturating_add(1));
        inner.entries.push_front(Entry {
            at: now,
            count,
            kind,
        });
        inner.entries.truncate(LIMIT);
        inner.changed = true;
    }

    pub fn list(&self) -> Vec<Entry> {
        self.lock().entries.iter().cloned().collect()
    }

    pub fn last_action(&self) -> Option<u64> {
        let inner = self.lock();
        let action = inner.entries.iter().find(|e| e.kind.is_action());
        action.map(|e| e.at)
    }

    /// What an earlier run kept.
    pub fn restore(&self, entries: Vec<Entry>) {
        let mut inner = self.lock();
        inner.entries = entries.into_iter().take(LIMIT).collect();
    }

    /// The entries, if they changed since the last time.
    pub fn take_changes(&self) -> Option<Vec<Entry>> {
        let mut inner = self.lock();
        std::mem::take(&mut inner.changed).then(|| inner.entries.iter().cloned().collect())
    }

    pub fn clear(&self) {
        *self.lock() = Inner::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const USED: Kind = Kind::Used { by: Actor::Ai };

    #[test]
    fn the_same_thing_within_5_minutes_is_one_entry() {
        let log = Activity::default();
        log.add(USED, 1_000);
        log.add(Kind::Text { by: Actor::Ai }, 2_000);
        log.add(USED, 1_000 + MERGE_WITHIN_MS);
        let entries = log.list();
        assert_eq!(entries.len(), 2);
        assert_eq!(
            (entries[0].at, entries[0].count),
            (1_000 + MERGE_WITHIN_MS, 2)
        );
        log.add(USED, 1_001 + 2 * MERGE_WITHIN_MS);
        assert_eq!(log.list().len(), 3, "too late to count it");
        log.add(
            Kind::Used { by: Actor::Person },
            1_001 + 2 * MERGE_WITHIN_MS,
        );
        assert_eq!(log.list().len(), 4, "another actor");
    }

    #[test]
    fn only_the_newest_200_are_kept_and_a_connection_is_not_an_action() {
        let log = Activity::default();
        for n in 0..LIMIT + 5 {
            let kind = Kind::AppOpened {
                by: Actor::Ai,
                app: n.to_string(),
            };
            log.add(kind, n as u64);
        }
        assert_eq!(log.list().len(), LIMIT);
        assert_eq!(log.list()[LIMIT - 1].at, 5);
        log.add(Kind::Disconnected, 10_000);
        assert_eq!(log.last_action(), Some(LIMIT as u64 + 4));
    }

    #[test]
    fn an_entry_is_flat_json_and_reads_back() {
        let log = Activity::default();
        let secret = Kind::Secret {
            name: "PIN".into(),
            outcome: "ok".into(),
        };
        log.add(secret, 7);
        log.add(Kind::Disconnected, 8);
        let json = serde_json::to_string(&log.list()).unwrap();
        assert_eq!(
            json,
            r#"[{"at":8,"count":1,"kind":"disconnected"},{"at":7,"count":1,"kind":"secret","name":"PIN","outcome":"ok"}]"#
        );
        let read: Vec<Entry> = serde_json::from_str(&json).unwrap();
        assert_eq!(read, log.list());
    }
}
