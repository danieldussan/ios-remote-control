//! How much the video may send, for slow links, and the choosing of it by the lag.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::time::Instant;

/// Resolution and frames per second cannot be asked for, so a level is only a ceiling on
/// the bitrate. There are two: measured (L3), a moving screen does not go under about
/// 800 kb/s whatever lower ceiling is asked.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Normal,
    Light,
}

impl Level {
    /// Bits per second; `None` leaves the offer as it is.
    pub fn ceiling(self) -> Option<u64> {
        match self {
            Level::Normal => None,
            Level::Light => Some(600_000),
        }
    }
}

// The queue is a round trip minus the lowest one of the connection: what the video makes it
// wait. That zero is never forgotten: a later one may be taken with the link full.
// L3, hotspot, screen moving: with no ceiling the round trip was typically 550-676 ms
// (worst 3.5-5.6 s), about 500 ms of queue; at 600 kb/s, 266-278 ms (worst 0.4-0.6 s).
/// Between the two typical ones, and above a path that got 400 ms slower for good.
const SLOW: Duration = Duration::from_millis(450);
const SLOW_SAMPLES: u32 = 3;
/// Far over anything seen at 600 kb/s, well under the worst with no ceiling.
const STUCK: Duration = Duration::from_secs(2);
const STUCK_SAMPLES: u32 = 2;
/// Under the queue of a moving screen at 600 kb/s: only a quiet one, or a link with
/// room to spare, goes back up.
const CALM: Duration = Duration::from_millis(150);
/// A sample that never came counts as this.
pub const LOST: Duration = Duration::from_secs(8);
const WAIT: Duration = Duration::from_secs(60);
const LONGEST_WAIT: Duration = Duration::from_secs(600);
/// Down this soon after going up and the next wait doubles.
const TOO_SOON: Duration = Duration::from_secs(60);
/// Up for this long and the wait is the short one again.
const HELD_UP: Duration = Duration::from_secs(600);
/// The stream is being replaced.
const SETTLE: Duration = Duration::from_secs(5);
/// Longer between samples than the slowest one: the video was off, so nothing is in a row.
const GAP: Duration = Duration::from_secs(15);

/// Chooses a level from round trips. The clock is passed in.
pub struct Auto {
    level: Level,
    /// The lowest round trip of the connection.
    lowest: Option<Duration>,
    slow: u32,
    stuck: u32,
    calm_since: Option<Instant>,
    changed: Option<Instant>,
    last: Option<Instant>,
    went_up: Option<Instant>,
    wait: Duration,
}

impl Auto {
    pub fn at(level: Level) -> Auto {
        Auto {
            level,
            lowest: None,
            slow: 0,
            stuck: 0,
            calm_since: None,
            changed: None,
            last: None,
            went_up: None,
            wait: WAIT,
        }
    }

    pub fn level(&self) -> Level {
        self.level
    }

    /// A new connection may take another path: the level stays, what was measured goes.
    pub fn reconnected(&mut self) {
        self.lowest = None;
        self.restart_counts();
    }

    /// A round trip that only says what the path takes.
    fn seen(&mut self, taken: Duration) {
        self.lowest = Some(self.lowest.map_or(taken, |lowest| lowest.min(taken)));
    }

    fn restart_counts(&mut self) {
        (self.slow, self.stuck, self.calm_since) = (0, 0, None);
    }

    /// One round trip, or `None` for one that never came. Returns the new level, if it
    /// changes, and the queue that decided it.
    pub fn sample(&mut self, now: Instant, taken: Option<Duration>) -> Option<(Level, Duration)> {
        if self.last.replace(now).is_some_and(|at| now - at > GAP) {
            self.restart_counts();
        }
        if let Some(taken) = taken {
            self.seen(taken);
        }
        if self.changed.is_some_and(|at| now - at < SETTLE) {
            return None;
        }
        let queue = match taken {
            Some(taken) => taken - self.lowest.unwrap_or(taken),
            None => LOST,
        };
        self.slow = if queue >= SLOW { self.slow + 1 } else { 0 };
        self.stuck = if queue >= STUCK { self.stuck + 1 } else { 0 };
        self.calm_since = (queue < CALM).then(|| self.calm_since.unwrap_or(now));
        let level = match self.level {
            Level::Normal if self.slow >= SLOW_SAMPLES || self.stuck >= STUCK_SAMPLES => {
                if let Some(up) = self.went_up {
                    if now - up <= TOO_SOON {
                        self.wait = (self.wait * 2).min(LONGEST_WAIT);
                    } else if now - up >= HELD_UP {
                        self.wait = WAIT;
                    }
                }
                Level::Light
            }
            Level::Light if self.calm_since.is_some_and(|at| now - at >= self.wait) => {
                self.went_up = Some(now);
                Level::Normal
            }
            _ => return None,
        };
        self.level = level;
        self.changed = Some(now);
        self.restart_counts();
        Some((level, queue))
    }
}

