//! Connection to one iPhone and the three things done with it.

pub mod input;
pub mod pairing;
pub mod services;
pub mod stream;
pub mod tunnel;

use anyhow::{Context, anyhow};
use idevice::{
    RsdService,
    core_device::{ImageFormat, ScreenCaptureServiceClient},
};

pub use input::Input;
pub use stream::{AccessUnit, Rctl, Stream};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Usb {
        udid: Option<String>,
    },
    Network {
        host: String,
        port: u16,
        udid: String,
    },
}

pub struct Device {
    tunnel: tunnel::Tunnel,
}

impl Device {
    pub async fn connect(target: &Target) -> anyhow::Result<Device> {
        let tunnel = match target {
            Target::Usb { udid } => tunnel::usb(udid.as_deref()).await?,
            Target::Network { host, port, udid } => {
                // pymobiledevice3 derives its identifier from the same hostname.
                let hostname = std::fs::read_to_string("/proc/sys/kernel/hostname")
                    .context("cannot read the hostname")?;
                let hostname = hostname.trim();
                let pairing = pairing::load(udid, hostname)?;
                tunnel::network(host, *port, pairing, hostname).await?
            }
        };
        Ok(Device { tunnel })
    }

    /// Number of RSD services offered by the device.
    pub fn services(&self) -> usize {
        self.tunnel.handshake.services.len()
    }

    /// Name and milliseconds of each connection step.
    pub fn connect_steps(&self) -> &[(&'static str, u128)] {
        &self.tunnel.steps
    }

    /// PNG of the main display. Works with or without a stream.
    pub async fn screenshot(&mut self) -> anyhow::Result<Vec<u8>> {
        let mut client = ScreenCaptureServiceClient::connect_rsd(
            &mut self.tunnel.adapter,
            &mut self.tunnel.handshake,
        )
        .await
        .map_err(|e| anyhow!("screen capture service: {e}"))?;
        client
            .take_screenshot(None, ImageFormat::Png)
            .await
            .map_err(|e| anyhow!("screenshot: {e}"))
    }

    pub async fn start_stream(&mut self) -> anyhow::Result<Stream> {
        Stream::start(&mut self.tunnel.adapter, &mut self.tunnel.handshake).await
    }

    /// Events only land while a `Stream` is open.
    pub async fn input(&mut self) -> anyhow::Result<Input> {
        Input::connect(&mut self.tunnel.adapter, &mut self.tunnel.handshake).await
    }
}
