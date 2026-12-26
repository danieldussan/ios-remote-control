//! The sequence that unlocks an iPhone or iPad with its PIN. The PIN is typed at most once per
//! lock, also across restarts, and only when a fresh reading says "locked".

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use tokio::time::{Instant, sleep};

use super::prompt;
use crate::{config, device::model::Way, secret::Secret, viewer::session::Command};

/// Measured by the live spike.
const WAIT_HOME: Duration = Duration::from_millis(1800);
const WAIT_SWIPE: Duration = Duration::from_millis(5000);
/// "Use passcode" on the Touch ID sheet, of 0..65535. Seen on one iPad, portrait.
const TAP_X: u16 = 32768;
const TAP_Y: u16 = 33685;
const TAP_HOLD: Duration = Duration::from_millis(60);
/// Not measured: the keypad comes right after the tap.
const WAIT_TAP: Duration = Duration::from_secs(2);
/// How long the iPhone gets to read unlocked after the PIN.
const WAIT_UNLOCK: Duration = Duration::from_secs(5);
const READ_EVERY: Duration = Duration::from_millis(500);

/// A swipe up from the bottom edge, as the spike did it.
const SWIPE_STEPS: u16 = 20;
const SWIPE_STEP: Duration = Duration::from_millis(12);
const SWIPE_X: u16 = 32768;
const SWIPE_Y: u16 = 64500;
const SWIPE_DY: u16 = 2200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The option is off.
    Off,
    /// Typed once for this lock and it did not open.
    Failed,
    /// Nothing was typed.
    NoKeypad,
    LockUnknown,
    PersonControl,
    AiBusy,
    KeyStore,
    /// The marker cannot be written.
    Marker,
    AccountClosed,
    UnknownDevice,
    /// An iPad whose lock screen is not known here.
    Unsupported,
}

/// What became of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    Done,
    /// Never left the agent.
    No,
    /// It left and no answer came.
    Lost,
}

/// What the sequence needs from one iPhone.
pub trait Steps {
    /// `None`: the reading failed.
    async fn locked(&mut self) -> Option<bool>;
    async fn send(&mut self, command: Command) -> Sent;
    /// Opens the video until the end: typing on a lock screen was only tried that way.
    fn watch(&mut self);
    fn enabled(&self) -> bool;
    /// By its model; fails when it is not offered or the model is not known yet.
    fn way(&self) -> Result<Way, Failure>;
    /// Takes the iPhone's lock, unless the caller already holds it.
    fn take_turn(&mut self) -> Result<(), Failure>;
    /// Why it must stop now: account, iPhone, option or who is in control.
    fn check(&mut self) -> Result<(), Failure>;
    async fn pin(&mut self) -> Result<Secret, Failure>;
}

fn forget(marker: &Path) {
    let _ = std::fs::remove_file(marker);
}

/// An unlocked iPhone allows another attempt only after one of the unlock's own, which is
/// an empty file: a prompt appears on an unlocked iPhone.
pub fn seen_unlocked(marker: &Path) {
    if std::fs::read(marker).is_ok_and(|by| by.is_empty()) {
        forget(marker);
    }
}

/// Exists while the saved PIN is known to open this iPhone; holds what prompts typed since.
pub fn proven(marker: &Path) -> PathBuf {
    marker.with_extension("ok")
}

async fn send(steps: &mut impl Steps, command: Command) -> Result<(), Failure> {
    match steps.send(command).await {
        Sent::Done => Ok(()),
        Sent::No | Sent::Lost => Err(Failure::NoKeypad),
    }
}

fn touch(contact: bool, step: u16) -> Command {
    Command::Touch {
        contact,
        x: SWIPE_X,
        y: SWIPE_Y - step * SWIPE_DY,
    }
}

async fn swipe_up(steps: &mut impl Steps) -> Result<(), Failure> {
    for step in 0..=SWIPE_STEPS {
        send(steps, touch(true, step)).await?;
        sleep(SWIPE_STEP).await;
    }
    send(steps, touch(false, SWIPE_STEPS)).await
}

async fn tap_passcode(steps: &mut impl Steps) -> Result<(), Failure> {
    let finger = |contact| Command::Touch {
        contact,
        x: TAP_X,
        y: TAP_Y,
    };
    send(steps, finger(true)).await?;
    sleep(TAP_HOLD).await;
    send(steps, finger(false)).await
}

