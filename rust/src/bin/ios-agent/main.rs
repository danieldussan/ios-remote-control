//! `ios-agent`: the MCP server, the panel's agent, the Developer Mode wizard and the account.

use std::{process::Stdio, sync::Arc, time::Duration};

use anyhow::{Context, bail};
use ios_viewer::{
    account::{Account, Settings, State},
    agent::{
        self,
        devmode::{Event, Usb, Wizard},
    },
    mcp::Server,
    phone::Phone,
};
use rmcp::{ServiceExt, transport::stdio};

const USAGE: &str = "uso: ios-agent serve [--port N] [--replay FILE] | mcp [--full-screenshots] | devmode [check|activate] | login | logout | account";

fn serve_options(args: &[&str]) -> anyhow::Result<agent::Options> {
    let mut options = agent::Options {
        port: 8765,
        replay: None,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = args.next().context(USAGE)?;
        match *arg {
            "--port" => options.port = value.parse().context(USAGE)?,
            "--replay" => options.replay = Some((*value).into()),
            _ => bail!(USAGE),
        }
    }
    Ok(options)
}

async fn mcp(full_screenshots: bool) -> anyhow::Result<()> {
    let phone = Arc::new(Phone::from_env());
    let service = Server::new(phone.clone(), full_screenshots)
        .serve(stdio())
        .await?;
    service.waiting().await?;
    // Lets an action in flight finish and stop its stream, without hanging on a dead link.
    let _ = tokio::time::timeout(Duration::from_secs(15), phone.close()).await;
    Ok(())
}

fn open_browser(url: &str) {
    let (program, args): (&str, &[&str]) = if cfg!(target_os = "windows") {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    // The address is printed too, so a failure here is not one.
    let _ = std::process::Command::new(program)
        .args(args)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

async fn login(account: Account) -> anyhow::Result<()> {
    let pending = account.login().await?;
    println!("Abre esta dirección para iniciar sesión:\n{}", pending.url);
    open_browser(&pending.url);
    let status = pending.wait().await?;
    if status.state == State::SignedOut {
        println!("Inicio de sesión cancelado.");
        return Ok(());
    }
    println!("{}", serde_json::to_string(&status)?);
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

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let wizard = Wizard { backend: Usb };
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
        ["devmode", "activate"] => drop(wizard.activate(print).await),
        ["login"] => login(Account::new(Settings::from_env())).await?,
        ["logout"] => {
            Account::new(Settings::from_env()).logout().await;
            println!("Sesión cerrada.");
        }
        ["account"] => {
            let status = Account::new(Settings::from_env()).check().await;
            println!("{}", serde_json::to_string(&status)?);
        }
        _ => bail!(USAGE),
    }
    Ok(())
}
