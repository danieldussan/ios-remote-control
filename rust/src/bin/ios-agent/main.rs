//! `ios-agent`: the MCP server, the panel's agent and the Developer Mode wizard.

use std::{sync::Arc, time::Duration};

use anyhow::{Context, bail};
use ios_viewer::{
    agent::{
        self,
        devmode::{Event, Usb, Wizard},
    },
    mcp::Server,
    phone::Phone,
};
use rmcp::{ServiceExt, transport::stdio};

const USAGE: &str = "uso: ios-agent serve [--port N] [--replay FILE] | mcp [--full-screenshots] | devmode [check|activate]";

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
        _ => bail!(USAGE),
    }
    Ok(())
}
