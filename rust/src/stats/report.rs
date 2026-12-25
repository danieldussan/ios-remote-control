//! The answer of `/api/devices/{id}/stats`; the contract is in
//! `docs/work/weak-networks/contracts.md`. Unknown is `null`, never 0.

use serde::Serialize;

use super::{Event, SAMPLE_SECS, Sample, Stats};
use crate::{activity::Link, viewer::level::Level};

const POINTS: u64 = 60;

/// How the tailnet reaches the iPhone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Path {
    /// `direct` or `relay`.
    pub kind: &'static str,
    /// Tailscale's code of the relay; `None` for a peer relay.
    pub relay: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub now: u64,
    pub minutes: u64,
    pub step: u64,
    pub points: Vec<Option<Sample>>,
    pub link: LinkReport,
    pub video: Video,
    pub captures: Captures,
    pub inputs: Inputs,
    pub events: Vec<Event>,
}

#[derive(Debug, Serialize)]
pub struct LinkReport {
    pub route: Option<Link>,
    pub path: Option<Path>,
    pub latency_ms: Option<u64>,
    pub connected_at: Option<u64>,
    pub last_contact: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct Video {
    pub state: &'static str,
    pub fps: u64,
    pub codec: Option<&'static str>,
    pub screen: Option<(u32, u32)>,
    pub level: Level,
    /// Whether the agent chooses it.
    pub auto: bool,
    /// The last round trip behind the video, while it is live; only automatic measures it.
    pub lag_ms: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct Captures {
    pub typical_ms: Option<u64>,
    pub typical_bytes: Option<u64>,
    pub failed: u64,
    pub total: u64,
}

#[derive(Debug, Serialize)]
pub struct Inputs {
    pub lost: u64,
}

fn median(values: impl Iterator<Item = u64>) -> Option<u64> {
    let mut values: Vec<u64> = values.collect();
    values.sort_unstable();
    values.get(values.len() / 2).copied()
}

impl Stats {
    /// `minutes` is 5, 30 or 60: 60 points of `minutes` seconds each. What only the
    /// session knows (path, codec, level, the video state) is left unknown or off.
    pub fn report(&self, minutes: u64, now: u64) -> Report {
        let latency_ms = self.latency_ms(now);
        let inner = self.lock();
        let per_point = (minutes / SAMPLE_SECS) as usize;
        let mut points: Vec<Option<Sample>> = vec![None; POINTS as usize];
        let step_ms = SAMPLE_SECS * 1000;
        // Steps back from now. Counted between neighbours, so that a timer that runs a
        // little late leaves no holes.
        let (mut back, mut newer) = (0, None);
        for &(at, sample) in inner.samples.iter().rev() {
            back += match newer.replace(at) {
                None => now.saturating_sub(at) / step_ms,
                Some(newer) => ((newer.saturating_sub(at) + step_ms / 2) / step_ms).max(1),
            };
            let point = back as usize / per_point;
            let Some(slot) = points.iter_mut().rev().nth(point) else {
                break;
            };
            let sum = slot.get_or_insert_default();
            sum.video += sample.video;
            sum.captures += sample.captures;
            sum.rest += sample.rest;
            sum.down |= sample.down;
        }
        Report {
            now,
            minutes,
            step: minutes,
            points,
            link: LinkReport {
                route: inner.route,
                path: None,
                latency_ms,
                connected_at: inner.connected_at,
                last_contact: inner.last_contact,
            },
            video: Video {
                state: "off",
                fps: inner.fps,
                codec: None,
                screen: inner.screen,
                level: Level::default(),
                auto: false,
                lag_ms: None,
            },
            captures: Captures {
                typical_ms: median(inner.good.iter().map(|good| good.0)),
                typical_bytes: median(inner.good.iter().map(|good| good.1)),
                failed: inner.failed,
                total: inner.captured,
            },
            inputs: Inputs {
                lost: inner.inputs_lost,
            },
            events: inner.events.iter().copied().collect(),
        }
    }
}