/// Home, swipe or tap, and the reading right before typing. `false`: it opened by itself.
async fn reach_keypad(steps: &mut impl Steps, marker: &Path, way: Way) -> Result<bool, Failure> {
    send(steps, Command::Button("home")).await?;
    sleep(WAIT_HOME).await;
    steps.check()?;
    let wait = match way {
        Way::Swipe => {
            swipe_up(steps).await?;
            WAIT_SWIPE
        }
        // Without the sheet the tap does nothing, and the lock reading stays the gate.
        Way::TapPasscode => {
            tap_passcode(steps).await?;
            WAIT_TAP
        }
    };
    // Not before: the spike opened the video with the keypad up.
    steps.watch();
    // Face ID is tried first, or a finger on the sensor: either may open it.
    let end = Instant::now() + wait;
    while Instant::now() < end {
        sleep(READ_EVERY).await;
        steps.check()?;
        if steps.locked().await == Some(false) {
            return Ok(false);
        }
    }
    steps.check()?;
    // Before typing: a crash from here on must not end in a second attempt.
    config::write_private(marker, b"").map_err(|_| Failure::Marker)?;
    match steps.locked().await {
        Some(true) => Ok(true),
        Some(false) => Ok(false),
        None => {
            forget(marker);
            Err(Failure::NoKeypad)
        }
    }
}

/// Whether it was locked: unlocked now either way.
pub async fn run(steps: &mut impl Steps, marker: &Path) -> Result<bool, Failure> {
    match steps.locked().await {
        Some(true) => {}
        Some(false) => {
            seen_unlocked(marker);
            return Ok(false);
        }
        None => return Err(Failure::LockUnknown),
    }
    if !steps.enabled() {
        return Err(Failure::Off);
    }
    let way = steps.way()?;
    if marker.exists() {
        return Err(Failure::Failed);
    }
    steps.take_turn()?;
    steps.check()?;
    let pin = steps.pin().await?;
    if !reach_keypad(steps, marker, way).await? {
        forget(marker);
        return Ok(true);
    }
    // Somebody may have taken control while it was read.
    if let Err(stop) = steps.check() {
        forget(marker);
        return Err(stop);
    }
    if steps.send(Command::Secret(pin)).await == Sent::No {
        forget(marker);
        return Err(Failure::NoKeypad);
    }
    // A lost answer may still have opened it; if not, the marker stays.
    let end = Instant::now() + WAIT_UNLOCK;
    while Instant::now() < end {
        sleep(READ_EVERY).await;
        if steps.locked().await == Some(false) {
            // Without it only the prompts refuse to type.
            let _ = config::write_private(&proven(marker), prompt::FRESH.as_bytes());
            forget(marker);
            return Ok(true);
        }
    }
    forget(&proven(marker));
    Err(Failure::Failed)
}

#[cfg(test)]
pub(super) mod tests {
    use std::collections::VecDeque;

    use super::{super::approvals, *};

    pub const PIN: &str = "4821";

    /// An iPhone that opens with `PIN`.
    pub struct Fake {
        /// What the next readings say; then `locked`.
        pub readings: VecDeque<Option<bool>>,
        pub locked: bool,
        pub pin: &'static str,
        pub enabled: bool,
        pub typed: usize,
        pub touched: usize,
        pub way: Result<Way, Failure>,
        /// Where a finger landed, and the buttons pressed.
        pub sent: Vec<(u16, u16)>,
        /// A person takes control once this much has passed.
        pub take_after: Option<Duration>,
        pub since: Instant,
        /// What happens while the key store is read.
        pub on_pin: Option<fn(&mut Fake)>,
        /// What the agent hears after typing.
        pub answer: Sent,
        /// From the last check on, nothing can be written next to this marker.
        pub full_disk: Option<PathBuf>,
        /// What `now` says, and what the owner answers when asked.
        pub clock: u64,
        pub owner: Result<(), approvals::Refusal>,
        pub asked: usize,
    }

