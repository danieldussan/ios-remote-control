//! The person's side of the lock, held by the agent for one iPhone: from their
//! input until 5 s after the last one.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use tokio::time::{Duration, Instant, sleep, sleep_until};

use super::{RETRY, Turn, now_ms, set_person};

const HOLD: Duration = Duration::from_secs(5);
/// How long `take` keeps the AI out, and when input renews it.
const CONTROL: Duration = Duration::from_secs(60);
const RENEW_UNDER: Duration = Duration::from_secs(30);
const TAKE_WAIT: Duration = Duration::from_secs(10);

#[derive(Default)]
struct State {
    /// The lock, and until when it is kept.
    held: Option<(Turn, Instant)>,
    /// What `take` wrote, so that input does not read the disk. 0: nobody.
    control_until: u64,
}

#[derive(Default)]
pub struct Person {
    /// `None`: no locks, anyone may act.
    place: Option<(PathBuf, String)>,
    state: Mutex<State>,
}

impl Person {
    pub fn new(dir: PathBuf, id: &str) -> Person {
        Person {
            place: Some((dir, id.into())),
            state: Mutex::default(),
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
    pub fn act(self: &Arc<Self>) -> bool {
        let mut state = self.state();
        if !self.hold(&mut state) {
            return false;
        }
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

    #[tokio::test]
    async fn input_renews_control_only_when_under_30_seconds_are_left() {
        let dir = std::env::temp_dir().join(format!("iosrc-person-{}", uuid::Uuid::new_v4()));
        let person = Arc::new(Person::new(dir.clone(), "a1b2c3d4"));
        assert!(person.act());
        assert_eq!(person_until(&dir, "a1b2c3d4"), 0, "only `take` starts it");
        assert!(person.take().await);
        person.state().control_until = now_ms() + 40_000;
        let written = person_until(&dir, "a1b2c3d4");
        assert!(person.act());
        assert_eq!(person_until(&dir, "a1b2c3d4"), written);
        person.state().control_until = now_ms() + 20_000;
        assert!(person.act());
        assert!(person_until(&dir, "a1b2c3d4") >= now_ms() + 59_000);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
