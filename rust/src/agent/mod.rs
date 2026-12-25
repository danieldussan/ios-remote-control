//! `ares-connect-agent serve`: the panel, its API and the stream session in one process.

mod account_api;
pub mod api;
pub mod approvals;
pub mod auth;
mod device_api;
pub mod devmode;
pub mod fleet;
pub mod gate;
pub mod owner;
mod panel;
pub mod remote;
mod secret_api;
pub mod state;
pub mod supervisor;
pub mod thumbs;
mod tile_api;

use std::{path::PathBuf, sync::Arc, time::Duration};

use anyhow::{Context, ensure};
use tokio::{net::TcpListener, sync::watch, time::timeout};

use crate::{
    account::{Account, Settings},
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

/// Approvals do not outlive the account.
async fn forget_when_closed(
    shared: Arc<state::Shared>,
    approvals: Arc<Approvals>,
    thumbs: Arc<thumbs::Thumbs>,
) {
    let mut account = shared.watch_account();
    while account
        .wait_for(|status| !gate::is_open(status))
        .await
        .is_ok()
    {
        approvals.reset();
        thumbs.reset();
        if account.wait_for(gate::is_open).await.is_err() {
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
    signalled
}
