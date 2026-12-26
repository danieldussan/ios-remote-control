//! `ares-connect-agent serve`: the panel, its API and the stream session in one process.

mod account_api;
mod activity_api;
pub mod api;
pub mod approvals;
pub mod auth;
mod decoder_api;
mod device_api;
pub mod devmode;
pub mod fleet;
pub mod gate;
mod history;
pub mod owner;
mod panel;
pub mod remote;
mod secret_api;
pub(crate) use secret_api::VAULT_TIMEOUT;
mod prompt;
mod prompt_api;
pub mod state;
mod stats_api;
pub mod supervisor;
pub mod thumbs;
mod tile_api;
mod unlock;
mod unlock_api;
pub use unlock_api::forget_leftover_pins;

use std::{path::PathBuf, sync::Arc, time::Duration};

use anyhow::{Context, ensure};
use tokio::{net::TcpListener, sync::watch, time::timeout};

use crate::{
    account::{Account, Settings, State},
    config::{self, Config, Entry},
    device::AccessUnit,
    registry::Registry,
    turn,
    vault::{SystemStore, Vault},
    viewer::Front,
    viewer::codec,
};
use approvals::Approvals;

/// The desktop app waits 5 s before killing the agent.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(1900);

pub struct Options {
    pub port: u16,
    /// Loop this recording instead of using an iPhone.
    pub replay: Option<PathBuf>,
    /// With a replay: this many fake iPhones, instead of those of the settings.
    pub devices: Option<usize>,
}

/// `count` iPhones that exist only in memory.
fn fake(viewer_port: u16, count: usize) -> Registry {
    let devices = (1..=count)
        .map(|n| Entry {
            id: format!("{n:08x}"),
            name: Some(format!("iPhone {n}")),
            udid: Some(format!("REPLAY-{n}")),
            ..Entry::default()
        })
        .collect();
    Registry::in_memory(Config {
        viewer_port,
        devices,
        keep_activity: false,
    })
}

fn recording(path: PathBuf) -> anyhow::Result<Vec<AccessUnit>> {
    let data = std::fs::read(path).context("cannot read the replay file")?;
    let units = codec::pictures(&data);
    ensure!(
        units.first().is_some_and(|u| u.key),
        "the replay file must start on a key picture"
    );
    Ok(units)
}

/// Whether the desktop app started us: it holds our stdin.
fn owned_by_the_app() -> bool {
    std::env::var_os("IOSRC_EXIT_ON_STDIN_EOF").is_some_and(|v| !v.is_empty())
}

/// Ctrl+C, SIGTERM or, when the desktop app asks for it, the end of stdin: the
/// app holds that pipe, so it closes even if the app is killed. Until then, what
/// comes through it is the owner speaking.
async fn stop_signal(approvals: Arc<Approvals>, vault: Arc<Vault>) -> anyhow::Result<()> {
    let (closed, mut stdin_closed) = watch::channel(false);
    if owned_by_the_app() {
        // A plain thread: a blocking read must not delay the exit.
        std::thread::spawn(move || {
            owner::read(std::io::stdin().lock(), |line| {
                owner::heard(line, &approvals, &vault);
            });
            let _ = closed.send(true);
        });
    } else {
        std::mem::forget(closed);
    }
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{SignalKind, signal};
        signal(SignalKind::terminate())?.recv().await;
        anyhow::Ok(())
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<anyhow::Result<()>>();
    tokio::select! {
        done = tokio::signal::ctrl_c() => done?,
        done = terminate => done?,
        _ = stdin_closed.wait_for(|closed| *closed) => {}
    }
    Ok(())
}

/// Approvals, pictures and activity do not outlive the account.
async fn forget_when_closed(
    shared: Arc<state::Shared>,
    approvals: Arc<Approvals>,
    thumbs: Arc<thumbs::Thumbs>,
) {
    let mut account = shared.watch_account();
    let mut was_open = gate::is_open(&account.borrow());
    loop {
        let status = account.borrow_and_update().clone();
        let open = gate::is_open(&status);
        if !open {
            approvals.reset();
            thumbs.reset();
            // At start, an account still being checked keeps what survived the restart.
            let gone = matches!(
                status.state,
                State::SignedOut | State::Inactive | State::Suspended
            );
            if was_open || gone {
                shared.forget_activity();
            }
        }
        was_open = open;
        if account.changed().await.is_err() {
            return;
        }
    }
}