    impl Default for Fake {
        fn default() -> Fake {
            Fake {
                readings: VecDeque::new(),
                locked: true,
                pin: PIN,
                enabled: true,
                typed: 0,
                touched: 0,
                way: Ok(Way::Swipe),
                sent: Vec::new(),
                take_after: None,
                since: Instant::now(),
                on_pin: None,
                answer: Sent::Done,
                full_disk: None,
                clock: 1_000_000,
                owner: Ok(()),
                asked: 0,
            }
        }
    }

    impl prompt::Prompts for Fake {
        fn now(&self) -> u64 {
            self.clock
        }

        async fn approve(&mut self) -> Result<(), approvals::Refusal> {
            self.asked += 1;
            self.owner
        }
    }

    impl Steps for Fake {
        async fn locked(&mut self) -> Option<bool> {
            self.readings.pop_front().unwrap_or(Some(self.locked))
        }

        async fn send(&mut self, command: Command) -> Sent {
            match command {
                Command::Secret(secret) => {
                    self.typed += 1;
                    self.locked = secret.expose() != self.pin;
                    return self.answer;
                }
                Command::Touch { contact, x, y } => {
                    self.touched += 1;
                    if contact {
                        self.sent.push((x, y));
                    }
                }
                _ => self.touched += 1,
            }
            Sent::Done
        }

        fn watch(&mut self) {}

        fn way(&self) -> Result<Way, Failure> {
            self.way
        }

        fn enabled(&self) -> bool {
            self.enabled
        }

        fn take_turn(&mut self) -> Result<(), Failure> {
            Ok(())
        }

        fn check(&mut self) -> Result<(), Failure> {
            if !self.enabled {
                return Err(Failure::Off);
            }
            if let Some(marker) = self.full_disk.as_ref().filter(|marker| marker.exists()) {
                let temporary = marker.with_extension(format!("tmp{}", std::process::id()));
                std::fs::create_dir_all(temporary).unwrap();
            }
            match self.take_after {
                Some(after) if self.since.elapsed() >= after => Err(Failure::PersonControl),
                _ => Ok(()),
            }
        }

        async fn pin(&mut self) -> Result<Secret, Failure> {
            if let Some(happens) = self.on_pin {
                happens(self);
            }
            Ok(Secret::new(PIN.into()))
        }
    }

    pub struct Dir(pub PathBuf);

    impl Dir {
        pub fn new() -> Dir {
            Dir(std::env::temp_dir().join(format!("iosrc-unlock-{}", uuid::Uuid::new_v4())))
        }

