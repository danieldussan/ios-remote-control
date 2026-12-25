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

/// Which of the iPhones on the cable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Which {
    Udid(String),
    /// Any whose UDID is not one of these.
    Unclaimed(Vec<String>),
}

impl Which {
    fn matches(&self, udid: &str) -> bool {
        match self {
            Which::Udid(wanted) => wanted == udid,
            Which::Unclaimed(skip) => skip.iter().all(|other| other != udid),
        }
    }
}

/// usbmuxd also lists Wi-Fi devices: those are ignored.
async fn on_cable() -> Result<Vec<UsbmuxdDevice>, DeviceError> {
    let mut usbmuxd = UsbmuxdConnection::default()
        .await
        .map_err(|_| DeviceError::NoUsbmuxd)?;
    let devices = usbmuxd
        .get_devices()
        .await
        .map_err(|_| DeviceError::NoUsbmuxd)?;
    Ok(devices
        .into_iter()
        .filter(|d| d.connection_type == Connection::Usb)
        .collect())
}

async fn cable(which: &Which) -> Result<UsbmuxdDevice, DeviceError> {
    on_cable()
        .await?
        .into_iter()
        .find(|d| which.matches(&d.udid))
        .ok_or(DeviceError::NoDevice)
}

/// The UDIDs on the cable; none when usbmuxd does not answer.
pub async fn attached() -> Vec<String> {
    let devices = bounded(on_cable()).await.unwrap_or_default();
    devices.into_iter().map(|d| d.udid).collect()
}

pub(crate) async fn provider(which: &Which) -> Result<UsbmuxdProvider, DeviceError> {
    let address = UsbmuxdAddr::from_env_var().map_err(|_| DeviceError::NoUsbmuxd)?;
    Ok(cable(which).await?.to_provider(address, LABEL))
}

pub async fn present(which: &Which) -> Result<bool, DeviceError> {
    bounded(async {
        match cable(which).await {
            Ok(_) => Ok(true),
            Err(DeviceError::NoDevice) => Ok(false),
            Err(error) => Err(error),
        }
    })
    .await
}

pub async fn detect(which: &Which) -> Result<DeviceInfo, DeviceError> {
    bounded(async {
        let provider = provider(which).await?;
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

async fn amfi(which: &Which) -> Result<AmfiClient, DeviceError> {
    let provider = provider(which).await?;
    provider
        .get_pairing_file()
        .await
        .map_err(|_| DeviceError::NotTrusted)?;
    Ok(AmfiClient::connect(&provider).await?)
}

pub async fn developer_mode(which: &Which) -> Result<bool, DeviceError> {
    bounded(async { Ok(amfi(which).await?.get_developer_mode_status().await?) }).await
}

/// Shows the switch in Settings.
pub async fn reveal(which: &Which) -> Result<(), DeviceError> {
    bounded(async {
        Ok(amfi(which)
            .await?
            .reveal_developer_mode_option_in_ui()
            .await?)
    })
    .await
}

/// The iPhone reboots.
pub async fn enable(which: &Which) -> Result<(), DeviceError> {
    bounded(async { Ok(amfi(which).await?.enable_developer_mode().await?) }).await
}

/// Answers the question shown after that reboot.
pub async fn accept(which: &Which) -> Result<(), DeviceError> {
    bounded(async { Ok(amfi(which).await?.accept_developer_mode().await?) }).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unassigned_entry_skips_the_iphones_of_the_others() {
        assert!(Which::Udid("A".into()).matches("A"));
        assert!(!Which::Udid("A".into()).matches("B"));
        assert!(!Which::Unclaimed(vec!["A".into()]).matches("A"));
        assert!(Which::Unclaimed(vec!["A".into()]).matches("B"));
    }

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
