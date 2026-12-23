//! Apps and home screen layout.

use std::pin::pin;

use anyhow::anyhow;
use futures_util::StreamExt;
use idevice::{
    RsdService,
    core_device::{AppListEntry, AppServiceClient, ImageFormat, ScreenCaptureServiceClient},
    springboardservices::SpringBoardServicesClient,
};

use super::Device;

/// Layout format that `layout.rs` expects; without it SpringBoard answers another one.
const ICON_FORMAT: &str = "2";

/// An open layout connection. SpringBoard does not answer a write, so keep the
/// writer alive until a second connection has read the change back.
pub struct Springboard(SpringBoardServicesClient);

impl Springboard {
    pub async fn read(&mut self) -> anyhow::Result<plist::Value> {
        self.0
            .get_icon_state(Some(ICON_FORMAT))
            .await
            .map_err(|e| anyhow!("read home layout: {e}"))
    }

    pub async fn write(&mut self, state: plist::Value) -> anyhow::Result<()> {
        self.0
            .set_icon_state(state)
            .await
            .map_err(|e| anyhow!("write home layout: {e}"))
    }
}

impl Device {
    /// JPEG, or PNG if the iPhone refuses: the PNG is several times larger.
    pub async fn capture(&mut self) -> anyhow::Result<Vec<u8>> {
        let jpeg = async {
            let mut client = ScreenCaptureServiceClient::connect_rsd(
                &mut self.tunnel.adapter,
                &mut self.tunnel.handshake,
            )
            .await?;
            client.take_screenshot(None, ImageFormat::Jpeg).await
        };
        match jpeg.await {
            Ok(image) => Ok(image),
            Err(_) => self.screenshot().await,
        }
    }

    /// Installed apps without the hidden and internal ones.
    pub async fn apps(&mut self) -> anyhow::Result<Vec<AppListEntry>> {
        let mut client =
            AppServiceClient::connect_rsd(&mut self.tunnel.adapter, &mut self.tunnel.handshake)
                .await
                .map_err(|e| anyhow!("app service: {e}"))?;
        // Streamed: `list_apps` asks for one huge reply that never arrives.
        let mut stream = pin!(client.stream_apps(true, true, false, false, true));
        let mut apps = Vec::new();
        while let Some(app) = stream.next().await {
            apps.push(app.map_err(|e| anyhow!("list apps: {e}"))?);
        }
        Ok(apps)
    }

    /// Never kills a running app: the user keeps the state they had.
    pub async fn launch(&mut self, bundle_id: &str) -> anyhow::Result<()> {
        let mut client =
            AppServiceClient::connect_rsd(&mut self.tunnel.adapter, &mut self.tunnel.handshake)
                .await
                .map_err(|e| anyhow!("app service: {e}"))?;
        client
            .launch_application(bundle_id, &[], false, false, None, None, None)
            .await
            .map_err(|e| anyhow!("launch app: {e}"))?;
        Ok(())
    }

    pub async fn springboard(&mut self) -> anyhow::Result<Springboard> {
        SpringBoardServicesClient::connect_rsd(&mut self.tunnel.adapter, &mut self.tunnel.handshake)
            .await
            .map(Springboard)
            .map_err(|e| anyhow!("springboard service: {e}"))
    }
}
