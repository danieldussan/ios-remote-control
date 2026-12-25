//! Sources that may tell the system passcode prompt from an imitation. Under test by
//! `probe prompts`: see `docs/work/passcode-prompts/spike.md`.

use anyhow::anyhow;
use idevice::{
    ReadWrite, RsdService, core_device::AppServiceClient, dvt::remote_server::RemoteServerClient,
    os_trace_relay::OsTraceRelayClient,
};

use super::Device;

/// Whether a process path belongs to iOS. Only the start counts: an app chooses the names
/// inside its bundle, never where the bundle lives.
pub fn is_system(path: &str) -> bool {
    let path = path.strip_prefix("file://").unwrap_or(path);
    (path.starts_with("/Applications/") || path.starts_with("/System/"))
        && !path.split('/').any(|part| part == "..")
}

impl Device {
    /// Pid and executable path of every process; an empty path if the iPhone gives none.
    pub async fn processes(&mut self) -> anyhow::Result<Vec<(u32, String)>> {
        let mut client =
            AppServiceClient::connect_rsd(&mut self.tunnel.adapter, &mut self.tunnel.handshake)
                .await
                .map_err(|e| anyhow!("app service: {e}"))?;
        let processes = client
            .list_processes()
            .await
            .map_err(|e| anyhow!("list processes: {e}"))?;
        Ok(processes
            .into_iter()
            .map(|p| {
                let path = p.executable_url.map(|url| url.relative);
                (p.pid, path.unwrap_or_default())
            })
            .collect())
    }

    /// The system log relay, on its own connection. It carries private data: filter it.
    pub async fn os_trace(&mut self) -> anyhow::Result<OsTraceRelayClient> {
        OsTraceRelayClient::connect_rsd(&mut self.tunnel.adapter, &mut self.tunnel.handshake)
            .await
            .map_err(|e| anyhow!("log relay service: {e}"))
    }

    /// The Instruments service hub, for app state notifications.
    pub async fn instruments(&mut self) -> anyhow::Result<RemoteServerClient<Box<dyn ReadWrite>>> {
        RemoteServerClient::connect_rsd(&mut self.tunnel.adapter, &mut self.tunnel.handshake)
            .await
            .map_err(|e| anyhow!("instruments service: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_paths_of_the_system_volume_are_system() {
        for path in [
            "/Applications/CoreAuthUI.app/CoreAuthUI",
            "/System/Library/CoreServices/SpringBoard.app/SpringBoard",
            "file:///Applications/CoreAuthUI.app/CoreAuthUI",
            "file:///System/Library/CoreServices/SpringBoard.app/SpringBoard",
        ] {
            assert!(is_system(path), "{path}");
        }
        for path in [
            "/private/var/containers/Bundle/Application/A1/Fake.app/Fake",
            "file:///private/var/containers/Bundle/Application/A1/Fake.app/Fake",
            "",
            "/private/var/containers/Bundle/Application/A1/Fake.app/Applications/CoreAuthUI",
            "/System/../private/var/containers/Bundle/Application/A1/Fake.app/Fake",
        ] {
            assert!(!is_system(path), "{path}");
        }
    }
}
