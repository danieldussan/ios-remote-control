//! Whether the iPhone is locked, from CoreDevice. `idevice` has no client for this feature.

use std::borrow::Cow;

use anyhow::anyhow;
use idevice::{IdeviceError, ReadWrite, RsdService, core_device::CoreDeviceServiceClient};

use super::Device;

struct DeviceInfoClient(CoreDeviceServiceClient<Box<dyn ReadWrite>>);

impl RsdService for DeviceInfoClient {
    fn rsd_service_name() -> Cow<'static, str> {
        "com.apple.coredevice.deviceinfo".into()
    }

    async fn from_stream(stream: Box<dyn ReadWrite>) -> Result<Self, IdeviceError> {
        CoreDeviceServiceClient::new(stream).await.map(Self)
    }
}

impl Device {
    /// The raw answer: what its values mean is for the live spike to say.
    pub async fn lock_state(&mut self) -> anyhow::Result<plist::Value> {
        let mut client =
            DeviceInfoClient::connect_rsd(&mut self.tunnel.adapter, &mut self.tunnel.handshake)
                .await
                .map_err(|e| anyhow!("device info service: {e}"))?;
        client
            .0
            .invoke("com.apple.coredevice.feature.getlockstate", None)
            .await
            .map_err(|e| anyhow!("lock state: {e}"))
    }
}
