//! Held while a secret or a PIN is typed: no picture of it is taken or kept.

use std::sync::Arc;

use tokio::sync::watch;

#[derive(Clone, Default)]
pub struct Private(Arc<watch::Sender<State>>);

#[derive(Default)]
struct State {
    holds: u32,
    /// Moves on with every hold: what saw it move may show what was typed.
    stamp: u64,
}

/// The screen is private while this lives.
pub struct Hold(Private);

impl Drop for Hold {
    fn drop(&mut self) {
        self.0.0.send_modify(|state| state.holds -= 1);
    }
}

impl Private {
    pub fn hold(&self) -> Hold {
        self.0.send_modify(|state| {
            state.holds += 1;
            state.stamp += 1;
        });
        Hold(self.clone())
    }

    pub fn held(&self) -> bool {
        self.0.borrow().holds > 0
    }

    pub fn stamp(&self) -> u64 {
        self.0.borrow().stamp
    }

    /// Runs `work` while nothing is private. One that a hold crosses is dropped where it
    /// is and, once released, started again.
    pub async fn unseen<T>(&self, mut work: impl AsyncFnMut() -> T) -> T {
        let mut state = self.0.subscribe();
        loop {
            // Neither wait can fail: `self` holds the sender.
            let free = state.wait_for(|state| state.holds == 0).await;
            let Ok(before) = free.map(|state| state.stamp) else {
                continue;
            };
            let done = tokio::select! {
                biased;
                _ = state.wait_for(|state| state.stamp != before) => continue,
                done = work() => done,
            };
            if self.stamp() == before {
                return done;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, time::Duration};

    use tokio::time::{sleep, timeout};

    use super::*;

    /// A capture of 10 s that says which attempt it was.
    async fn picture(taken: &Cell<u32>) -> u32 {
        taken.set(taken.get() + 1);
        let attempt = taken.get();
        sleep(Duration::from_secs(10)).await;
        attempt
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_taken_while_held() {
        let private = Private::default();
        let taken = Cell::new(0);
        let (first, second) = (private.hold(), private.hold());
        let mut capture = std::pin::pin!(private.unseen(async || picture(&taken).await));
        let wait = Duration::from_secs(60);
        assert!(timeout(wait, &mut capture).await.is_err());
        drop(first);
        assert!(timeout(wait, &mut capture).await.is_err());
        assert_eq!(taken.get(), 0);
        drop(second);
        assert_eq!(capture.await, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_capture_that_a_hold_crosses_is_taken_again_after_it() {
        let private = Private::default();
        let taken = Cell::new(0);
        let capture = private.unseen(async || picture(&taken).await);
        let typing = async {
            sleep(Duration::from_secs(3)).await;
            // Over before the capture would have ended.
            drop(private.hold());
        };
        assert_eq!(tokio::join!(capture, typing).0, 2);
    }
}
