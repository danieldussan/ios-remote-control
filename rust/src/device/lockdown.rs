//! The USB-only operations: presence, identity and Developer Mode. Every call
//! opens its own connection, because the iPhone drops sessions when it reboots.

use std::time::Duration;

use idevice::{
    IdeviceError, IdeviceService,
    amfi::AmfiClient,
    lockdown::LockdownClient,
    provider::{IdeviceProvider, UsbmuxdProvider},
    usbmuxd::{Connection, UsbmuxdAddr, UsbmuxdConnection, UsbmuxdDevice},
};
use tokio::time::timeout;

const TIMEOUT: Duration = Duration::from_secs(10);
const LABEL: &str = "ares-connect-agent";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceError {
    NoUsbmuxd,
    NoDevice,
    NotTrusted,
    Locked,
    /// Developer Mode cannot be enabled remotely while a passcode is set.
    PasscodeSet,
    Other(String),
}

impl std::fmt::Display for DeviceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            DeviceError::NoUsbmuxd => "usbmuxd is not available",
            DeviceError::NoDevice => "no iPhone on USB",
            DeviceError::NotTrusted => "the iPhone does not trust this computer",
            DeviceError::Locked => "the iPhone is locked",
            DeviceError::PasscodeSet => "Device has a passcode set",
            DeviceError::Other(message) => message,
        })
    }
}

impl std::error::Error for DeviceError {}

impl From<IdeviceError> for DeviceError {
    fn from(error: IdeviceError) -> DeviceError {
        match error {
            IdeviceError::PasswordProtected | IdeviceError::DeviceLocked => DeviceError::Locked,
            IdeviceError::InvalidHostID
            | IdeviceError::PairingDialogResponsePending
            | IdeviceError::UserDeniedPairing => DeviceError::NotTrusted,
            IdeviceError::UnknownErrorType(text) if text.contains("Device has a passcode set") => {
                DeviceError::PasscodeSet
            }
            other => DeviceError::Other(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: String,
    pub model: String,
    pub ios: String,
    pub udid: String,
}

impl DeviceInfo {
    pub fn ios_major(&self) -> u32 {
        self.ios
            .split('.')
            .next()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }
}

async fn bounded<T>(work: impl Future<Output = Result<T, DeviceError>>) -> Result<T, DeviceError> {
    timeout(TIMEOUT, work)
        .await
        .unwrap_or_else(|_| Err(DeviceError::Other("timeout".into())))
}

/// The iPhone on the cable. usbmuxd also lists Wi-Fi devices: those are ignored.
async fn cable() -> Result<UsbmuxdDevice, DeviceError> {
    let mut usbmuxd = UsbmuxdConnection::default()
        .await
        .map_err(|_| DeviceError::NoUsbmuxd)?;
    usbmuxd
        .get_devices()
        .await
        .map_err(|_| DeviceError::NoUsbmuxd)?
        .into_iter()
        .find(|d| d.connection_type == Connection::Usb)
        .ok_or(DeviceError::NoDevice)
}

pub(crate) async fn provider() -> Result<UsbmuxdProvider, DeviceError> {
    let address = UsbmuxdAddr::from_env_var().map_err(|_| DeviceError::NoUsbmuxd)?;
    Ok(cable().await?.to_provider(address, LABEL))
}

pub async fn present() -> Result<bool, DeviceError> {
    bounded(async {
        match cable().await {
            Ok(_) => Ok(true),
            Err(DeviceError::NoDevice) => Ok(false),
            Err(error) => Err(error),
        }
    })
    .await
}

pub async fn detect() -> Result<DeviceInfo, DeviceError> {
    bounded(async {
        let provider = provider().await?;
        let pairing = provider
            .get_pairing_file()
            .await
            .map_err(|_| DeviceError::NotTrusted)?;
        let mut lockdown = LockdownClient::connect(&provider).await?;
        lockdown.start_session(&pairing).await?;
        let mut text = async |key: &str| -> Result<String, DeviceError> {
            let value = lockdown.get_value(Some(key), None).await?;
            Ok(value.into_string().unwrap_or_default())
        };
        Ok(DeviceInfo {
            name: text("DeviceName").await?,
            model: text("ProductType").await?,
            ios: text("ProductVersion").await?,
            udid: text("UniqueDeviceID").await?,
        })
    })
    .await
}

async fn amfi() -> Result<AmfiClient, DeviceError> {
    let provider = provider().await?;
    provider
        .get_pairing_file()
        .await
        .map_err(|_| DeviceError::NotTrusted)?;
    Ok(AmfiClient::connect(&provider).await?)
}

pub async fn developer_mode() -> Result<bool, DeviceError> {
    bounded(async { Ok(amfi().await?.get_developer_mode_status().await?) }).await
}

/// Shows the switch in Settings.
pub async fn reveal() -> Result<(), DeviceError> {
    bounded(async { Ok(amfi().await?.reveal_developer_mode_option_in_ui().await?) }).await
}

/// The iPhone reboots.
pub async fn enable() -> Result<(), DeviceError> {
    bounded(async { Ok(amfi().await?.enable_developer_mode().await?) }).await
}

/// Answers the question shown after that reboot.
pub async fn accept() -> Result<(), DeviceError> {
    bounded(async { Ok(amfi().await?.accept_developer_mode().await?) }).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_map_to_what_the_wizard_tells_apart() {
        let map = |e: IdeviceError| DeviceError::from(e);
        assert_eq!(map(IdeviceError::PasswordProtected), DeviceError::Locked);
        assert_eq!(map(IdeviceError::DeviceLocked), DeviceError::Locked);
        assert_eq!(map(IdeviceError::InvalidHostID), DeviceError::NotTrusted);
        assert_eq!(
            map(IdeviceError::UserDeniedPairing),
            DeviceError::NotTrusted
        );
        assert_eq!(
            map(IdeviceError::UnknownErrorType(
                "Device has a passcode set".into()
            )),
            DeviceError::PasscodeSet
        );
        assert!(matches!(
            map(IdeviceError::UnknownErrorType("x".into())),
            DeviceError::Other(_)
        ));
    }
}
