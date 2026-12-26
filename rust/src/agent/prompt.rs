//! Types the saved PIN in the passcode prompt of an app. Nothing here can tell that prompt
//! from anything else on screen (the owner's decision), nor whether it took the PIN: so only
//! a PIN that has opened this iPhone is typed, once per request. A passcode changed since then
//! must not lock the owner out, so only a few go alone and the rest wait for the owner.

use std::{path::Path, time::Duration};

use super::{
    approvals,
    unlock::{self, Failure, Sent, Steps},
};
use crate::{config, device::model::Way, viewer::session::Command};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The iPhone is locked: this is for the unlock.
    Locked,
    /// The saved PIN has not opened it yet.
    Unproven,
    /// It needed the owner and they did not allow it.
    App(approvals::Refusal),
    /// The PIN left and no answer came.
    Unsure,
    Stopped(Failure),
}

impl From<Failure> for Refusal {
    fn from(failure: Failure) -> Self {
        Refusal::Stopped(failure)
    }
}

async fn unlocked(steps: &mut impl Steps) -> Result<(), Refusal> {
    match steps.locked().await {
        Some(false) => Ok(()),
        Some(true) => Err(Refusal::Locked),
        None => Err(Failure::LockUnknown.into()),
    }
}

/// Without asking: this many in any window of `WINDOW`,
const PER_WINDOW: usize = 3;
const WINDOW: Duration = Duration::from_secs(300);
/// and this many between two automatic unlocks, however spread out.
const UNASKED: u32 = 5;

/// What prompts need besides the unlock's steps.
pub trait Prompts: Steps {
    /// Seconds since the epoch: the record outlives the agent.
    fn now(&self) -> u64;
    /// The owner, in the desktop app, for this one confirmation.
    async fn approve(&mut self) -> Result<(), approvals::Refusal>;
}

/// What was typed since the PIN last opened the iPhone: "v2 <unasked> <time>...".
struct Record {
    unasked: u32,
    at: Vec<u64>,
}

impl Record {
    fn read(proof: &Path) -> Result<Record, Refusal> {
        let text = match std::fs::read_to_string(proof) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(Refusal::Unproven);
            }
            read => read.unwrap_or_default(),
        };
        let mut words = text.split_whitespace();
        // Unreadable, or left by a version that counted otherwise: the owner is asked.
        let unasked = (words.next() == Some("v2"))
            .then(|| words.next()?.parse().ok())
            .flatten()
            .unwrap_or(UNASKED);
        let at = words.filter_map(|word| word.parse().ok()).collect();
        Ok(Record { unasked, at })
    }

    /// A time ahead of the clock counts as recent.
    fn needs_owner(&self, now: u64) -> bool {
        let recent = |at: &&u64| now.saturating_sub(**at) < WINDOW.as_secs();
        self.unasked >= UNASKED || self.at.iter().filter(recent).count() >= PER_WINDOW
    }
}

/// An automatic unlock typed the PIN: the count between unlocks starts over. The window does
/// not, or locking the iPhone would be a way around it.
pub fn after_unlock(proof: &Path) {
    let at = Record::read(proof).map_or_else(|_| Vec::new(), |record| record.at);
    let _ = write(proof, &Record { unasked: 0, at });
}

fn write(proof: &Path, record: &Record) -> anyhow::Result<()> {
    let old = record.at.len().saturating_sub(PER_WINDOW);
    let times: String = record.at[old..].iter().map(|at| format!(" {at}")).collect();
    let text = format!("v2 {}{times}", record.unasked);
    config::write_private(proof, text.as_bytes())
}

/// Written down before typing: whatever happens to the PIN, it counts.
fn spend(proof: &Path, now: u64, asked: bool) -> Result<(), Refusal> {
    let mut record = Record::read(proof)?;
    record.unasked += u32::from(!asked);
    record.at.push(now);
    write(proof, &record).map_err(|_| Failure::Marker.into())
}