/// Serves until told to stop; the caller should then exit the process.
pub async fn serve(options: Options) -> anyhow::Result<()> {
    let units = options.replay.map(recording).transpose()?;
    let config_path = config::path();
    let key = auth::ensure_access_key(&config_path)?;
    let listener = TcpListener::bind(("127.0.0.1", options.port))
        .await
        .with_context(|| format!("cannot listen on 127.0.0.1:{}", options.port))?;
    let shared = Arc::new(state::Shared::locked_in(turn::dir(&config_path)));
    let busy = shared.clone();
    tokio::spawn(async move { busy.watch_busy().await });
    let measured = shared.clone();
    tokio::spawn(async move { measured.watch_stats().await });
    let account = Account::new(Settings::from_env());
    // From the file alone: a valid lease opens at once, without the network.
    shared.set_account(account.status());
    tokio::spawn(gate::watch(account.clone(), shared.clone()));
    let names = config_path.with_file_name("secret-names.json");
    let vault = Arc::new(Vault::new(Box::new(SystemStore::default()), names));
    let approvals = Arc::new(Approvals::new(shared.clone(), owned_by_the_app()));
    if owned_by_the_app() {
        let (vault, approvals) = (vault.clone(), approvals.clone());
        // Not awaited: the key store may show a prompt.
        tokio::task::spawn_blocking(move || {
            if matches!(vault.bypass(), Ok(true)) {
                approvals.restore();
            }
        });
    }
    let thumbs = Arc::new(thumbs::Thumbs::default());
    tokio::spawn(forget_when_closed(
        shared.clone(),
        approvals.clone(),
        thumbs.clone(),
    ));
    // After the port is ours: a second `serve` must not write the settings.
    let registry = Arc::new(match options.devices {
        Some(count) => fake(Config::load(&config_path).viewer_port, count),
        None => Registry::open(config_path)?,
    });
    // Fake iPhones must not touch what was kept of the real ones.
    if options.devices.is_none() {
        shared.set_keep_activity(registry.config().keep_activity);
    }
    if options.devices.is_none() {
        let (shared, registry) = (shared.clone(), registry.clone());
        tokio::spawn(forget_leftover_pins(shared, registry, vault.clone()));
    }
    let front = Arc::new(Front::bind(registry.config().viewer_port).await?);
    let router = api::router(Arc::new(api::Api {
        account,
        open_browser: gate::open_browser,
        shared: shared.clone(),
        registry: registry.clone(),
        vault: vault.clone(),
        approvals: approvals.clone(),
        thumbs,
        key,
        port: listener.local_addr()?.port(),
        replay: units.is_some(),
    }));
    println!(
        "ares-connect-agent: http://127.0.0.1:{}",
        listener.local_addr()?.port()
    );

    let (stop, stopped) = watch::channel(false);
    let history = shared.clone();
    let flow = fleet::Fleet {
        shared,
        registry,
        front,
        replay: units.map(Arc::from),
    }
    .run(stopped);
    let mut flow = std::pin::pin!(flow);
    let signalled = tokio::select! {
        served = axum::serve(listener, router) => return served.context("HTTP server"),
        signalled = stop_signal(approvals, vault) => signalled,
        () = &mut flow => return Ok(()),
    };
    // Open sockets are dropped with the process; the iPhone stream is closed first.
    let _ = stop.send(true);
    let _ = timeout(SHUTDOWN_TIMEOUT, flow).await;
    history.save_activity(true);
    signalled
}

#[cfg(test)]
mod tests {
    use tokio::time::sleep;

    use super::*;
    use crate::{
        account::Status,
        activity::{Actor, Kind},
    };

    #[tokio::test]
    async fn closing_the_account_erases_the_activity() {
        let shared = Arc::new(state::Shared::new());
        let status = |state| Status {
            state,
            contact_url: None,
        };
        shared.set_account(status(State::Active { grace_until: None }));
        let device = shared.add("a1b2c3d4", None);
        device.record(Kind::Used { by: Actor::Ai });
        let approvals = Arc::new(Approvals::new(shared.clone(), true));
        tokio::spawn(forget_when_closed(
            shared.clone(),
            approvals,
            Arc::default(),
        ));
        sleep(Duration::from_millis(50)).await;
        assert_eq!(device.kept.activity().list().len(), 1);
        shared.set_account(status(State::SignedOut));
        sleep(Duration::from_millis(50)).await;
        assert!(device.kept.activity().list().is_empty());
    }

    #[tokio::test]
    async fn a_sign_out_after_starting_closed_erases_what_was_kept() {
        let root = std::env::temp_dir().join(format!("iosrc-closed-{}", uuid::Uuid::new_v4()));
        let file = root.join("activity/a1b2c3d4.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, r#"[{"at":1,"count":1,"kind":"disconnected"}]"#).unwrap();
        let shared = Arc::new(state::Shared::locked_in(root.join("locks")));
        shared.set_keep_activity(true);
        let device = shared.add("a1b2c3d4", None);
        let approvals = Arc::new(Approvals::new(shared.clone(), true));
        tokio::spawn(forget_when_closed(
            shared.clone(),
            approvals,
            Arc::default(),
        ));
        sleep(Duration::from_millis(50)).await;
        assert!(file.exists(), "kept while the account is being checked");
        shared.set_account(Status {
            state: State::SignedOut,
            contact_url: None,
        });
        sleep(Duration::from_millis(50)).await;
        assert!(!file.exists() && device.kept.activity().list().is_empty());
        // An input that ends after the erase adds to the log directly.
        device
            .kept
            .activity()
            .add(Kind::Used { by: Actor::Person }, 2);
        assert!(device.kept.activity().list().is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
