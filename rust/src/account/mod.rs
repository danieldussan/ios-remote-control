//! The account: who is signed in and whether use is allowed.

mod http;
pub mod lease;
mod login;
mod store;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use tokio::sync::watch;

pub use http::Settings;
pub use login::Pending;
use store::{Data, Refusal, Tokens};

/// A lease this young is trusted without asking.
const FRESH: u64 = 15 * 60;
/// After no clear answer, when to ask again.
pub(crate) const RETRY_EVERY: Duration = Duration::from_secs(30);
/// Renew a little before the access token runs out.
const RENEW_BEFORE: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
    Checking,
    SignedOut,
    SigningIn,
    Active {
        /// Set while the service cannot be reached: when the lease runs out.
        #[serde(skip_serializing_if = "Option::is_none")]
        grace_until: Option<u64>,
    },
    Inactive,
    Suspended,
    Offline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    #[serde(flatten)]
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_url: Option<String>,
}

/// What this process last heard from the service.
#[derive(Default)]
enum Heard {
    #[default]
    Nothing,
    /// Believed for a while even if the local clock disagrees with the lease.
    Entitled(Instant),
    /// No clear answer, and since when.
    Unreachable(Instant),
}

#[derive(Default)]
struct Memory {
    heard: Heard,
    /// What the file said the last time it could be read.
    last: Option<Status>,
    /// The sign-in waiting for the browser.
    pending: Option<u64>,
}

struct Inner {
    settings: Settings,
    memory: Mutex<Memory>,
    sign_ins: watch::Sender<u64>,
    /// One question at a time from the gates.
    asking: tokio::sync::Mutex<()>,
}

#[derive(Clone)]
pub struct Account(Arc<Inner>);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Account {
    pub fn new(settings: Settings) -> Account {
        Account(Arc::new(Inner {
            settings,
            memory: Mutex::default(),
            sign_ins: watch::Sender::new(0),
            asking: Default::default(),
        }))
    }

    fn settings(&self) -> &Settings {
        &self.0.settings
    }

