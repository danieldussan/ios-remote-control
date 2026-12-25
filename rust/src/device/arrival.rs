//! Waiting for a capture: it is cut when it stops arriving, not for being slow.

use std::{pin::pin, time::Duration};

use idevice::IdeviceError;
use tokio::time::{Instant, MissedTickBehavior, interval};

use crate::stats::Reason;

/// This long without a new byte and no more are coming.
const SILENCE: Duration = Duration::from_secs(20);
/// However steady the trickle.
const CEILING: Duration = Duration::from_secs(150);

/// All the light way has, before a whole capture is taken instead.
pub const LIGHT_WITHIN: Duration = Duration::from_secs(20);

/// What whoever asked for a capture waits: one ahead of it in the queue, then its own,
/// each after trying the light way.
pub const QUEUED_WITHIN: Duration =
    Duration::from_secs(2 * (CEILING.as_secs() + LIGHT_WITHIN.as_secs()) + 10);

/// Runs `work` while `received`, the bytes of its connection, keeps growing.
pub async fn arriving<T>(
    received: impl Fn() -> u64,
    work: impl Future<Output = anyhow::Result<T>>,
) -> anyhow::Result<T> {
    let mut work = pin!(work);
    let started = Instant::now();
    let (mut seen, mut since) = (received(), started);
    let mut tick = interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            done = &mut work => return done,
            _ = tick.tick() => {}
        }
        let (now, got) = (Instant::now(), received());
        if got != seen {
            (seen, since) = (got, now);
        }
        if now - since >= SILENCE || now - started >= CEILING {
            return Err(Reason::Stalled.into());
        }
    }
}

/// The iPhone answered and said no, as opposed to an answer that never arrived.
pub fn refused(error: &IdeviceError) -> bool {
    !matches!(error, IdeviceError::Socket(_) | IdeviceError::Timeout)
}

/// Why a capture that failed with `error` did not arrive.
pub fn reason(error: &anyhow::Error) -> Reason {
    if let Some(reason) = error.downcast_ref::<Reason>() {
        return *reason;
    }
    match error.downcast_ref::<IdeviceError>() {
        Some(answer) if refused(answer) => Reason::Refused,
        _ => Reason::Link,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use tokio::time::sleep;

    use super::*;

    /// Work that takes `seconds`, receiving a byte every `every` of them.
    async fn run(seconds: u64, every: Option<u64>) -> (Option<Reason>, u64) {
        let bytes = AtomicU64::new(0);
        let started = Instant::now();
        let work = async {
            for second in 1..=seconds {
                sleep(Duration::from_secs(1)).await;
                if every.is_some_and(|every| second % every == 0) {
                    bytes.fetch_add(1, Ordering::Relaxed);
                }
            }
            anyhow::Ok(())
        };
        let done = arriving(|| bytes.load(Ordering::Relaxed), work).await;
        let why = done.err().map(|error| reason(&error));
        (why, started.elapsed().as_secs())
    }

    #[tokio::test(start_paused = true)]
    async fn a_capture_that_keeps_arriving_is_not_cut() {
        assert_eq!(run(100, Some(15)).await, (None, 100));
    }

    #[tokio::test(start_paused = true)]
    async fn silence_is_a_stall_and_a_trickle_has_a_ceiling() {
        assert_eq!(run(100, None).await, (Some(Reason::Stalled), 20));
        assert_eq!(run(600, Some(1)).await, (Some(Reason::Stalled), 150));
    }

    #[test]
    fn only_an_answer_of_the_iphone_is_a_refusal() {
        let why = |error: IdeviceError| reason(&anyhow::Error::new(error).context("capture"));
        let socket = std::io::Error::from(std::io::ErrorKind::BrokenPipe);
        assert_eq!(why(IdeviceError::Socket(socket)), Reason::Link);
        assert_eq!(why(IdeviceError::Timeout), Reason::Link);
        let answer = IdeviceError::UnexpectedResponse("no".into());
        assert!(refused(&answer));
        assert_eq!(why(answer), Reason::Refused);
        assert_eq!(reason(&anyhow::anyhow!("tunnel: timed out")), Reason::Link);
    }
}