/// A sample older than this says nothing about now.
const LAG_FOR: Duration = Duration::from_secs(10);

/// The level of one iPhone and who chooses it: the agent, until a person does.
pub struct Chooser {
    auto: bool,
    by_lag: Auto,
    lag: Option<(Instant, Duration)>,
}

impl Default for Chooser {
    fn default() -> Chooser {
        Chooser {
            auto: true,
            by_lag: Auto::at(Level::default()),
            lag: None,
        }
    }
}

impl Chooser {
    pub fn level(&self) -> Level {
        self.by_lag.level()
    }

    pub fn auto(&self) -> bool {
        self.auto
    }

    /// `None` leaves it to the agent, from the level in use.
    pub fn choose(&mut self, level: Option<Level>) {
        if level.is_none() && self.auto {
            return;
        }
        self.auto = level.is_none();
        // The counts start over; what the path takes is still true.
        self.by_lag = Auto {
            lowest: self.by_lag.lowest,
            ..Auto::at(level.unwrap_or(self.level()))
        };
        self.lag = None;
    }

    pub fn reconnected(&mut self) {
        self.by_lag.reconnected();
        self.lag = None;
    }

    /// Takes one round trip. The change it causes: from, to and the queue.
    pub fn sample(
        &mut self,
        now: Instant,
        taken: Option<Duration>,
    ) -> Option<(Level, Level, Duration)> {
        // A person chose: it is only remembered, for when automatic is chosen again.
        if !self.auto {
            if let Some(taken) = taken {
                self.seen(taken);
            }
            return None;
        }
        self.lag = taken.map(|taken| (now, taken));
        let from = self.level();
        let (to, queue) = self.by_lag.sample(now, taken)?;
        Some((from, to, queue))
    }

    /// A round trip over a connection without video, or one taken while it was off.
    pub fn seen(&mut self, taken: Duration) {
        self.by_lag.seen(taken);
    }

