//! The person's side of the lock, held by the agent for one iPhone: from their
//! input until 5 s after the last one.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use tokio::{
    sync::watch,
    time::{Duration, Instant, sleep, sleep_until},
};

use super::{RETRY, Turn, now_ms, set_person};

const HOLD: Duration = Duration::from_secs(5);
/// How long `take` keeps the AI out, and when input renews it.
const CONTROL: Duration = Duration::from_secs(60);
const RENEW_UNDER: Duration = Duration::from_secs(30);
const TAKE_WAIT: Duration = Duration::from_secs(10);
/// How long something stays down without news before it is taken for lost.
const HELD_CAP: Duration = Duration::from_secs(60);

/// Someone else holds the iPhone.
#[derive(Debug)]
pub struct Held;

/// What an input leaves held down (`true`) or lets go.
#[derive(Debug, Clone, Copy)]
pub enum Press {
    Contact(bool),
    Keys(bool),
}

#[derive(Default)]
struct State {
    /// The lock, and until when it is kept.
    held: Option<(Turn, Instant)>,
    /// What `take` wrote, so that input does not read the disk. 0: nobody.
    control_until: u64,
    contact: bool,
    keys: bool,
    /// Of the last input.
    last: Option<Instant>,
}

impl State {
    fn down(&self) -> bool {
        self.contact || self.keys
    }
}

pub struct Person {
    /// `None`: no locks, anyone may act.
    place: Option<(PathBuf, String)>,
    state: Mutex<State>,
    /// Moves on at every `take`.
    taken: watch::Sender<()>,
}

impl Default for Person {
    fn default() -> Person {
        Person {
            place: None,
            state: Mutex::default(),
            taken: watch::Sender::new(()),
        }
    }
}

