//! The two ways to reach the RSD services of the iPhone.

use std::{net::SocketAddr, time::Duration, time::Instant};

use anyhow::{Context, anyhow, bail};
use idevice::{
    IdeviceService, ReadWrite,
    core_device_proxy::CoreDeviceProxy,
    remote_pairing::{
        RemotePairingClient, RpPairingFile, RpPairingSocket, connect_tls_psk_tunnel_native,
    },
    rsd::RsdHandshake,
    tcp::{adapter::Adapter, handle::AdapterHandle},
    tunnel::TunnelInfo,
    usbmuxd::{Connection, UsbmuxdAddr, UsbmuxdConnection},
};
use tokio::net::{TcpStream, lookup_host};

use crate::stats::Meter;

const STEP_TIMEOUT: Duration = Duration::from_secs(20);
const LABEL: &str = "ios-viewer";

pub struct Tunnel {
    pub adapter: AdapterHandle,
    pub handshake: RsdHandshake,
    /// The pairing connection must outlive a network tunnel.
    pub keep_alive: Option<Box<dyn std::any::Any + Send + Sync>>,
    /// Milliseconds spent in each step.
    pub steps: Vec<(&'static str, u128)>,
}

#[derive(Default)]
struct Steps(Vec<(&'static str, u128)>);

impl Steps {
    /// Runs one step with a timeout and names it in the error.
    async fn run<T, E: std::fmt::Display>(
        &mut self,
        name: &'static str,
        step: impl Future<Output = Result<T, E>>,
    ) -> anyhow::Result<T> {
        let start = Instant::now();
        let value = tokio::time::timeout(STEP_TIMEOUT, step)
            .await
            .map_err(|_| anyhow!("{name}: timed out after {STEP_TIMEOUT:?}"))?
            .map_err(|e| anyhow!("{name}: {e}"))?;
        self.0.push((name, start.elapsed().as_millis()));
        Ok(value)
    }
}

pub async fn usb(udid: Option<&str>, meter: &Meter) -> anyhow::Result<Tunnel> {
    let mut steps = Steps::default();
    let mut usbmuxd = steps.run("usbmuxd", UsbmuxdConnection::default()).await?;
    let devices = steps.run("list devices", usbmuxd.get_devices()).await?;
    let device = devices
        .into_iter()
        .find(|d| d.connection_type == Connection::Usb && udid.is_none_or(|u| u == d.udid))
        .context("no iPhone on USB")?;
    let address = UsbmuxdAddr::from_env_var().map_err(|_| anyhow!("bad usbmuxd address"))?;
    let provider = device.to_provider(address, LABEL);
    let proxy = steps
        .run("core device proxy", CoreDeviceProxy::connect(&provider))
        .await?;
    // By hand instead of `create_software_tunnel`, to meter the stream.
    let tunnel = proxy.into_tunnel();
    let info = tunnel.info.clone();
    let adapter = adapter(tunnel.into_inner(), &info, meter)?;
    rsd(adapter, info.server_rsd_port, None, steps).await
}

/// Pair-verify with the existing record only. `connect()`/`pair()` are never
/// called: they would create a new pairing when verification fails.
pub async fn network(
    host: &str,
    port: u16,
    mut pairing: RpPairingFile,
    hostname: &str,
    meter: &Meter,
) -> anyhow::Result<Tunnel> {
    let mut steps = Steps::default();
    let mut address: SocketAddr = steps
        .run("resolve", lookup_host((host, port)))
        .await?
        .next()
        .context("resolve: no address")?;
    let socket = steps
        .run("pairing TCP", TcpStream::connect(address))
        .await?;
    let mut client = RemotePairingClient::new(RpPairingSocket::new(socket), hostname);
    steps
        .run("attempt pair verify", client.attempt_pair_verify())
        .await?;
    steps
        .run("validate pairing", client.validate_pairing(&mut pairing))
        .await?;
    address.set_port(
        steps
            .run("create listener", client.create_tcp_listener())
            .await?,
    );
    let socket = steps.run("tunnel TCP", TcpStream::connect(address)).await?;
    let tunnel = steps
        .run(
            "TLS tunnel",
            connect_tls_psk_tunnel_native(socket, client.encryption_key()),
        )
        .await?;
    let info = tunnel.info.clone();
    let adapter = adapter(tunnel.into_inner(), &info, meter)?;
    let keep_alive: Box<dyn std::any::Any + Send + Sync> = Box::new(client);
    rsd(adapter, info.server_rsd_port, Some(keep_alive), steps).await
}

/// The IP stack over a tunnel of raw IP packets, counting what arrives.
fn adapter(
    stream: impl ReadWrite + 'static,
    info: &TunnelInfo,
    meter: &Meter,
) -> anyhow::Result<AdapterHandle> {
    if info.mtu < 1280 {
        bail!("tunnel: MTU {} is too small", info.mtu);
    }
    let mut adapter = Adapter::new(
        Box::new(meter.wrap(stream)),
        info.client_address.parse().context("client address")?,
        info.server_address.parse().context("server address")?,
    );
    adapter.set_mss(usize::from(info.mtu).min(8192) - 60);
    Ok(adapter.to_async_handle())
}

async fn rsd(
    mut adapter: AdapterHandle,
    port: u16,
    keep_alive: Option<Box<dyn std::any::Any + Send + Sync>>,
    mut steps: Steps,
) -> anyhow::Result<Tunnel> {
    let stream = steps.run("RSD connect", adapter.connect(port)).await?;
    let handshake = steps
        .run("RSD handshake", RsdHandshake::new(stream))
        .await?;
    Ok(Tunnel {
        adapter,
        handshake,
        keep_alive,
        steps: steps.0,
    })
}