    /// The last round trip, while it is recent.
    pub fn lag(&self, now: Instant) -> Option<Duration> {
        let (_, taken) = self.lag.filter(|(at, _)| now - *at <= LAG_FOR)?;
        Some(taken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: Duration = Duration::from_secs(2);

    fn ms(n: u64) -> Option<Duration> {
        Some(Duration::from_millis(n))
    }

    /// Feeds a sample every two seconds; `trip` sees the level in use.
    struct Link {
        auto: Auto,
        now: Instant,
        changes: Vec<(u64, Level)>,
        started: Instant,
    }

    impl Link {
        fn new() -> Link {
            let now = Instant::now();
            Link {
                auto: Auto::at(Level::Normal),
                now,
                changes: Vec::new(),
                started: now,
            }
        }

        fn run(&mut self, secs: u64, trip: impl Fn(Level) -> Option<Duration>) -> Level {
            for _ in 0..secs / STEP.as_secs() {
                self.now += STEP;
                let taken = trip(self.auto.level());
                if let Some((level, _)) = self.auto.sample(self.now, taken) {
                    self.changes
                        .push(((self.now - self.started).as_secs(), level));
                }
            }
            self.auto.level()
        }

        /// A quiet screen first: it teaches what the link takes with nothing waiting.
        fn quiet() -> Link {
            let mut link = Link::new();
            link.run(20, |_| ms(80));
            link
        }
    }

    #[test]
    fn a_link_that_fills_goes_down_after_three_slow_samples() {
        let mut link = Link::quiet();
        assert_eq!(link.run(4, |_| ms(600)), Level::Normal);
        assert_eq!(link.run(2, |_| ms(600)), Level::Light);
    }

    #[test]
    fn one_bad_sample_does_nothing() {
        let mut link = Link::quiet();
        for _ in 0..10 {
            link.run(4, |_| ms(600));
            link.run(2, |_| ms(80));
        }
        link.run(2, |_| None);
        link.run(2, |_| ms(80));
        assert!(link.changes.is_empty(), "{:?}", link.changes);
    }

    #[test]
    fn a_stuck_link_goes_to_the_lightest_after_two() {
        let mut link = Link::quiet();
        assert_eq!(link.run(2, |_| ms(3500)), Level::Normal);
        assert_eq!(link.run(2, |_| ms(3500)), Level::Light);
        // Samples that never come count the same, and nothing is below the lightest.
        let mut link = Link::quiet();
        assert_eq!(link.run(4, |_| None), Level::Light);
        assert_eq!(link.run(120, |_| None), Level::Light);
        assert_eq!(link.changes.len(), 1);
    }

    #[test]
    fn it_recovers_after_a_calm_minute() {
        let mut link = Link::quiet();
        link.run(6, |_| ms(600));
        // The first five seconds after the change are ignored.
        assert_eq!(link.run(64, |_| ms(80)), Level::Light);
        assert_eq!(link.run(4, |_| ms(80)), Level::Normal);
        // Nothing is above normal.
        link.run(600, |_| ms(80));
        assert_eq!(link.changes.len(), 2);
    }

    #[test]
    fn a_link_that_only_takes_light_is_tried_less_and_less_often() {
        let mut link = Link::quiet();
        link.run(1800, |level| match level {
            Level::Normal => ms(600),
            Level::Light => ms(180),
        });
        let ups: Vec<u64> = link
            .changes
            .iter()
            .filter(|(_, level)| *level == Level::Normal)
            .map(|(at, _)| *at)
            .collect();
        // 180 ms is a queue of 100: calm enough to try again.
        assert!((3..=6).contains(&ups.len()), "{ups:?}");
        let waits: Vec<u64> = ups.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(waits.windows(2).all(|pair| pair[1] >= pair[0]), "{waits:?}");
        assert!(waits.iter().all(|wait| *wait <= 620), "{waits:?}");
    }

    #[test]
    fn the_wait_is_short_again_after_a_long_time_up() {
        let mut link = Link::quiet();
        link.run(6, |_| ms(600));
        link.run(70, |_| ms(80));
        link.run(10, |_| ms(600));
        link.run(140, |_| ms(80));
        assert_eq!(link.auto.level(), Level::Normal);
        link.run(700, |_| ms(80));
        link.run(10, |_| ms(600));
        assert_eq!(link.run(70, |_| ms(80)), Level::Normal);
    }

    #[test]
    fn a_path_slower_by_400_ms_for_good_does_not_go_down() {
        let mut link = Link::quiet();
        assert_eq!(link.run(900, |_| ms(480)), Level::Normal);
        assert!(link.changes.is_empty());
    }

    #[test]
    fn automatic_is_the_default_and_choosing_turns_it_off() {
        let mut chooser = Chooser::default();
        let now = Instant::now();
        assert!(chooser.auto());
        chooser.choose(Some(Level::Light));
        assert!(!chooser.auto());
        assert_eq!(chooser.level(), Level::Light);
        assert_eq!(chooser.sample(now, None), None);
        assert_eq!(chooser.lag(now), None);
        // Back to automatic from where it was.
        chooser.choose(None);
        assert!(chooser.auto());
        assert_eq!(chooser.level(), Level::Light);
    }

    #[test]
    fn the_lag_is_the_last_sample_while_recent() {
        let mut chooser = Chooser::default();
        let now = Instant::now();
        chooser.sample(now, ms(420));
        assert_eq!(chooser.lag(now + Duration::from_secs(10)), ms(420));
        assert_eq!(chooser.lag(now + Duration::from_secs(11)), None);
        chooser.sample(now, None);
        assert_eq!(chooser.lag(now), None);
    }

    #[test]
    fn choosing_automatic_on_a_link_already_full_goes_down() {
        let mut chooser = Chooser::default();
        let mut now = Instant::now();
        let mut feed = |chooser: &mut Chooser, trip| {
            now += STEP;
            chooser.sample(now, ms(trip));
        };
        feed(&mut chooser, 80);
        chooser.choose(Some(Level::Normal));
        (0..30).for_each(|_| feed(&mut chooser, 600));
        chooser.choose(None);
        (0..3).for_each(|_| feed(&mut chooser, 600));
        assert_eq!(chooser.level(), Level::Light);

        // Never quiet while the video was open: the other connection says what the path takes.
        let mut chooser = Chooser::default();
        chooser.choose(Some(Level::Normal));
        chooser.seen(Duration::from_millis(90));
        chooser.choose(None);
        (0..3).for_each(|_| feed(&mut chooser, 600));
        assert_eq!(chooser.level(), Level::Light);
    }

    #[test]
    fn minutes_moving_in_light_do_not_raise_the_zero() {
        let mut link = Link::quiet();
        link.run(1800, |level| match level {
            Level::Normal => ms(600),
            Level::Light => ms(270),
        });
        assert_eq!(link.auto.level(), Level::Light, "{:?}", link.changes);
        assert_eq!(link.changes.len(), 1, "{:?}", link.changes);
    }

    #[test]
    fn usb_never_moves() {
        let mut link = Link::new();
        link.run(900, |_| ms(4));
        link.run(60, |_| ms(30));
        assert!(link.changes.is_empty());
    }

    #[test]
    fn samples_apart_by_a_pause_are_not_in_a_row() {
        let mut link = Link::quiet();
        link.run(4, |_| ms(600));
        link.now += Duration::from_secs(60);
        assert_eq!(link.run(4, |_| ms(600)), Level::Normal);
        link.auto.reconnected();
        // The new path's own round trip is its lowest.
        assert_eq!(link.run(60, |_| ms(600)), Level::Normal);
    }
}
