//! `ares-connect-agent serve`: the panel, its API and the stream session in one process.

mod account_api;
pub mod api;
pub mod auth;
pub mod devmode;
pub mod gate;
mod panel;
pub mod remote;
pub mod state;
pub mod supervisor;

use std::{path::PathBuf, sync::Arc, time::Duration};

use anyhow::{Context, ensure};
use tokio::{net::TcpListener, sync::watch, time::timeout};

use crate::{
    account::{Account, Settings},
    config,
    device::AccessUnit,
    viewer::codec,
};

/// The desktop app waits 5 s before killing the agent.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(1900);

pub struct Options {
    pub port: u16,
    /// Loop this recording instead of using an iPhone.
    pub replay: Option<PathBuf>,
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

/// Ctrl+C, SIGTERM or, when the desktop app asks for it, the end of stdin: the
/// app holds that pipe, so it closes even if the app is killed.
async fn stop_signal() -> anyhow::Result<()> {
    let (closed, mut stdin_closed) = watch::channel(false);
    if std::env::var_os("IOSRC_EXIT_ON_STDIN_EOF").is_some_and(|v| !v.is_empty()) {
        // A plain thread: a blocking read must not delay the exit.
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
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

/// Serves until told to stop; the caller should then exit the process.
pub async fn serve(options: Options) -> anyhow::Result<()> {
    let units = options.replay.map(recording).transpose()?;
    let config_path = config::path();
    let key = auth::ensure_access_key(&config_path)?;
    let listener = TcpListener::bind(("127.0.0.1", options.port))
        .await
        .with_context(|| format!("cannot listen on 127.0.0.1:{}", options.port))?;
    let shared = Arc::new(state::Shared::new());
    let account = Account::new(Settings::from_env());
    // From the file alone: a valid lease opens at once, without the network.
    shared.set_account(account.status());
    tokio::spawn(gate::watch(account.clone(), shared.clone()));
    let router = api::router(Arc::new(api::Api {
        account,
        open_browser: gate::open_browser,
        shared: shared.clone(),
        config_path: config_path.clone(),
        key,
        port: listener.local_addr()?.port(),
        replay: units.is_some(),
    }));
    println!(
        "ares-connect-agent: http://127.0.0.1:{}",
        listener.local_addr()?.port()
    );

    let (stop, stopped) = watch::channel(false);
    let supervisor = supervisor::Supervisor::new(devmode::Usb, shared, config_path);
    // Not spawned: the futures of `idevice` are not `Send`.
    let flow = async {
        match units {
            Some(units) => supervisor.replay(units, stopped).await,
            None => supervisor.run(stopped).await,
        }
    };
    let mut flow = std::pin::pin!(flow);
    let signalled = tokio::select! {
        served = axum::serve(listener, router) => return served.context("HTTP server"),
        signalled = stop_signal() => signalled,
        () = &mut flow => return Ok(()),
    };
    // Open sockets are dropped with the process; the iPhone stream is closed first.
    let _ = stop.send(true);
    let _ = timeout(SHUTDOWN_TIMEOUT, flow).await;
    signalled
}
