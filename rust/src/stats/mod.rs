//! Traffic and health of one iPhone's connections, in memory. Numbers and enums only:
//! nothing here has room for a name, an address or an error text.

pub mod meter;
pub mod report;
#[cfg(test)]
mod tests;

use std::{
    collections::VecDeque,
    io::Cursor,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use serde::Serialize;

pub use meter::{Meter, Traffic};

use crate::activity::Link;

/// How often `sample` is meant to be called.
pub const SAMPLE_SECS: u64 = 5;
/// One hour.
const SAMPLES: usize = 720;
const GOOD_CAPTURES: usize = 20;
const EVENTS: usize = 50;
const LATENCY_FRESH_MS: u64 = 45_000;

/// Why a capture did not arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    Stalled,
    Link,
    Refused,
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Reason::Stalled => "the capture stopped arriving",
            Reason::Link => "the link failed",
            Reason::Refused => "the iPhone refused",
        })
    }
}

impl std::error::Error for Reason {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum What {
    Connected { link: Link },
    Dropped,
    Reconnected { seconds: u64 },
    Unreachable,
    CaptureFailed { reason: Reason },
    InputLost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Event {
    pub at: u64,
    #[serde(flatten)]
    pub what: What,
}

/// Bytes of one step of `SAMPLE_SECS`.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Sample {
    pub video: u64,
    pub captures: u64,
    pub rest: u64,
    /// Not connected at some moment of it.
    pub down: bool,
}

/// Times are Unix milliseconds.
#[derive(Default)]
struct Inner {
    /// When each one was taken: none are while the computer sleeps.
    samples: VecDeque<(u64, Sample)>,
    sampled: [u64; 3],
    route: Option<Link>,
    connected_at: Option<u64>,
    dropped_at: Option<u64>,
    /// Down since the last sample.
    was_down: bool,
    told_unreachable: bool,
    last_contact: Option<u64>,
    latency: Option<(u64, u64)>,
    /// Milliseconds and bytes, oldest first.
    good: VecDeque<(u64, u64)>,
    captured: u64,
    failed: u64,
    inputs_lost: u64,
    fps: u64,
    screen: Option<(u32, u32)>,
    /// Newest first.
    events: VecDeque<Event>,
}

impl Inner {
    fn event(&mut self, what: What, at: u64) {
        self.events.push_front(Event { at, what });
        self.events.truncate(EVENTS);
    }
}

#[derive(Default)]
pub struct Stats {
    traffic: Arc<Traffic>,
    pictures: AtomicU64,
    inner: Mutex<Inner>,
}

impl Stats {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// For a new connection to this iPhone.
    pub fn meter(&self) -> Meter {
        Meter {
            traffic: self.traffic.clone(),
            ..Meter::default()
        }
    }

    pub fn sample(&self, now: u64) {
        let totals = self.traffic.totals();
        let pictures = self.pictures.swap(0, Ordering::Relaxed);
        let mut inner = self.lock();
        let [video, captures, rest] = std::array::from_fn(|i| totals[i] - inner.sampled[i]);
        inner.sampled = totals;
        if video + captures + rest > 0 {
            inner.last_contact = Some(now);
        }
        let down = inner.connected_at.is_none() || inner.was_down;
        inner.was_down = false;
        inner.fps = pictures / SAMPLE_SECS;
        if inner.samples.len() == SAMPLES {
            inner.samples.pop_front();
        }
        let sample = Sample {
            video,
            captures,
            rest,
            down,
        };
        inner.samples.push_back((now, sample));
    }

    pub fn connected(&self, link: Link, now: u64) {
        let mut inner = self.lock();
        // The step in which it came up was down for a while.
        inner.was_down |= inner.connected_at.is_none();
        let what = match inner.dropped_at.take() {
            Some(at) => What::Reconnected {
                seconds: now.saturating_sub(at) / 1000,
            },
            None => What::Connected { link },
        };
        inner.event(what, now);
        inner.route = Some(link);
        inner.connected_at = Some(now);
        inner.last_contact = Some(now);
        inner.told_unreachable = false;
    }

    pub fn dropped(&self, now: u64) {
        let mut inner = self.lock();
        inner.connected_at = None;
        inner.latency = None;
        inner.was_down = true;
        inner.dropped_at = Some(now);
        inner.event(What::Dropped, now);
    }

    /// One event per outage, not per try.
    pub fn unreachable(&self, now: u64) {
        let mut inner = self.lock();
        if !std::mem::replace(&mut inner.told_unreachable, true) {
            inner.event(What::Unreachable, now);
        }
    }

    /// `took` includes the wait to connect again; `result` is the size of the image.
    pub fn capture(&self, took: Duration, result: Result<usize, Reason>, now: u64) {
        let mut inner = self.lock();
        inner.captured += 1;
        match result {
            Ok(bytes) => {
                if inner.good.len() == GOOD_CAPTURES {
                    inner.good.pop_front();
                }
                inner
                    .good
                    .push_back((took.as_millis() as u64, bytes as u64));
                inner.last_contact = Some(now);
            }
            Err(reason) => {
                inner.failed += 1;
                inner.event(What::CaptureFailed { reason }, now);
            }
        }
    }

    pub fn input_lost(&self, now: u64) {
        let mut inner = self.lock();
        inner.inputs_lost += 1;
        inner.event(What::InputLost, now);
    }

    pub fn latency(&self, took: Duration, now: u64) {
        let mut inner = self.lock();
        inner.latency = Some((took.as_millis() as u64, now));
        inner.last_contact = Some(now);
    }

    pub fn latency_ms(&self, now: u64) -> Option<u64> {
        let (latency, at) = self.lock().latency?;
        (now.saturating_sub(at) <= LATENCY_FRESH_MS).then_some(latency)
    }

    /// Width and height of the screen, once a capture was read.
    pub fn screen_size(&self) -> Option<(u32, u32)> {
        self.lock().screen
    }

    /// The size the iPhone says it has, until a capture says it.
    pub fn screen_hint(&self, size: (u32, u32)) {
        self.lock().screen.get_or_insert(size);
    }

    /// Takes the screen size from the header of a capture.
    pub fn screen(&self, image: &[u8]) {
        let size = image::ImageReader::new(Cursor::new(image))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok());
        if let Some(size) = size {
            self.lock().screen = Some(size);
        }
    }

    /// A picture of the video reached the viewers.
    pub fn picture(&self) {
        self.pictures.fetch_add(1, Ordering::Relaxed);
    }

    /// The video of a recording, which crosses no tunnel.
    pub fn replayed(&self, bytes: usize) {
        self.traffic
            .video
            .fetch_add(bytes as u64, Ordering::Relaxed);
    }
}