    fn memory(&self) -> std::sync::MutexGuard<'_, Memory> {
        self.0.memory.lock().unwrap()
    }

    fn load(&self) -> std::io::Result<Data> {
        store::load(&self.settings().path)
    }

    fn signed_in(&self) -> bool {
        self.load().is_ok_and(|data| data.tokens.is_some())
    }

    /// Reads the file, never the network.
    pub fn status(&self) -> Status {
        let data = self.load();
        let mut memory = self.memory();
        let mut status = match data {
            Ok(data) => {
                let status = Status {
                    state: self.state_of(&data, &memory.heard),
                    contact_url: data.contact_url.filter(|url| !url.is_empty()),
                };
                memory.last = Some(status.clone());
                status
            }
            Err(_) => memory.last.clone().unwrap_or(Status {
                state: State::Checking,
                contact_url: None,
            }),
        };
        if memory.pending.is_some() {
            status.state = State::SigningIn;
        }
        status
    }

    fn state_of(&self, data: &Data, heard: &Heard) -> State {
        if data.tokens.is_none() {
            return State::SignedOut;
        }
        match data.refusal {
            Some(Refusal::Inactive) => return State::Inactive,
            Some(Refusal::Suspended) => return State::Suspended,
            None => {}
        }
        let lease = self.lease(data);
        let confirmed = matches!(heard, Heard::Entitled(at) if at.elapsed().as_secs() < FRESH)
            && data.lease.is_some();
        match (lease, heard) {
            (Some(lease), Heard::Unreachable(_)) => State::Active {
                grace_until: Some(lease.exp),
            },
            (Some(_), _) => State::Active { grace_until: None },
            (None, _) if confirmed => State::Active { grace_until: None },
            (None, Heard::Unreachable(_)) => State::Offline,
            (None, _) => State::Checking,
        }
    }

    fn lease(&self, data: &Data) -> Option<lease::Lease> {
        lease::verify(data.lease.as_deref()?, &self.settings().keys, now())
    }

    /// What a gate calls: answers from a young lease, and asks before trusting an
    /// old one.
    pub async fn ensure(&self) -> Status {
        let _turn = self.0.asking.lock().await;
        let Ok(data) = self.load() else {
            return self.status();
        };
        let usable = data.tokens.is_some() && data.refusal.is_none();
        if let Some(lease) = self.lease(&data).filter(|_| usable) {
            let answered = match self.memory().heard {
                Heard::Entitled(at) => at.elapsed().as_secs() < FRESH,
                Heard::Unreachable(at) => at.elapsed() < RETRY_EVERY,
                Heard::Nothing => false,
            };
            if answered || now().saturating_sub(lease.iat) < FRESH {
                return self.status();
            }
        }
        self.check().await
    }

    /// Whether the last question got no clear answer.
    pub(crate) fn unanswered(&self) -> bool {
        matches!(self.memory().heard, Heard::Unreachable(_))
    }

    /// Asks the service and stores the answer.
    pub async fn check(&self) -> Status {
        let account = self.clone();
        // An error here is a disk or lock failure: like no answer, it changes nothing.
        let asked = tokio::task::spawn_blocking(move || account.ask()).await;
        if !matches!(asked, Ok(Ok(()))) {
            self.memory().heard = Heard::Unreachable(Instant::now());
        }
        self.status()
    }

    /// `Ok` means the service gave a clear answer.
    fn ask(&self) -> anyhow::Result<()> {
        let settings = self.settings();
        let Some(mut tokens) = self.load()?.tokens else {
            return Ok(());
        };
        let mut renewed = false;
        if tokens.access_expires <= now() + RENEW_BEFORE {
            let Some(next) = self.renew(&tokens)? else {
                return Ok(());
            };
            (tokens, renewed) = (next, true);
        }
        let mut reply = http::session(settings, &tokens.access_token);
        if matches!(reply, http::Session::Unauthorized) && !renewed {
            let Some(next) = self.renew(&tokens)? else {
                return Ok(());
            };
            tokens = next;
            reply = http::session(settings, &tokens.access_token);
        }

        let _lock = store::lock(&settings.path)?;
        let mut data = self.load()?;
        // Signed out or signed in again meanwhile: this answer is about someone else.
        let Some(current) = data
            .tokens
            .as_ref()
            .filter(|t| t.client_id == tokens.client_id)
        else {
            return Ok(());
        };
        let mut heard = Heard::Nothing;
        match reply {
            http::Session::Entitled { lease, contact_url } => {
                data.lease = Some(lease);
                data.refusal = None;
                data.contact_url = contact_url;
                heard = Heard::Entitled(Instant::now());
            }
            http::Session::NotEntitled { contact_url } => {
                data.lease = None;
                data.refusal = Some(Refusal::Inactive);
                data.contact_url = contact_url;
            }
            http::Session::Suspended => {
                data.lease = None;
                data.refusal = Some(Refusal::Suspended);
            }
            http::Session::Unauthorized => {
                // Another process may have renewed since: its token was not the one refused.
                if current.access_token != tokens.access_token {
                    return Ok(());
                }
                data.sign_out();
            }
            http::Session::Unclear => anyhow::bail!("no clear answer"),
        }
        store::save(&settings.path, &data)?;
        self.memory().heard = heard;
        Ok(())
    }

    /// New tokens in place of `stale`, or `None` when the sign-in is over.
    /// Under the lock from reading to writing: a refresh token used twice ends the connection.
    fn renew(&self, stale: &Tokens) -> anyhow::Result<Option<Tokens>> {
        let settings = self.settings();
        let _lock = store::lock(&settings.path)?;
        let mut data = self.load()?;
        let Some(current) = data.tokens.clone() else {
            return Ok(None);
        };
        if current.access_token != stale.access_token {
            return Ok(Some(current));
        }
        let grant = [
            ("grant_type", "refresh_token"),
            ("refresh_token", current.refresh_token.as_str()),
        ];
        match http::token(settings, &current.client_id, &grant, now()) {
            Ok(next) => {
                data.tokens = Some(next.clone());
                store::save(&settings.path, &data)?;
                Ok(Some(next))
            }
            Err(http::TokenError::Rejected) => {
                data.sign_out();
                store::save(&settings.path, &data)?;
                Ok(None)
            }
            Err(http::TokenError::Unclear(error)) => Err(error),
        }
    }

    /// Starts a sign-in, replacing one already waiting.
    pub async fn login(&self) -> anyhow::Result<Pending> {
        login::start(self.clone()).await
    }

    /// Revokes the connection when it can; the local file goes either way.
    pub async fn logout(&self) -> Status {
        self.memory().pending = None;
        self.0.sign_ins.send_modify(|id| *id += 1);
        let account = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let settings = account.settings();
            let _lock = store::lock(&settings.path);
            if let Some(tokens) = account.load().ok().and_then(|data| data.tokens) {
                http::revoke(settings, &tokens);
            }
            let _ = std::fs::remove_file(&settings.path);
        })
        .await;
        self.memory().heard = Heard::Nothing;
        self.status()
    }

    fn begin_sign_in(&self) -> u64 {
        let mut memory = self.memory();
        self.0.sign_ins.send_modify(|id| *id += 1);
        let id = *self.0.sign_ins.borrow();
        memory.pending = Some(id);
        id
    }

    fn is_pending(&self, id: u64) -> bool {
        self.memory().pending == Some(id)
    }

    fn end_sign_in(&self, id: u64) {
        let mut memory = self.memory();
        if memory.pending == Some(id) {
            memory.pending = None;
        }
    }

    async fn replaced(&self, id: u64) {
        let _ = self.0.sign_ins.subscribe().wait_for(|now| *now != id).await;
    }
}
