//! What the account status means for this agent: only `active` reaches the iPhone.

use std::{process::Stdio, sync::Arc, time::Duration};

use tokio::time::{Instant, sleep};

use super::state::Shared;
use crate::account::{Account, RETRY_EVERY, State, Status};

const CHECK_EVERY: Duration = Duration::from_secs(15 * 60);
/// The file is shared: a `login` or `logout` in a terminal shows up this soon.
const REREAD_EVERY: Duration = Duration::from_secs(5);

pub fn is_open(status: &Status) -> bool {
    matches!(status.state, State::Active { .. })
}

/// The status as it may leave the agent: only an `https` contact address.
pub fn public(mut status: Status) -> Status {
    status.contact_url = status.contact_url.filter(|url| url.starts_with("https://"));
    status
}

/// Why use is refused, or `None` when it is allowed.
pub fn refusal(status: &Status) -> Option<String> {
    let why = match status.state {
        State::Active { .. } => return None,
        State::SignedOut | State::SigningIn => {
            "inicia sesión en la app o ejecuta `ares-connect-agent login`."
        }
        State::Checking => {
            "aún se está comprobando tu cuenta; inténtalo de nuevo en unos segundos."
        }
        State::Inactive => "tu organización no tiene una suscripción activa.",
        State::Suspended => "tu organización está suspendida; pide a soporte que la reactive.",
        State::Offline => {
            "no se pudo comprobar tu cuenta; conéctate a internet e inténtalo de nuevo."
        }
    };
    let mut text = format!("Ares Connect: {why}");
    if matches!(status.state, State::Inactive | State::Suspended)
        && let Some(url) = public(status.clone()).contact_url
    {
        text = format!("{text} Contacto: {url}");
    }
    Some(text)
}

/// Keeps `shared` up to date. Never returns.
pub async fn watch(account: Account, shared: Arc<Shared>) {
    loop {
        let asked = Instant::now();
        account.check().await;
        loop {
            shared.set_account(account.status());
            // Read every round: a gate in this process may have asked meanwhile.
            let every = if account.unanswered() {
                RETRY_EVERY
            } else {
                CHECK_EVERY
            };
            if asked.elapsed() >= every {
                break;
            }
            sleep(REREAD_EVERY).await;
        }
    }
}

pub fn open_browser(url: &str) {
    let (program, args): (&str, &[&str]) = if cfg!(target_os = "windows") {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    // The address is returned too, so a failure here is not one.
    let _ = std::process::Command::new(program)
        .args(args)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
