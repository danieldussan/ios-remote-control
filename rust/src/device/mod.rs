//! Connection to one iPhone and the three things done with it.

pub mod ddi;
pub mod input;
pub mod lockdown;
mod offer;
pub mod pairing;
pub mod services;
pub mod stream;
pub mod tunnel;

use anyhow::{Context, anyhow};
use idevice::{
    RsdService,
    core_device::{
        ImageFormat, OrientationServiceClient, PasteboardServiceClient, RotationDirection,
        ScreenCaptureServiceClient,
    },
    lockdown::LockdownClient,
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
    /// Video bits per second for the next stream; `None` leaves the offer as is.
    pub bitrate_cap: Option<u64>,
}

impl Device {
    pub async fn connect(target: &Target) -> anyhow::Result<Device> {
        let tunnel = match target {
            Target::Usb { udid } => tunnel::usb(udid.as_deref()).await?,
            Target::Network { host, port, udid } => {
                // pymobiledevice3 derives its identifier from the same hostname.
                let hostname = pairing::hostname()?;
                let pairing = pairing::load(udid, &hostname)?;
                tunnel::network(host, *port, pairing, &hostname).await?
            }
        };
        Ok(Device {
            tunnel,
            bitrate_cap: None,
        })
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

    /// Text on the general pasteboard; `None` when it holds none.
    pub async fn copied_text(&mut self) -> anyhow::Result<Option<String>> {
        let mut client = PasteboardServiceClient::connect_rsd(
            &mut self.tunnel.adapter,
            &mut self.tunnel.handshake,
        )
        .await
        .map_err(|e| anyhow!("pasteboard service: {e}"))?;
        let snapshot = client
            .get("general")
            .await
            .map_err(|e| anyhow!("pasteboard: {e}"))?;
        Ok(snapshot.text())
    }

    pub async fn rotate(&mut self, direction: RotationDirection) -> anyhow::Result<()> {
        let mut client = OrientationServiceClient::connect_rsd(
            &mut self.tunnel.adapter,
            &mut self.tunnel.handshake,
        )
        .await
        .map_err(|e| anyhow!("orientation service: {e}"))?;
        client
            .rotate(direction)
            .await
            .map_err(|e| anyhow!("rotate: {e}"))?;
        Ok(())
    }

    /// System language. The keyboard layout in use is not exposed by the iPhone.
    pub async fn language(&mut self) -> anyhow::Result<String> {
        let mut client =
            LockdownClient::connect_rsd(&mut self.tunnel.adapter, &mut self.tunnel.handshake)
                .await
                .map_err(|e| anyhow!("lockdown service: {e}"))?;
        let value = client
            .get_value(Some("Language"), Some("com.apple.international"))
            .await
            .map_err(|e| anyhow!("language: {e}"))?;
        value.into_string().context("language: not a string")
    }

    pub async fn start_stream(&mut self) -> anyhow::Result<Stream> {
        Stream::start(
            &mut self.tunnel.adapter,
            &mut self.tunnel.handshake,
            self.bitrate_cap,
        )
        .await
    }

    /// Events only land while a `Stream` is open.
    pub async fn input(&mut self) -> anyhow::Result<Input> {
        Input::connect(&mut self.tunnel.adapter, &mut self.tunnel.handshake).await
    }
}
