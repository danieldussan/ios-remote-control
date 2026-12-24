//! Developer Mode wizard. The iPhone never reboots by itself and asks for the
//! passcode afterwards, so this watches it and tells the panel what to do.

use std::{sync::Arc, time::Duration};

use tokio::time::{Instant, sleep};

use crate::{
    device::lockdown::{self, DeviceError, DeviceInfo, Which},
    registry::Registry,
};

/// What the wizard needs from the iPhone, so tests can script one.
#[allow(async_fn_in_trait)]
pub trait Backend {
    async fn present(&self) -> Result<bool, DeviceError>;
    async fn detect(&self) -> Result<DeviceInfo, DeviceError>;
    async fn status(&self) -> Result<bool, DeviceError>;
    async fn reveal(&self) -> Result<(), DeviceError>;
    async fn enable(&self) -> Result<(), DeviceError>;
    async fn accept(&self) -> Result<(), DeviceError>;
}

/// The iPhone on the cable that belongs to one entry of the registry.
#[derive(Default)]
pub struct Usb(Option<(Arc<Registry>, String)>);

impl Usb {
    pub fn new(registry: Arc<Registry>, id: String) -> Usb {
        Usb(Some((registry, id)))
    }

    /// Read on every call: the entry may get its iPhone meanwhile. Without an
    /// entry (the command line), the first one on the cable.
    fn which(&self) -> Which {
        match &self.0 {
            Some((registry, id)) => registry.which(id),
            None => Which::Unclaimed(Vec::new()),
        }
    }
}

impl Backend for Usb {
    async fn present(&self) -> Result<bool, DeviceError> {
        lockdown::present(&self.which()).await
    }
    async fn detect(&self) -> Result<DeviceInfo, DeviceError> {
        lockdown::detect(&self.which()).await
    }
    async fn status(&self) -> Result<bool, DeviceError> {
        lockdown::developer_mode(&self.which()).await
    }
    async fn reveal(&self) -> Result<(), DeviceError> {
        lockdown::reveal(&self.which()).await
    }
    async fn enable(&self) -> Result<(), DeviceError> {
        lockdown::enable(&self.which()).await
    }
    async fn accept(&self) -> Result<(), DeviceError> {
        lockdown::accept(&self.which()).await
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    NoUsbmuxd,
    NoDevice,
    NotTrusted,
    /// iOS below 16 has no Developer Mode.
    NotNeeded,
    /// Developer Mode is off.
    Ready,
    Working,
    Waiting,
    Success,
    Error,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::NoUsbmuxd => "no_usbmuxd",
            State::NoDevice => "no_device",
            State::NotTrusted => "not_trusted",
            State::NotNeeded => "not_needed",
            State::Ready => "ready",
            State::Working => "working",
            State::Waiting => "waiting",
            State::Success => "success",
            State::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The user turns it on in Settings and reboots.
    Settings,
    Rebooting,
    Locked,
    /// The iPhone shows the question to accept.
    Confirm,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Settings => "settings",
            Phase::Rebooting => "rebooting",
            Phase::Locked => "locked",
            Phase::Confirm => "confirm",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub state: State,
    pub phase: Option<Phase>,
    pub device: Option<DeviceInfo>,
    pub detail: String,
}

fn event(state: State) -> Event {
    Event {
        state,
        phase: None,
        device: None,
        detail: String::new(),
    }
}

fn waiting(phase: Phase) -> Event {
    Event {
        phase: Some(phase),
        ..event(State::Waiting)
    }
}

fn with_detail(state: State, detail: impl ToString) -> Event {
    Event {
        detail: detail.to_string(),
        ..event(state)
    }
}

const TICK: Duration = Duration::from_secs(2);
const ACCEPT_EVERY: Duration = Duration::from_secs(10);
const WATCH_CAP: Duration = Duration::from_secs(15 * 60);

/// Hands the event to the caller and also returns it: the last one is the result.
fn last(emit: &mut impl FnMut(&Event), event: Event) -> Event {
    emit(&event);
    event
}

pub struct Wizard<B> {
    pub backend: B,
}

impl<B: Backend> Wizard<B> {
    /// Detects the iPhone and reads the mode, retrying while it is locked (it
    /// always is after a reboot) or absent.
    pub async fn check(&self, mut emit: impl FnMut(&Event)) -> Event {
        emit(&with_detail(State::Working, "detect"));
        let end = Instant::now() + WATCH_CAP;
        let mut shown = None;
        loop {
            let read = match self.backend.detect().await {
                Ok(device) if (1..16).contains(&device.ios_major()) => {
                    let found = Event {
                        device: Some(device),
                        ..event(State::NotNeeded)
                    };
                    return last(&mut emit, found);
                }
                Ok(device) => self.backend.status().await.map(|on| (device, on)),
                Err(error) => Err(error),
            };
            match read {
                Ok((device, on)) => {
                    let state = if on { State::Success } else { State::Ready };
                    let found = Event {
                        device: Some(device),
                        ..event(state)
                    };
                    return last(&mut emit, found);
                }
                Err(DeviceError::Locked) => {
                    emit(&waiting(Phase::Locked));
                    shown = None;
                }
                Err(error @ (DeviceError::NoUsbmuxd | DeviceError::NoDevice)) => {
                    let state = if error == DeviceError::NoUsbmuxd {
                        State::NoUsbmuxd
                    } else {
                        State::NoDevice
                    };
                    if shown != Some(state) {
                        emit(&event(state));
                        shown = Some(state);
                    }
                }
                Err(error @ DeviceError::NotTrusted) => {
                    return last(&mut emit, with_detail(State::NotTrusted, error));
                }
                Err(error) => return last(&mut emit, with_detail(State::Error, error)),
            }
            if Instant::now() >= end {
                return last(&mut emit, with_detail(State::Error, "watch_timeout"));
            }
            sleep(TICK).await;
        }
    }