        pub fn marker(&self) -> PathBuf {
            self.0.join("unlock/a1b2c3d4.tried")
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_locked_iphone_is_opened_once_and_an_open_one_is_left_alone() {
        let dir = Dir::new();
        let mut phone = Fake::default();
        assert_eq!(run(&mut phone, &dir.marker()).await, Ok(true));
        assert_eq!(phone.typed, 1);
        assert!(!dir.marker().exists());
        let touched = phone.touched;
        assert_eq!(run(&mut phone, &dir.marker()).await, Ok(false));
        assert_eq!((phone.typed, phone.touched), (1, touched));
    }

    #[tokio::test(start_paused = true)]
    async fn face_id_before_typing_means_the_pin_is_never_sent() {
        let dir = Dir::new();
        // Opened during the wait after the swipe, and right before typing.
        for readings in [
            vec![Some(true), Some(false)],
            [vec![Some(true); 11], vec![Some(false)]].concat(),
        ] {
            let mut phone = Fake {
                readings: readings.into(),
                ..Fake::default()
            };
            assert_eq!(run(&mut phone, &dir.marker()).await, Ok(true));
            assert_eq!(phone.typed, 0);
            assert!(phone.touched > 1, "it swipes up before answering");
            assert!(!dir.marker().exists());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_wrong_pin_is_typed_once_also_after_a_restart() {
        let dir = Dir::new();
        let wrong = || Fake {
            pin: "0000",
            ..Fake::default()
        };
        let mut phone = wrong();
        assert_eq!(run(&mut phone, &dir.marker()).await, Err(Failure::Failed));
        assert_eq!(run(&mut phone, &dir.marker()).await, Err(Failure::Failed));
        assert_eq!(phone.typed, 1);
        // Another process over the same folder.
        let mut again = wrong();
        assert_eq!(run(&mut again, &dir.marker()).await, Err(Failure::Failed));
        assert_eq!((again.typed, again.touched), (0, 0));
        // Seen unlocked: allowed again.
        again.locked = false;
        assert_eq!(run(&mut again, &dir.marker()).await, Ok(false));
        again.locked = true;
        assert_eq!(run(&mut again, &dir.marker()).await, Err(Failure::Failed));
        assert_eq!(again.typed, 1);
        // A new PIN removes the marker.
        std::fs::remove_file(dir.marker()).unwrap();
        let mut fresh = Fake::default();
        assert_eq!(run(&mut fresh, &dir.marker()).await, Ok(true));
    }

    #[tokio::test(start_paused = true)]
    async fn taking_control_in_any_wait_stops_it_before_typing() {
        for after in [0, 1, 1900, 3000, 6500] {
            let dir = Dir::new();
            let mut phone = Fake {
                take_after: Some(Duration::from_millis(after)),
                ..Fake::default()
            };
            let done = run(&mut phone, &dir.marker()).await;
            assert_eq!(done, Err(Failure::PersonControl), "{after} ms");
            assert_eq!(phone.typed, 0, "{after} ms");
            assert!(!dir.marker().exists());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_typed_without_a_locked_reading_the_option_or_the_marker() {
        let dir = Dir::new();
        let mut unknown = Fake {
            readings: [None].into(),
            ..Fake::default()
        };
        let done = run(&mut unknown, &dir.marker()).await;
        assert_eq!(done, Err(Failure::LockUnknown));
        assert_eq!(unknown.touched, 0);

        // Unknown right before typing: the keypad may be showing, so not `LockUnknown`.
        let mut late = Fake {
            readings: [vec![Some(true); 11], vec![None]].concat().into(),
            ..Fake::default()
        };
        assert_eq!(run(&mut late, &dir.marker()).await, Err(Failure::NoKeypad));
        assert_eq!(late.typed, 0);
        assert!(!dir.marker().exists());

        let mut off = Fake {
            enabled: false,
            ..Fake::default()
        };
        assert_eq!(run(&mut off, &dir.marker()).await, Err(Failure::Off));
        assert_eq!((off.typed, off.touched), (0, 0));

        // A file where the folder should be.
        let dir = Dir::new();
        std::fs::create_dir_all(&dir.0).unwrap();
        std::fs::write(dir.0.join("unlock"), "").unwrap();
        let mut phone = Fake::default();
        assert_eq!(run(&mut phone, &dir.marker()).await, Err(Failure::Marker));
        assert_eq!(phone.typed, 0);
    }

    fn ipad() -> Fake {
        Fake {
            way: Ok(Way::TapPasscode),
            ..Fake::default()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_ipad_gets_one_tap_on_use_passcode_and_no_swipe() {
        let dir = Dir::new();
        let mut pad = ipad();
        assert_eq!(run(&mut pad, &dir.marker()).await, Ok(true));
        assert_eq!(pad.sent, [(32768, 33685)]);
        // Home, finger down, finger up.
        assert_eq!((pad.touched, pad.typed), (3, 1));
        assert!(!dir.marker().exists());
    }

    #[tokio::test(start_paused = true)]
    async fn an_ipad_opened_or_taken_before_typing_gets_no_pin() {
        let dir = Dir::new();
        let mut opened = Fake {
            readings: [Some(true), Some(false)].into(),
            ..ipad()
        };
        assert_eq!(run(&mut opened, &dir.marker()).await, Ok(true));
        assert_eq!(opened.typed, 0);
        for after in [0, 1900, 3000] {
            let mut taken = Fake {
                take_after: Some(Duration::from_millis(after)),
                ..ipad()
            };
            let done = run(&mut taken, &dir.marker()).await;
            assert_eq!(done, Err(Failure::PersonControl), "{after} ms");
            assert_eq!(taken.typed, 0, "{after} ms");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_model_that_is_not_offered_is_not_touched() {
        let dir = Dir::new();
        for failure in [Failure::Unsupported, Failure::LockUnknown] {
            let mut pad = Fake {
                way: Err(failure),
                ..Fake::default()
            };
            assert_eq!(run(&mut pad, &dir.marker()).await, Err(failure));
            assert_eq!((pad.touched, pad.typed), (0, 0));
        }
    }
}
