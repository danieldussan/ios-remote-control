//! Types the saved PIN in the passcode prompt of an app. Nothing here can tell that prompt
//! from anything else on screen (the owner's decision), nor whether it took the PIN: so only
//! a PIN that has opened this iPhone is typed, once per request.

use std::path::Path;

use super::unlock::{self, Failure, Sent, Steps};
use crate::{config, device::model::Way, viewer::session::Command};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The iPhone is locked: this is for the unlock.
    Locked,
    /// The saved PIN has not opened it yet.
    Unproven,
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

/// Nothing but the PIN is sent: home, a swipe or a tap would close the prompt.
pub async fn run(steps: &mut impl Steps, marker: &Path) -> Result<(), Refusal> {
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
    if !unlock::proven(marker).exists() {
        return Err(Refusal::Unproven);
    }
    steps.take_turn()?;
    steps.check()?;
    let pin = steps.pin().await?;
    steps.watch();
    // The key store may have taken a minute: it may have locked, where this is a passcode try.
    unlocked(steps).await?;
    config::write_private(marker, b"prompt").map_err(|_| Failure::Marker)?;
    let sent = match steps.check() {
        Ok(()) => match steps.send(Command::Secret(pin)).await {
            Sent::No => Err(Failure::NoKeypad),
            // A lost answer may have typed it: the PIN is a good one, and it is not sent again.
            Sent::Done | Sent::Lost => Ok(()),
        },
        Err(stop) => Err(stop),
    };
    // Only a crash in between leaves it, and then nothing types until the PIN is saved again.
    let _ = std::fs::remove_file(marker);
    Ok(sent?)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{super::unlock::tests::*, *};

    /// Unlocked, with a PIN that opened it before.
    fn ready(dir: &Dir) -> Fake {
        std::fs::create_dir_all(dir.marker().parent().unwrap()).unwrap();
        std::fs::write(unlock::proven(&dir.marker()), "").unwrap();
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
}