    /// Reveals and enables the mode, then watches until it is on.
    pub async fn activate(&self, mut emit: impl FnMut(&Event)) -> Event {
        emit(&with_detail(State::Working, "reveal"));
        match self.backend.reveal().await {
            Ok(()) => {
                emit(&with_detail(State::Working, "enable"));
                match self.backend.enable().await {
                    Ok(()) => {}
                    Err(DeviceError::NoDevice) => {
                        return last(&mut emit, event(State::NoDevice));
                    }
                    Err(DeviceError::PasscodeSet) => emit(&with_detail(
                        State::Working,
                        "enable: passcode set, manual in Settings",
                    )),
                    // The reboot may cut the connection: keep watching.
                    Err(error) => {
                        emit(&with_detail(State::Working, format!("enable: {error}")));
                    }
                }
            }
            Err(DeviceError::NoDevice) => return last(&mut emit, event(State::NoDevice)),
            Err(error) => emit(&with_detail(State::Working, format!("reveal: {error}"))),
        }
        self.watch(emit).await
    }

    async fn watch(&self, mut emit: impl FnMut(&Event)) -> Event {
        let end = Instant::now() + WATCH_CAP;
        let mut phase = Phase::Settings;
        emit(&waiting(phase));
        let mut rebooted = false;
        let mut accepted: Option<Instant> = None;
        loop {
            let read = match self.backend.present().await {
                Ok(true) => self.backend.status().await,
                Ok(false) => Err(DeviceError::NoDevice),
                Err(error) => Err(error),
            };
            let next = match read {
                Ok(true) => return last(&mut emit, event(State::Success)),
                Ok(false) if rebooted => {
                    if accepted.is_none_or(|at| at.elapsed() >= ACCEPT_EVERY) {
                        accepted = Some(Instant::now());
                        // Refused until the question is on screen.
                        let _ = self.backend.accept().await;
                    }
                    Phase::Confirm
                }
                Ok(false) => Phase::Settings,
                Err(DeviceError::NoDevice | DeviceError::NoUsbmuxd) => {
                    rebooted = true;
                    Phase::Rebooting
                }
                Err(DeviceError::Locked) => Phase::Locked,
                Err(_) => phase,
            };
            if next != phase {
                phase = next;
                emit(&waiting(phase));
            }
            if Instant::now() >= end {
                return last(&mut emit, with_detail(State::Error, "watch_timeout"));
            }
            sleep(TICK).await;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{cell::RefCell, collections::HashMap, collections::VecDeque};

    use super::*;

    #[derive(Clone)]
    pub enum Answer {
        Yes,
        No,
        Ios(&'static str),
        Fail(DeviceError),
    }
    use Answer::{Fail, Ios, No, Yes};

    /// Each method consumes its own answers; the last one repeats.
    #[derive(Default)]
    pub struct Script {
        answers: RefCell<HashMap<&'static str, VecDeque<Answer>>>,
        pub calls: RefCell<Vec<&'static str>>,
    }

    impl Script {
        pub fn with(mut self, name: &'static str, answers: &[Answer]) -> Script {
            self.answers
                .get_mut()
                .insert(name, answers.iter().cloned().collect());
            self
        }

        fn next(&self, name: &'static str) -> Option<Answer> {
            self.calls.borrow_mut().push(name);
            let mut all = self.answers.borrow_mut();
            let queue = all.get_mut(name)?;
            if queue.len() > 1 {
                queue.pop_front()
            } else {
                queue.front().cloned()
            }
        }

        fn flag(&self, name: &'static str, default: bool) -> Result<bool, DeviceError> {
            match self.next(name) {
                Some(Fail(error)) => Err(error),
                Some(Yes) => Ok(true),
                Some(No) => Ok(false),
                _ => Ok(default),
            }
        }
    }

    impl Backend for Script {
        async fn present(&self) -> Result<bool, DeviceError> {
            self.flag("present", true)
        }
        async fn detect(&self) -> Result<DeviceInfo, DeviceError> {
            let ios = match self.next("detect") {
                Some(Fail(error)) => return Err(error),
                Some(Ios(version)) => version,
                _ => "18.1",
            };
            Ok(DeviceInfo {
                ios: ios.into(),
                ..DeviceInfo::default()
            })
        }
        async fn status(&self) -> Result<bool, DeviceError> {
            self.flag("status", false)
        }
        async fn reveal(&self) -> Result<(), DeviceError> {
            self.flag("reveal", true).map(drop)
        }
        async fn enable(&self) -> Result<(), DeviceError> {
            self.flag("enable", true).map(drop)
        }
        async fn accept(&self) -> Result<(), DeviceError> {
            self.flag("accept", true).map(drop)
        }
    }

    async fn check(script: Script) -> Vec<Event> {
        let mut events = Vec::new();
        let wizard = Wizard { backend: script };
        wizard.check(|e| events.push(e.clone())).await;
        events
    }

    async fn activate(script: Script) -> (Vec<Event>, Vec<&'static str>) {
        let mut events = Vec::new();
        let wizard = Wizard { backend: script };
        wizard.activate(|e| events.push(e.clone())).await;
        (events, wizard.backend.calls.into_inner())
    }

    fn phases(events: &[Event]) -> Vec<Phase> {
        events.iter().filter_map(|e| e.phase).collect()
    }

    fn states(events: &[Event]) -> Vec<State> {
        events.iter().map(|e| e.state).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn check_reports_on_off_and_old_ios() {
        let end = async |s| check(s).await.pop().unwrap();
        let on = end(Script::default().with("status", &[Yes])).await;
        assert_eq!(on.state, State::Success);
        let off = end(Script::default()).await;
        assert_eq!(off.state, State::Ready);
        assert_eq!(off.device.unwrap().ios, "18.1");
        let old = end(Script::default().with("detect", &[Ios("15.8")])).await;
        assert_eq!(old.state, State::NotNeeded);
    }

    #[tokio::test(start_paused = true)]
    async fn check_retries_while_locked() {
        let locked = Fail(DeviceError::Locked);
        let script = Script::default().with("status", &[locked.clone(), locked, Yes]);
        let events = check(script).await;
        assert_eq!(phases(&events), [Phase::Locked, Phase::Locked]);
        assert_eq!(events.last().unwrap().state, State::Success);
    }

    #[tokio::test(start_paused = true)]
    async fn check_stops_when_not_trusted() {
        let script = Script::default().with("detect", &[Fail(DeviceError::NotTrusted)]);
        assert_eq!(
            states(&check(script).await),
            [State::Working, State::NotTrusted]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn check_publishes_an_absence_once_and_recovers() {
        let gone = Fail(DeviceError::NoDevice);
        let daemon = Fail(DeviceError::NoUsbmuxd);
        let script = Script::default().with("detect", &[daemon, gone.clone(), gone, Ios("27.0")]);
        assert_eq!(
            states(&check(script).await),
            [
                State::Working,
                State::NoUsbmuxd,
                State::NoDevice,
                State::Ready
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn activation_follows_the_reboot() {
        let script = Script::default()
            .with("present", &[Yes, Yes, No, No, Yes])
            .with("status", &[No, No, No, Yes]);
        let (events, calls) = activate(script).await;
        assert_eq!(
            phases(&events),
            [Phase::Settings, Phase::Rebooting, Phase::Confirm]
        );
        assert_eq!(events.last().unwrap().state, State::Success);
        assert!(calls.contains(&"accept"));
    }

    #[tokio::test(start_paused = true)]
    async fn the_question_is_answered_at_most_every_10_seconds() {
        let script = Script::default().with("present", &[No, Yes]).with(
            "status",
            &std::iter::repeat_n(No, 11).chain([Yes]).collect::<Vec<_>>(),
        );
        let (_, calls) = activate(script).await;
        // 22 seconds of confirm: at 0, 10 and 20.
        assert_eq!(calls.iter().filter(|c| **c == "accept").count(), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn a_passcode_or_a_dropped_enable_keeps_watching() {
        for error in [
            DeviceError::PasscodeSet,
            DeviceError::Other("closed".into()),
        ] {
            let script = Script::default()
                .with("enable", &[Fail(error)])
                .with("status", &[Yes]);
            let (events, _) = activate(script).await;
            assert_eq!(events.last().unwrap().state, State::Success);
        }
        let script = Script::default()
            .with("enable", &[Fail(DeviceError::PasscodeSet)])
            .with("status", &[Yes]);
        let (events, _) = activate(script).await;
        assert!(events.iter().any(|e| e.detail.contains("passcode")));
    }

    #[tokio::test(start_paused = true)]
    async fn activation_without_a_device_ends() {
        let script = Script::default().with("reveal", &[Fail(DeviceError::NoDevice)]);
        let (events, _) = activate(script).await;
        assert_eq!(events.last().unwrap().state, State::NoDevice);
    }

    #[tokio::test(start_paused = true)]
    async fn watching_gives_up_after_15_minutes() {
        let start = Instant::now();
        let (events, _) = activate(Script::default()).await;
        assert_eq!(events.last().unwrap().detail, "watch_timeout");
        assert_eq!(start.elapsed(), WATCH_CAP);
    }
}
