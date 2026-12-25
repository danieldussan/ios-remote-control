//! Who is acting on each iPhone: OS file locks shared by the agent and every MCP
//! process, in `locks/` next to `agent.json`. The OS frees one if its process dies.

use std::{
    collections::HashMap,
    fs::{File, OpenOptions, TryLockError},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use tokio::{
    task::AbortHandle,
    time::{Duration, Instant, sleep},
};

use crate::config;

mod person;
pub use person::{Person, Press};

/// How long the AI keeps an iPhone after its last action.
const LINGER: Duration = Duration::from_secs(30);
const WAIT: Duration = Duration::from_secs(3);
const RETRY: Duration = Duration::from_millis(100);
const WATCH_EVERY: Duration = Duration::from_millis(500);

/// The folder of the locks of the settings at `config_path`.
pub fn dir(config_path: &Path) -> PathBuf {
    config_path.with_file_name("locks")
}

fn file(dir: &Path, id: &str, extension: &str) -> io::Result<PathBuf> {
    if !config::valid_id(id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad device id"));
    }
    Ok(dir.join(format!("{id}.{extension}")))
}

/// The exclusive right to act on one iPhone, until dropped.
#[derive(Debug)]
pub struct Turn {
    locked: File,
}

impl Drop for Turn {
    fn drop(&mut self) {
        // Closing is not enough: a process being spawned holds a copy of the file for an instant.
        let _ = self.locked.unlock();
    }
}

impl Turn {
    /// `None` while someone else holds it.
    pub fn try_take(dir: &Path, id: &str) -> io::Result<Option<Turn>> {
        let path = file(dir, id, "lock")?;
        std::fs::create_dir_all(dir)?;
        let locked = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        match locked.try_lock() {
            Ok(()) => Ok(Some(Turn { locked })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// Until when (unix ms) a person is in control. 0 means nobody.
pub fn person_until(dir: &Path, id: &str) -> u64 {
    file(dir, id, "person")
        .and_then(std::fs::read_to_string)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

pub fn person_in_control(dir: &Path, id: &str) -> bool {
    person_until(dir, id) > now_ms()
}

pub fn set_person(dir: &Path, id: &str, until: u64) -> io::Result<()> {
    config::write_private(&file(dir, id, "person")?, until.to_string().as_bytes())
        .map_err(io::Error::other)
}

#[derive(Debug)]
pub enum Refused {
    /// A person is in control.
    Person,
    /// Another process is acting on it.
    Busy,
    Io(io::Error),
}

struct Slot {
    _turn: Turn,
    actions: usize,
    last_used: Instant,
}

type Held = Arc<Mutex<HashMap<String, Slot>>>;

fn lock(held: &Held) -> MutexGuard<'_, HashMap<String, Slot>> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The locks an AI process holds: from its first action until 30 s after its
/// last, and never released during one.
pub struct AiTurns {
    dir: PathBuf,
    held: Held,
    watcher: OnceLock<AbortHandle>,
}

/// One action running.
pub struct Action {
    dir: PathBuf,
    held: Held,
    id: String,
}

impl AiTurns {
    pub fn new(dir: PathBuf) -> AiTurns {
        AiTurns {
            dir,
            held: Held::default(),
            watcher: OnceLock::new(),
        }
    }

    pub async fn begin(&self, id: &str) -> Result<Action, Refused> {
        self.watcher.get_or_init(|| {
            tokio::spawn(watch(self.dir.clone(), self.held.clone())).abort_handle()
        });
        let end = Instant::now() + WAIT;
        loop {
            if let Some(action) = self.try_begin(id)? {
                return Ok(action);
            }
            if Instant::now() >= end {
                return Err(Refused::Busy);
            }
            sleep(RETRY).await;
        }
    }

    fn try_begin(&self, id: &str) -> Result<Option<Action>, Refused> {
        let mut held = lock(&self.held);
        if person_in_control(&self.dir, id) {
            if held.get(id).is_some_and(|slot| slot.actions == 0) {
                held.remove(id);
            }
            return Err(Refused::Person);
        }
        if !held.contains_key(id) {
            let Some(turn) = Turn::try_take(&self.dir, id).map_err(Refused::Io)? else {
                return Ok(None);
            };
            let slot = Slot {
                _turn: turn,
                actions: 0,
                last_used: Instant::now(),
            };
            held.insert(id.into(), slot);
        }
        if let Some(slot) = held.get_mut(id) {
            slot.actions += 1;
        }
        Ok(Some(Action {
            dir: self.dir.clone(),
            held: self.held.clone(),
            id: id.into(),
        }))
    }
}

/// Releases what has been idle for too long, or what a person asks for.
async fn watch(dir: PathBuf, held: Held) {
    loop {
        sleep(WATCH_EVERY).await;
        lock(&held).retain(|id, slot| {
            slot.actions > 0 || (slot.last_used.elapsed() < LINGER && !person_in_control(&dir, id))
        });
    }
}

impl Drop for AiTurns {
    fn drop(&mut self) {
        if let Some(watcher) = self.watcher.get() {
            watcher.abort();
        }
    }
}

impl Drop for Action {
    fn drop(&mut self) {
        let mut held = lock(&self.held);
        let Some(slot) = held.get_mut(&self.id) else {
            return;
        };
        slot.actions -= 1;
        slot.last_used = Instant::now();
        if slot.actions == 0 && person_in_control(&self.dir, &self.id) {
            held.remove(&self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tokio::time::{Duration, sleep};

    use super::*;

    fn folder() -> PathBuf {
        std::env::temp_dir().join(format!("iosrc-turn-{}", uuid::Uuid::new_v4()))
    }

    const ID: &str = "0a1b2c3d";

    fn free(dir: &std::path::Path) -> bool {
        Turn::try_take(dir, ID).unwrap().is_some()
    }

    /// Run by the test below in another process; does nothing on its own.
    #[test]
    fn child_probe() {
        let Some(dir) = std::env::var_os("TURN_DIR") else {
            return;
        };
        let expected = std::env::var("TURN_FREE").unwrap() == "yes";
        assert_eq!(free(dir.as_ref()), expected);
    }

    fn child_sees(dir: &std::path::Path, free: bool) -> bool {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["turn::tests::child_probe", "--exact"])
            .env("TURN_DIR", dir)
            .env("TURN_FREE", if free { "yes" } else { "no" })
            .output()
            .unwrap()
            .status
            .success()
    }

    #[test]
    fn one_holder_in_this_process_and_in_others_until_dropped() {
        let dir = folder();
        let held = Turn::try_take(&dir, ID).unwrap().unwrap();
        assert!(!free(&dir));
        assert!(child_sees(&dir, false));
        drop(held);
        assert!(free(&dir));
        assert!(child_sees(&dir, true));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_an_id_becomes_a_file_name() {
        let dir = folder();
        for id in ["../evil", "0A1B2C3D", "0a1b2c3", ""] {
            assert!(Turn::try_take(&dir, id).is_err(), "{id}");
            assert!(set_person(&dir, id, 1).is_err(), "{id}");
        }
        assert!(Turn::try_take(&dir, "default").unwrap().is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_unreadable_person_file_is_nobody() {
        let dir = folder();
        assert_eq!(person_until(&dir, ID), 0);
        set_person(&dir, ID, now_ms() + 60_000).unwrap();
        assert!(person_in_control(&dir, ID));
        std::fs::write(dir.join(format!("{ID}.person")), "soon").unwrap();
        assert!(!person_in_control(&dir, ID));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn the_ai_lets_go_30_seconds_after_its_last_action() {
        let dir = folder();
        let turns = AiTurns::new(dir.clone());
        let first = turns.begin(ID).await.unwrap();
        let second = turns.begin(ID).await.unwrap();
        drop(first);
        sleep(Duration::from_secs(60)).await;
        assert!(!free(&dir), "an action is still running");
        drop(second);
        sleep(Duration::from_secs(29)).await;
        assert!(!free(&dir));
        sleep(Duration::from_secs(2)).await;
        assert!(free(&dir));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_person_makes_the_ai_refuse_and_release() {
        let dir = folder();
        let turns = AiTurns::new(dir.clone());
        drop(turns.begin(ID).await.unwrap());
        set_person(&dir, ID, now_ms() + 60_000).unwrap();
        assert!(matches!(turns.begin(ID).await, Err(Refused::Person)));
        assert!(free(&dir));

        // Idle: released without waiting for another call.
        set_person(&dir, ID, 0).unwrap();
        drop(turns.begin(ID).await.unwrap());
        set_person(&dir, ID, now_ms() + 60_000).unwrap();
        sleep(Duration::from_secs(1)).await;
        assert!(free(&dir));

        // Never during an action; right after it.
        set_person(&dir, ID, 0).unwrap();
        let action = turns.begin(ID).await.unwrap();
        set_person(&dir, ID, now_ms() + 60_000).unwrap();
        sleep(Duration::from_secs(1)).await;
        assert!(matches!(turns.begin(ID).await, Err(Refused::Person)));
        assert!(!free(&dir));
        drop(action);
        assert!(free(&dir));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn the_ai_waits_3_seconds_for_another_holder() {
        let dir = folder();
        let turns = AiTurns::new(dir.clone());
        let other = Turn::try_take(&dir, ID).unwrap().unwrap();
        let start = tokio::time::Instant::now();
        assert!(matches!(turns.begin(ID).await, Err(Refused::Busy)));
        assert_eq!(start.elapsed(), Duration::from_secs(3));
        let release = async {
            sleep(Duration::from_secs(1)).await;
            drop(other);
        };
        let (got, ()) = tokio::join!(turns.begin(ID), release);
        assert!(got.is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
