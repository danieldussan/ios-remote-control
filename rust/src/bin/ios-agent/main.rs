//! `ios-agent`: for now only the MCP server.

use std::{sync::Arc, time::Duration};

use anyhow::anyhow;
use ios_viewer::{mcp::Server, phone::Phone};
use rmcp::{ServiceExt, transport::stdio};

const USAGE: &str = "uso: ios-agent mcp [--full-screenshots]";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let full_screenshots = match args[..] {
        ["mcp"] => false,
        ["mcp", "--full-screenshots"] => true,
        _ => return Err(anyhow!(USAGE)),
    };
    let phone = Arc::new(Phone::from_env());
    let service = Server::new(phone.clone(), full_screenshots)
        .serve(stdio())
        .await?;
    service.waiting().await?;
    // Lets an action in flight finish and stop its stream, without hanging on a dead link.
    let _ = tokio::time::timeout(Duration::from_secs(15), phone.close()).await;
    Ok(())
}
