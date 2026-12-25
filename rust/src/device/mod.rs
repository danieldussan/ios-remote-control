//! Connection to one iPhone and the three things done with it.

pub mod arrival;
pub mod ddi;
mod h264;
mod input;
pub mod lockdown;
mod lockstate;
pub mod model;
mod offer;
pub mod pairing;
pub mod services;
pub mod stream;
pub mod tunnel;

use std::{
    io,
    time::{Duration, Instant},
};

use anyhow::{Context, anyhow};
use idevice::{
    IdeviceError, RsdService,
    core_device::{ImageFormat, PasteboardServiceClient, ScreenCaptureServiceClient},
    lockdown::LockdownClient,
};

use crate::stats::Meter;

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

/// The tunnel itself failed. A timeout only says that the answer is late.
pub fn broken(error: &anyhow::Error) -> bool {
    let socket = match error.downcast_ref::<IdeviceError>() {
        Some(IdeviceError::Socket(socket)) => Some(socket),
        _ => error.downcast_ref::<io::Error>(),
    };
    socket.is_some_and(|socket| socket.kind() != io::ErrorKind::TimedOut)
}

/// What a reading of the vitals gets; `None` for what the iPhone does not say.
pub struct Power {
    pub battery: Option<u8>,
    pub charging: Option<bool>,
    pub locked: Option<bool>,
}

pub struct Device {
    tunnel: tunnel::Tunnel,
    /// Video bits per second for the next stream; `None` leaves the offer as is.
    pub bitrate_cap: Option<u64>,
    /// Ask for H.264 in the next stream, for a viewer that cannot decode HEVC.
    pub h264: bool,
    meter: Meter,
    latency: Option<Duration>,
}

impl Device {
    /// The futures of `idevice` are tens to hundreds of KB and every caller embeds them, so
    /// each one is boxed here, where it is called.
    pub async fn connect(target: &Target, meter: &Meter) -> anyhow::Result<Device> {
        let tunnel = match target {
            Target::Usb { udid } => Box::pin(tunnel::usb(udid.as_deref(), meter)).await?,
            Target::Network { host, port, udid } => {
                // pymobiledevice3 derives its identifier from the same hostname.
                let hostname = pairing::hostname()?;
                let pairing = pairing::load(udid, &hostname)?;
                Box::pin(tunnel::network(host, *port, pairing, &hostname, meter)).await?
            }
        };
        Ok(Device {
            tunnel,
            bitrate_cap: None,
            h264: false,
            meter: meter.clone(),
            latency: None,
        })
    }

    /// The meter of this connection.
    pub fn meter(&self) -> &Meter {
        &self.meter
    }

    /// Round trip of the last lockdown connection.
    pub fn latency(&self) -> Option<Duration> {
        self.latency
    }

    /// Number of RSD services offered by the device.
    pub fn services(&self) -> usize {
        self.tunnel.handshake.services.len()
    }