impl Person {
    pub fn new(dir: PathBuf, id: &str) -> Person {
        Person {
            place: Some((dir, id.into())),
            ..Person::default()
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes the lock or keeps it for 5 s more. `false` while someone else has it.
    fn hold(self: &Arc<Self>, state: &mut State) -> bool {
        let Some((dir, id)) = &self.place else {
            return true;
        };
        let end = Instant::now() + HOLD;
        if let Some((_, until)) = &mut state.held {
            *until = end;
            return true;
        }
        match Turn::try_take(dir, id) {
            Ok(Some(turn)) => {
                state.held = Some((turn, end));
                tokio::spawn(release(self.clone(), end));
                true
            }
            Ok(None) => false,
            // A lock that cannot be opened stops no person: an AI cannot act either.
            Err(_) => true,
        }
    }

    fn write_control(&self, state: &mut State) -> bool {
        let Some((dir, id)) = &self.place else {
            return true;
        };
        let until = now_ms() + CONTROL.as_millis() as u64;
        let written = set_person(dir, id, until).is_ok();
        if written {
            state.control_until = until;
        }
        written
    }

    /// Input of a person: `false` while an AI holds the iPhone.
    pub fn act(self: &Arc<Self>, press: Option<Press>) -> bool {
        let mut state = self.state();
        if !self.hold(&mut state) {
            return false;
        }
        match press {
            Some(Press::Contact(down)) => state.contact = down,
            Some(Press::Keys(down)) => state.keys = down,
            None => {}
        }
        state.last = Some(Instant::now());
        let now = now_ms();
        if state.control_until > now && state.control_until - now < RENEW_UNDER.as_millis() as u64 {
            self.write_control(&mut state);
        }
        true
    }

    /// Tells the AI to let go and waits for it. `false` if it did not in 10 s.
    pub async fn take(self: &Arc<Self>) -> bool {
        if !self.write_control(&mut self.state()) {
            return false;
        }
        self.taken.send_replace(());
        let end = Instant::now() + TAKE_WAIT;
        loop {
            if self.hold(&mut self.state()) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            sleep(RETRY).await;
        }
    }

    /// Told when a person takes control from now on.
    pub fn taking(&self) -> watch::Receiver<()> {
        self.taken.subscribe()
    }

    /// Whoever was pressing is gone: what was down no longer keeps the lock.
    pub fn disconnected(&self) {
        let mut state = self.state();
        (state.contact, state.keys) = (false, false);
    }

    #[cfg(test)]
    pub(crate) fn held_down(&self) -> bool {
        self.state().down()
    }

    /// The lock for one action of a caller that holds none; `None` where there are no locks.
    pub fn turn(&self) -> Result<Option<Turn>, Held> {
        let Some((dir, id)) = &self.place else {
            return Ok(None);
        };
        match Turn::try_take(dir, id) {
            Ok(Some(turn)) => Ok(Some(turn)),
            _ => Err(Held),
        }
    }

    pub fn in_control(&self) -> bool {
        let state = self.state();
        state.held.is_some() || state.control_until > now_ms()
    }

    /// Who is acting on it: a person, or an AI that holds the lock.
    pub fn busy(&self) -> Option<&'static str> {
        // Held throughout: the probe must not make the person's own input fail.
        let state = self.state();
        if state.held.is_some() || state.control_until > now_ms() {
            return Some("person");
        }
        let (dir, id) = self.place.as_ref()?;
        matches!(Turn::try_take(dir, id), Ok(None)).then_some("ai")
    }
}

/// Lets the lock go once no input has come for a while.
async fn release(person: Arc<Person>, mut until: Instant) {
    loop {
        sleep_until(until).await;
        let mut state = person.state();
        // The 5 s only start once nothing is down.
        if state.down() {
            let end = Instant::now() + HOLD;
            if state.last.is_some_and(|last| last.elapsed() < HELD_CAP)
                && let Some((_, later)) = &mut state.held
            {
                (*later, until) = (end, end);
                continue;
            }
            (state.contact, state.keys) = (false, false);
        }
        match &state.held {
            Some((_, later)) if *later > Instant::now() => until = *later,
            _ => {
                state.held = None;
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turn::person_until;

    fn free(dir: &std::path::Path) -> bool {
        Turn::try_take(dir, "a1b2c3d4").unwrap().is_some()
    }

    #[tokio::test(start_paused = true)]
    async fn the_5_seconds_start_once_nothing_is_held_down() {
        let dir = std::env::temp_dir().join(format!("iosrc-person-{}", uuid::Uuid::new_v4()));
        let person = Arc::new(Person::new(dir.clone(), "a1b2c3d4"));
        for (down, up) in [
            (Press::Contact(true), Press::Contact(false)),
            (Press::Keys(true), Press::Keys(false)),
        ] {
            assert!(person.act(Some(down)));
            sleep(Duration::from_secs(30)).await;
            assert!(!free(&dir), "{down:?} is still held");
            assert!(person.act(Some(up)));
            sleep(Duration::from_millis(4900)).await;
            assert!(!free(&dir));
            sleep(Duration::from_millis(200)).await;
            assert!(free(&dir));
        }
        // Its release never came: the page went away, or nothing for too long.
        assert!(person.act(Some(Press::Contact(true))));
        person.disconnected();
        sleep(Duration::from_secs(6)).await;
        assert!(free(&dir));
        assert!(person.act(Some(Press::Keys(true))));
        sleep(Duration::from_secs(70)).await;
        assert!(free(&dir));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn input_renews_control_only_when_under_30_seconds_are_left() {
        let dir = std::env::temp_dir().join(format!("iosrc-person-{}", uuid::Uuid::new_v4()));
        let person = Arc::new(Person::new(dir.clone(), "a1b2c3d4"));
        assert!(person.act(None));
        assert_eq!(person_until(&dir, "a1b2c3d4"), 0, "only `take` starts it");
        assert!(person.take().await);
        person.state().control_until = now_ms() + 40_000;
        let written = person_until(&dir, "a1b2c3d4");
        assert!(person.act(None));
        assert_eq!(person_until(&dir, "a1b2c3d4"), written);
        person.state().control_until = now_ms() + 20_000;
        assert!(person.act(None));
        assert!(person_until(&dir, "a1b2c3d4") >= now_ms() + 59_000);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