/// Nothing but the PIN is sent: home, a swipe or a tap would close the prompt.
pub async fn run(steps: &mut impl Prompts, marker: &Path) -> Result<(), Refusal> {
    if !steps.enabled() {
        return Err(Failure::Off.into());
    }
    if steps.way()? != Way::Swipe {
        return Err(Failure::Unsupported.into());
    }
    if marker.exists() {
        return Err(Failure::Failed.into());
    }
    unlocked(steps).await?;
    let proof = unlock::proven(marker);
    let asks = Record::read(&proof)?.needs_owner(steps.now());
    steps.take_turn()?;
    steps.check()?;
    if asks {
        steps.approve().await.map_err(Refusal::App)?;
        steps.check()?;
    }
    let pin = steps.pin().await?;
    steps.watch();
    // The key store may have taken a minute: it may have locked, where this is a passcode try.
    unlocked(steps).await?;
    config::write_private(marker, b"prompt").map_err(|_| Failure::Marker)?;
    let sent = match steps
        .check()
        .map_err(Refusal::from)
        .and_then(|()| spend(&proof, steps.now(), asks))
    {
        Ok(()) => match steps.send(Command::Secret(pin)).await {
            Sent::Done => Ok(()),
            Sent::No => Err(Failure::NoKeypad.into()),
            Sent::Lost => Err(Refusal::Unsure),
        },
        Err(stop) => Err(stop),
    };
    // Only a crash in between leaves it, and then nothing types until the PIN is saved again.
    let _ = std::fs::remove_file(marker);
    sent
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{super::unlock::tests::*, *};

    /// Unlocked, with a PIN that opened it before.
    fn ready(dir: &Dir) -> Fake {
        std::fs::create_dir_all(dir.marker().parent().unwrap()).unwrap();
        after_unlock(&unlock::proven(&dir.marker()));
        Fake {
            locked: false,
            ..Fake::default()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_types_once_and_leaves_no_marker() {
        let dir = Dir::new();
        let mut phone = ready(&dir);
        assert_eq!(run(&mut phone, &dir.marker()).await, Ok(()));
        assert_eq!((phone.typed, phone.touched), (1, 0));
        assert!(!dir.marker().exists());
    }

    type Case = (fn(&mut Fake), Result<(), Refusal>);

    #[tokio::test(start_paused = true)]
    async fn nothing_is_typed_when_off_locked_unknown_taken_or_marked() {
        let stopped = |failure| Err(Refusal::Stopped(failure));
        let dir = Dir::new();
        let cases: [Case; 5] = [
            (|p| p.enabled = false, stopped(Failure::Off)),
            (
                |p| p.way = Ok(Way::TapPasscode),
                stopped(Failure::Unsupported),
            ),
            (|p| p.locked = true, Err(Refusal::Locked)),
            (
                |p| p.readings = [None].into(),
                stopped(Failure::LockUnknown),
            ),
            (
                |p| p.take_after = Some(Duration::ZERO),
                stopped(Failure::PersonControl),
            ),
        ];
        for (change, expected) in cases {
            let mut phone = ready(&dir);
            change(&mut phone);
            assert_eq!(run(&mut phone, &dir.marker()).await, expected);
            assert_eq!((phone.typed, phone.touched), (0, 0));
            assert!(!dir.marker().exists());
        }
        // It locked between the two readings.
        let mut phone = ready(&dir);
        phone.readings = [Some(false), Some(true)].into();
        assert_eq!(run(&mut phone, &dir.marker()).await, Err(Refusal::Locked));
        assert_eq!(phone.typed, 0);
        // An attempt that never ended, also after a restart.
        config::write_private(&dir.marker(), b"prompt").unwrap();
        let mut phone = ready(&dir);
        assert_eq!(
            run(&mut phone, &dir.marker()).await,
            stopped(Failure::Failed)
        );
        assert_eq!(phone.typed, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_wrong_pin_is_never_typed_in_a_prompt_also_once_seen_unlocked() {
        let dir = Dir::new();
        // It opened once, and the passcode changed since.
        let mut phone = ready(&dir);
        phone.locked = true;
        phone.pin = "0000";
        assert_eq!(
            unlock::run(&mut phone, &dir.marker()).await,
            Err(Failure::Failed)
        );
        // Opened by hand: the unlock forgets its attempt, the prompts stay shut.
        phone.locked = false;
        assert_eq!(unlock::run(&mut phone, &dir.marker()).await, Ok(false));
        assert!(!dir.marker().exists());
        assert_eq!(run(&mut phone, &dir.marker()).await, Err(Refusal::Unproven));
        assert_eq!(phone.typed, 1);
        // A new PIN that opens it.
        let mut fresh = Fake::default();
        assert_eq!(unlock::run(&mut fresh, &dir.marker()).await, Ok(true));
        assert_eq!(run(&mut fresh, &dir.marker()).await, Ok(()));
    }

    #[tokio::test(start_paused = true)]
    async fn an_unlocked_reading_keeps_the_marker_of_a_prompt() {
        let dir = Dir::new();
        let mut phone = ready(&dir);
        config::write_private(&dir.marker(), b"prompt").unwrap();
        unlock::seen_unlocked(&dir.marker());
        assert_eq!(unlock::run(&mut phone, &dir.marker()).await, Ok(false));
        assert!(dir.marker().exists());
        // And it stops the unlock too.
        phone.locked = true;
        assert_eq!(
            unlock::run(&mut phone, &dir.marker()).await,
            Err(Failure::Failed)
        );
        assert_eq!(phone.typed, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn three_in_five_minutes_go_alone_and_the_fourth_asks_the_owner() {
        let dir = Dir::new();
        let mut phone = ready(&dir);
        for _ in 0..3 {
            assert_eq!(run(&mut phone, &dir.marker()).await, Ok(()));
        }
        assert_eq!(phone.asked, 0);
        assert_eq!(run(&mut phone, &dir.marker()).await, Ok(()));
        assert_eq!((phone.asked, phone.typed), (1, 4));
        for refusal in [approvals::Refusal::Denied, approvals::Refusal::NoAnswer] {
            phone.owner = Err(refusal);
            let done = run(&mut phone, &dir.marker()).await;
            assert_eq!(done, Err(Refusal::App(refusal)));
        }
        assert_eq!(phone.typed, 4);
        assert!(!dir.marker().exists());
        // Five minutes later it goes alone again.
        phone.clock += 300;
        assert_eq!(run(&mut phone, &dir.marker()).await, Ok(()));
        assert_eq!((phone.asked, phone.typed), (3, 5));
    }

    #[tokio::test(start_paused = true)]
    async fn five_alone_per_unlock_and_only_an_unlock_with_the_pin_gives_more() {
        let dir = Dir::new();
        let mut phone = ready(&dir);
        for _ in 0..5 {
            phone.clock += 300;
            assert_eq!(run(&mut phone, &dir.marker()).await, Ok(()));
        }
        assert_eq!(phone.asked, 0);
        phone.clock += 3000;
        phone.owner = Err(approvals::Refusal::NoAnswer);
        let refused = Err(Refusal::App(approvals::Refusal::NoAnswer));
        assert_eq!(run(&mut phone, &dir.marker()).await, refused);
        // Also after a restart, and after Face ID opens it: no unlock with the PIN.
        unlock::seen_unlocked(&dir.marker());
        let mut face = Fake {
            readings: [Some(true), Some(false)].into(),
            ..Fake::default()
        };
        assert_eq!(unlock::run(&mut face, &dir.marker()).await, Ok(true));
        assert_eq!(run(&mut phone, &dir.marker()).await, refused);
        let mut fresh = Fake {
            clock: phone.clock + 300,
            ..Fake::default()
        };
        assert_eq!(unlock::run(&mut fresh, &dir.marker()).await, Ok(true));
        assert_eq!(run(&mut fresh, &dir.marker()).await, Ok(()));
        assert_eq!(fresh.asked, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn an_unlock_does_not_empty_the_five_minute_window() {
        let dir = Dir::new();
        let mut phone = ready(&dir);
        for _ in 0..3 {
            assert_eq!(run(&mut phone, &dir.marker()).await, Ok(()));
        }
        let mut relock = Fake::default();
        assert_eq!(unlock::run(&mut relock, &dir.marker()).await, Ok(true));
        assert_eq!(run(&mut phone, &dir.marker()).await, Ok(()));
        assert_eq!(phone.asked, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_record_of_the_old_count_asks_the_owner() {
        let dir = Dir::new();
        let mut phone = ready(&dir);
        std::fs::write(unlock::proven(&dir.marker()), "0").unwrap();
        assert_eq!(run(&mut phone, &dir.marker()).await, Ok(()));
        assert_eq!(phone.asked, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_lost_answer_is_not_ok_and_counts() {
        let dir = Dir::new();
        let mut phone = ready(&dir);
        phone.answer = Sent::Lost;
        for _ in 0..4 {
            assert_eq!(run(&mut phone, &dir.marker()).await, Err(Refusal::Unsure));
        }
        assert_eq!((phone.typed, phone.asked), (4, 1));
        assert!(!dir.marker().exists());
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_typed_if_the_attempt_cannot_be_written_down() {
        let dir = Dir::new();
        let mut phone = ready(&dir);
        phone.full_disk = Some(dir.marker());
        let stopped = Err(Refusal::Stopped(Failure::Marker));
        assert_eq!(run(&mut phone, &dir.marker()).await, stopped);
        assert_eq!(phone.typed, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_takeover_or_the_option_turned_off_while_the_pin_is_read_stops_it() {
        let dir = Dir::new();
        type Happens = (fn(&mut Fake), Failure);
        let cases: [Happens; 2] = [
            (
                |p| p.take_after = Some(Duration::ZERO),
                Failure::PersonControl,
            ),
            (|p| p.enabled = false, Failure::Off),
        ];
        for (happens, failure) in cases {
            let mut phone = ready(&dir);
            phone.on_pin = Some(happens);
            let done = run(&mut phone, &dir.marker()).await;
            assert_eq!(done, Err(Refusal::Stopped(failure)));
            assert_eq!(phone.typed, 0);
            assert!(!dir.marker().exists());
        }
    }
}