    /// Name and milliseconds of each connection step.
    pub fn connect_steps(&self) -> &[(&'static str, u128)] {
        &self.tunnel.steps
    }

    /// One picture of the main display. The error keeps its type: `arrival` reads it.
    async fn image(&mut self, format: ImageFormat) -> Result<Vec<u8>, IdeviceError> {
        let mut client = ScreenCaptureServiceClient::connect_rsd(
            &mut self.tunnel.adapter,
            &mut self.tunnel.handshake,
        )
        .await?;
        client.take_screenshot(None, format).await
    }

    /// PNG of the main display. Works with or without a stream.
    pub async fn screenshot(&mut self) -> anyhow::Result<Vec<u8>> {
        self.image(ImageFormat::Png).await.context("screenshot")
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

    async fn lockdown(&mut self) -> anyhow::Result<LockdownClient> {
        // In two parts: opening the port is one round trip, timed at no extra traffic.
        let port = self.lockdown_port()?;
        let start = Instant::now();
        // The errors keep their type: `broken` reads it.
        let stream = self.tunnel.adapter.connect(port).await;
        let stream = stream.context("lockdown service")?;
        self.latency = Some(start.elapsed());
        <LockdownClient as RsdService>::from_stream(Box::new(stream))
            .await
            .context("lockdown service")
    }

    fn lockdown_port(&self) -> anyhow::Result<u16> {
        let name = LockdownClient::rsd_service_name();
        let service = self.tunnel.handshake.services.get(&*name);
        Ok(service.context("lockdown service: not offered")?.port)
    }

    /// Opens a port inside the tunnel and drops it, behind whatever video is queued there,
    /// so the time says how late the video is. Borrows nothing: it runs beside a stream.
    pub fn round_trip(&self) -> anyhow::Result<impl Future<Output = io::Result<Duration>> + use<>> {
        let port = self.lockdown_port()?;
        let mut adapter = self.tunnel.adapter.clone();
        Ok(async move {
            let start = Instant::now();
            adapter.connect(port).await?;
            Ok(start.elapsed())
        })
    }

    async fn value(
        &mut self,
        key: Option<&str>,
        domain: Option<&str>,
    ) -> anyhow::Result<plist::Value> {
        let mut client = self.lockdown().await?;
        client
            .get_value(key, domain)
            .await
            .context("lockdown value")
    }

    pub async fn product_type(&mut self) -> anyhow::Result<String> {
        let value = self.value(Some("ProductType"), None).await?;
        value.into_string().context("product type: not a string")
    }

    pub async fn ios(&mut self) -> anyhow::Result<String> {
        let value = self.value(Some("ProductVersion"), None).await?;
        value.into_string().context("iOS version: not a string")
    }

    /// Pixels of the screen as lockdown says them. Not yet checked on a real iPhone.
    pub async fn screen_size(&mut self) -> anyhow::Result<(u32, u32)> {
        let mut client = self.lockdown().await?;
        let mut side = async |key| {
            let value = client.get_value(Some(key), Some("com.apple.mobile.iTunes"));
            let value = value.await.context("lockdown value")?;
            let pixels = value.as_unsigned_integer();
            let pixels = pixels.and_then(|pixels| u32::try_from(pixels).ok());
            pixels
                .filter(|pixels| *pixels > 0)
                .context("screen size: not a number")
        };
        Ok((side("ScreenWidth").await?, side("ScreenHeight").await?))
    }

    /// Over one connection: each costs round trips of its own.
    pub async fn battery_and_lock(&mut self) -> anyhow::Result<Power> {
        let mut client = self.lockdown().await?;
        let value = client
            .get_value(None, Some("com.apple.mobile.battery"))
            .await
            .context("lockdown value")?;
        let battery = value.as_dictionary().context("battery: not a dictionary")?;
        let percent = battery
            .get("BatteryCurrentCapacity")
            .and_then(plist::Value::as_unsigned_integer)
            .and_then(|percent| u8::try_from(percent).ok());
        let charging = battery
            .get("BatteryIsCharging")
            .and_then(plist::Value::as_boolean);
        let locked = client.get_value(Some("PasswordProtected"), None).await;
        Ok(Power {
            battery: percent,
            charging,
            locked: locked.ok().and_then(|value| value.as_boolean()),
        })
    }

    /// Unverified whether this follows the lock screen: the live spike says.
    pub async fn password_protected(&mut self) -> anyhow::Result<bool> {
        let value = self.value(Some("PasswordProtected"), None).await?;
        value
            .as_boolean()
            .context("password protected: not a boolean")
    }

    /// System language. The keyboard layout in use is not exposed by the iPhone.
    pub async fn language(&mut self) -> anyhow::Result<String> {
        let value = self
            .value(Some("Language"), Some("com.apple.international"))
            .await?;
        value.into_string().context("language: not a string")
    }

    pub async fn start_stream(&mut self) -> anyhow::Result<Stream> {
        Box::pin(Stream::start(
            &mut self.tunnel.adapter,
            &mut self.tunnel.handshake,
            self.bitrate_cap,
            self.h264,
        ))
        .await
    }

    /// Events only land while a `Stream` is open.
    pub async fn input(&mut self) -> anyhow::Result<Input> {
        Box::pin(Input::connect(
            &mut self.tunnel.adapter,
            &mut self.tunnel.handshake,
        ))
        .await
    }
}
