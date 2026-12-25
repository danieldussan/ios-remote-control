//! Publishes the panel and the viewer over HTTPS inside the tailnet with
//! `tailscale serve`. Never port 443 (other apps use it) and never Funnel.

use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tokio::{process::Command, time::timeout};

use crate::stats::report::Path;

pub const PANEL_HTTPS: u16 = 8444;
pub const VIEWER_HTTPS: u16 = 8443;
pub const OPERATOR_HINT: &str = "sudo tailscale set --operator=$USER";

const STATUS_TIMEOUT: Duration = Duration::from_secs(10);
const SERVE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Serialize)]
pub struct Me {
    pub dns_name: String,
    pub ip: Option<String>,
}

async fn tailscale(args: &[&str], limit: Duration) -> Result<String, String> {
    let mut command = Command::new("tailscale");
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    // CREATE_NO_WINDOW: it runs while the statistics are open.
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let output = timeout(limit, command.output())
        .await
        .map_err(|_| "tailscale no respondio")?
        .map_err(|_| "tailscale no esta instalado")?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
    if output.status.success() {
        Ok(text(&output.stdout))
    } else {
        Err(format!(
            "{}\n{}",
            text(&output.stdout),
            text(&output.stderr)
        ))
    }
}

async fn status() -> Option<Value> {
    let out = tailscale(&["status", "--json"], STATUS_TIMEOUT)
        .await
        .ok()?;
    serde_json::from_str(&out).ok()
}

async fn serve_status() -> Result<Value, String> {
    let out = tailscale(&["serve", "status", "--json"], STATUS_TIMEOUT).await?;
    if out.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(&out).map_err(|_| "tailscale serve status: respuesta no valida".into())
}

fn parse_me(status: &Value) -> Option<Me> {
    let me = status.get("Self")?;
    Some(Me {
        dns_name: me["DNSName"].as_str()?.trim_end_matches('.').to_string(),
        ip: me["TailscaleIPs"][0].as_str().map(Into::into),
    })
}

fn parse_ios_peers(status: &Value) -> Vec<Value> {
    let Some(peers) = status["Peer"].as_object() else {
        return Vec::new();
    };
    peers
        .values()
        .filter(|p| {
            p["OS"]
                .as_str()
                .is_some_and(|os| os.eq_ignore_ascii_case("ios"))
        })
        .map(|p| json!({"name": p["HostName"], "ip": p["TailscaleIPs"][0], "online": p["Online"]}))
        .collect()
}

/// How `host` (an address or a name of the tailnet) is reached; `None` if it is
/// not a peer in use.
fn parse_path(status: &Value, host: &str) -> Option<Path> {
    let host = host.trim_end_matches('.');
    let named = |name: &str| name.eq_ignore_ascii_case(host);
    let peer = status["Peer"].as_object()?.values().find(|peer| {
        let ips = peer["TailscaleIPs"].as_array();
        let dns = peer["DNSName"]
            .as_str()
            .unwrap_or_default()
            .trim_end_matches('.');
        ips.into_iter().flatten().any(|ip| ip == host)
            || named(dns)
            || named(dns.split('.').next().unwrap_or_default())
            || peer["HostName"].as_str().is_some_and(named)
    })?;
    let filled = |key: &str| peer[key].as_str().filter(|text| !text.is_empty());
    // `Relay` is filled on a direct path too, so it is looked at last.
    let relayed = |relay: Option<&str>| Path {
        kind: "relay",
        relay: relay.map(Into::into),
    };
    if filled("CurAddr").is_some() {
        Some(Path {
            kind: "direct",
            relay: None,
        })
    } else if filled("PeerRelay").is_some() {
        Some(relayed(None))
    } else if peer["Active"] == json!(true) {
        filled("Relay").map(|code| relayed(Some(code)))
    } else {
        None
    }
}

/// `None` without Tailscale, and nothing is logged.
pub async fn path_to(host: &str) -> Option<Path> {
    parse_path(&status().await?, host)
}

pub async fn tailscale_self() -> Option<Me> {
    parse_me(&status().await?)
}

pub async fn ios_peers() -> Vec<Value> {
    status()
        .await
        .map(|s| parse_ios_peers(&s))
        .unwrap_or_default()
}

pub fn panel_url(dns_name: &str) -> String {
    format!("https://{dns_name}:{PANEL_HTTPS}")
}

