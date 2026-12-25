//! `ares-connect-agent`: the MCP server, the panel's agent, the Developer Mode wizard and the account.

use std::{sync::Arc, time::Duration};

use anyhow::{Context, bail};
use ios_viewer::{
    account::{Account, Settings, State},
    agent::{
        self,
        devmode::{Event, Usb, Wizard},
        gate,
    },
    mcp::Server,
    phones::Phones,
};
use rmcp::{ServiceExt, transport::stdio};

const USAGE: &str = "uso: ares-connect-agent serve [--port N] [--replay FILE [--devices 1..10]] | mcp [--full-screenshots] | devmode [check|activate] | login | logout | account";

fn serve_options(args: &[&str]) -> anyhow::Result<agent::Options> {
    let mut options = agent::Options {
        port: 8765,
        replay: None,
        devices: None,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = args.next().context(USAGE)?;
        match *arg {
            "--port" => options.port = value.parse().context(USAGE)?,
            "--replay" => options.replay = Some((*value).into()),
            "--devices" => {
                let count = value.parse().ok().filter(|n| (1..=10).contains(n));
                options.devices = Some(count.context(USAGE)?);
            }
            _ => bail!(USAGE),
        }
    }
    if options.devices.is_some() && options.replay.is_none() {
        bail!(USAGE);
    }
    Ok(options)
}

async fn mcp(full_screenshots: bool) -> anyhow::Result<()> {
    let phones = Arc::new(Phones::from_env());
    let account = Account::new(Settings::from_env());
    let service = Server::new(phones.clone(), account, full_screenshots)
        .serve(stdio())
        .await?;
    service.waiting().await?;
    // Lets an action in flight finish and stop its stream, without hanging on a dead link.
    let _ = tokio::time::timeout(Duration::from_secs(15), phones.close()).await;
    Ok(())
}

async fn login(account: Account) -> anyhow::Result<()> {
    let pending = account.login().await?;
    println!("Abre esta dirección para iniciar sesión:\n{}", pending.url);
    gate::open_browser(&pending.url);
    let status = pending.wait().await?;
    if status.state == State::SignedOut {
        println!("Inicio de sesión cancelado.");
        return Ok(());
    }
    println!("{}", serde_json::to_string(&gate::public(status))?);
    Ok(())
}

/// The UDID stays out of the output.
fn print(event: &Event) {
    let device = event
        .device
        .as_ref()
        .map(|d| format!("{} {} iOS {}", d.name, d.model, d.ios))
        .unwrap_or_default();
    let phase = event.phase.map(|p| p.name()).unwrap_or_default();
    println!("{} {phase} {device} {}", event.state.name(), event.detail);
}

/// Windows gives the main thread 1 MiB against 8 MiB elsewhere, and the connection flow runs on
/// it (never spawned: its futures are not `Send`). Reserved address space, not memory in use.
const STACK: usize = 8 << 20;

fn main() -> anyhow::Result<()> {
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?
            .block_on(run())
    })?;
    thread
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

async fn run() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // Before anything reads the settings folder.
    ios_viewer::config::migrate()?;
    let wizard = Wizard {
        backend: Usb::default(),
    };
    match args[..] {
        ["serve", ref rest @ ..] => {
            let served = agent::serve(serve_options(rest)?).await;
            if let Err(error) = &served {
                eprintln!("Error: {error:#}");
            }
            // Not a return: open sockets and blocking reads must not delay the exit.
            std::process::exit(i32::from(served.is_err()));
        }
        ["mcp"] => mcp(false).await?,
        ["mcp", "--full-screenshots"] => mcp(true).await?,
        ["devmode"] | ["devmode", "check"] => drop(wizard.check(print).await),
        ["devmode", "activate"] => {
            let status = Account::new(Settings::from_env()).ensure().await;
            if let Some(why) = gate::refusal(&status) {
                bail!(why);
            }
            drop(wizard.activate(print).await);
        }
        ["login"] => login(Account::new(Settings::from_env())).await?,
        ["logout"] => {
            Account::new(Settings::from_env()).logout().await;
            println!("Sesión cerrada.");
        }
        ["account"] => {
            let status = Account::new(Settings::from_env()).check().await;
            println!("{}", serde_json::to_string(&gate::public(status))?);
        }
        _ => bail!(USAGE),
    }
    Ok(())
}