fn local(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// `(https port, local target)` of everything published.
fn published(serve: &Value) -> Vec<(u16, String)> {
    let port_of = |host_port: &str| {
        host_port
            .rsplit_once(':')
            .and_then(|(_, port)| port.parse().ok())
            .unwrap_or(443)
    };
    let mut found = Vec::new();
    for (host_port, web) in serve["Web"].as_object().into_iter().flatten() {
        for handler in web["Handlers"]
            .as_object()
            .into_iter()
            .flat_map(|h| h.values())
        {
            // A folder or a text handler also occupies the port.
            let target = handler["Proxy"].as_str().unwrap_or("otro contenido");
            found.push((port_of(host_port), target.trim_end_matches('/').to_string()));
        }
    }
    for (port, tcp) in serve["TCP"].as_object().into_iter().flatten() {
        if let (Ok(port), Some(target)) = (port.parse(), tcp["TCPForward"].as_str()) {
            found.push((port, target.to_string()));
        }
    }
    found
}

fn serving(serve: &Value, panel: u16, viewer: u16) -> bool {
    let published = published(serve);
    [panel, viewer]
        .iter()
        .all(|port| published.iter().any(|(_, target)| *target == local(*port)))
}

/// Which of `(https port, our local port)` another application already uses.
fn conflicts(serve: &Value, wanted: &[(u16, u16)]) -> Vec<String> {
    published(serve)
        .into_iter()
        .filter(|(https, target)| {
            wanted
                .iter()
                .any(|(mine, port)| mine == https && *target != local(*port))
        })
        .map(|(https, target)| format!("{https} ya lo usa otra aplicacion ({target})"))
        .collect()
}

pub async fn is_enabled(panel: u16, viewer: u16) -> bool {
    serve_status()
        .await
        .is_ok_and(|s| serving(&s, panel, viewer))
}

pub async fn enable(panel: u16, viewer: u16) -> Result<(), String> {
    let wanted = [(PANEL_HTTPS, panel), (VIEWER_HTTPS, viewer)];
    // Without knowing what is published, nothing is touched.
    let clashes = conflicts(&serve_status().await?, &wanted);
    if !clashes.is_empty() {
        return Err(format!("No se toca: {}", clashes.join("; ")));
    }
    for (https, port) in wanted {
        let https = format!("--https={https}");
        tailscale(&["serve", "--bg", &https, &local(port)], SERVE_TIMEOUT).await?;
    }
    Ok(())
}

/// Turns off only the ports that publish this agent.
pub async fn disable(panel: u16, viewer: u16) -> Result<(), String> {
    let serve = serve_status().await?;
    let mut failures = Vec::new();
    for (https, port) in [(PANEL_HTTPS, panel), (VIEWER_HTTPS, viewer)] {
        let used = published(&serve).iter().any(|(p, _)| *p == https);
        if !used || !conflicts(&serve, &[(https, port)]).is_empty() {
            continue;
        }
        let https = format!("--https={https}");
        if let Err(e) = tailscale(&["serve", &https, "off"], SERVE_TIMEOUT).await {
            failures.push(e);
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn web(entries: &[(&str, &str)]) -> Value {
        let web: serde_json::Map<String, Value> = entries
            .iter()
            .map(|(host, proxy)| {
                (
                    host.to_string(),
                    json!({"Handlers": {"/": {"Proxy": proxy}}}),
                )
            })
            .collect();
        json!({ "Web": web })
    }

    #[test]
    fn enabled_means_both_local_ports_are_published() {
        let serve = web(&[("h:8444", &local(8765)), ("h:8443", &local(8766))]);
        assert!(serving(&serve, 8765, 8766));
        assert!(!serving(&serve, 8765, 9999));
        assert!(!serving(&json!({}), 8765, 8766));
    }

    #[test]
    fn another_applications_port_is_reported_and_ours_is_not() {
        assert_ne!(PANEL_HTTPS, 443);
        assert_ne!(VIEWER_HTTPS, 443);
        let wanted = [(PANEL_HTTPS, 8765), (VIEWER_HTTPS, 8766)];
        let serve = web(&[("h:443", &local(8787)), ("h:8444", &local(9999))]);
        assert_eq!(
            conflicts(&serve, &wanted),
            ["8444 ya lo usa otra aplicacion (http://127.0.0.1:9999)"]
        );
        assert!(conflicts(&web(&[("h:8444", &local(8765))]), &wanted).is_empty());
        let raw = json!({"TCP": {"8443": {"TCPForward": "127.0.0.1:22"}}});
        assert_eq!(conflicts(&raw, &wanted).len(), 1);
    }

    #[test]
    fn the_path_to_a_peer_is_direct_relayed_or_unknown() {
        let peer = |cur: &str, peer_relay: &str, relay: &str, active: bool| {
            json!({"Peer": {"a": {
                "HostName": "Phone", "DNSName": "iphone.tail.ts.net.",
                "TailscaleIPs": ["100.0.0.2"], "CurAddr": cur,
                "PeerRelay": peer_relay, "Relay": relay, "Active": active,
            }}})
        };
        let path =
            |status: &Value, host: &str| serde_json::to_value(parse_path(status, host)).unwrap();
        let direct = peer("192.168.1.2:41641", "", "mia", true);
        for host in [
            "100.0.0.2",
            "iphone.tail.ts.net",
            "iphone.tail.ts.net.",
            "iPhone",
            "phone",
        ] {
            assert_eq!(
                path(&direct, host),
                json!({"kind": "direct", "relay": null}),
                "{host}"
            );
        }
        assert_eq!(
            path(&peer("", "", "mia", true), "phone"),
            json!({"kind": "relay", "relay": "mia"})
        );
        assert_eq!(
            path(&peer("", "100.0.0.9:7:vni:1", "mia", true), "phone"),
            json!({"kind": "relay", "relay": null})
        );
        assert_eq!(path(&peer("", "", "mia", false), "phone"), Value::Null);
        assert_eq!(path(&direct, "other"), Value::Null);
        assert_eq!(path(&json!({}), "phone"), Value::Null);
    }

    #[test]
    fn only_ios_peers_are_listed() {
        let status = json!({
            "Self": {"DNSName": "pc.tail.ts.net.", "TailscaleIPs": ["100.0.0.1"]},
            "Peer": {
                "a": {"OS": "iOS", "HostName": "phone", "TailscaleIPs": ["100.0.0.2"], "Online": true},
                "b": {"OS": "linux", "HostName": "box"}
            }
        });
        assert_eq!(parse_me(&status).unwrap().dns_name, "pc.tail.ts.net");
        assert_eq!(
            parse_ios_peers(&status),
            [json!({"name": "phone", "ip": "100.0.0.2", "online": true})]
        );
    }
}
