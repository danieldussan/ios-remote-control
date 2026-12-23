//! HID input. The iPhone ignores every event unless a media stream is open.

use std::time::Duration;

use anyhow::{anyhow, bail};
use idevice::{
    ReadWrite, RsdService,
    core_device::{
        ButtonState, IndigoHidClient, KeyboardUsage, MainKeyboardService, PasteboardServiceClient,
        TOUCHSCREEN_STATE_CONTACT, TOUCHSCREEN_STATE_RELEASE, UniversalHidServiceClient,
    },
    rsd::RsdHandshake,
    tcp::handle::AdapterHandle,
};
use tokio::time::sleep;

const HOLD: Duration = Duration::from_millis(50);
const MODIFIER_LEAD: Duration = Duration::from_millis(40);
const CONSUMER_PAGE: u64 = 0x0c;
const LEFT_COMMAND: u8 = 0xe3;
const KEY_V: u8 = 0x19;

pub struct Input {
    hid: UniversalHidServiceClient<Box<dyn ReadWrite>>,
    buttons: IndigoHidClient<Box<dyn ReadWrite>>,
    pasteboard: PasteboardServiceClient<Box<dyn ReadWrite>>,
    /// Created on first use, so touch works even if the keyboard cannot be made.
    keyboard: Option<MainKeyboardService>,
}

fn button_usage(name: &str) -> anyhow::Result<u64> {
    Ok(match name {
        "home" => 0x40,
        "lock" => 0x30,
        "volume-up" => 0xe9,
        "volume-down" => 0xea,
        _ => bail!("unknown button: {name}"),
    })
}

impl Input {
    pub(super) async fn connect(
        adapter: &mut AdapterHandle,
        handshake: &mut RsdHandshake,
    ) -> anyhow::Result<Input> {
        Ok(Input {
            hid: UniversalHidServiceClient::connect_rsd(adapter, handshake)
                .await
                .map_err(|e| anyhow!("touch service: {e}"))?,
            buttons: IndigoHidClient::connect_rsd(adapter, handshake)
                .await
                .map_err(|e| anyhow!("button service: {e}"))?,
            pasteboard: PasteboardServiceClient::connect_rsd(adapter, handshake)
                .await
                .map_err(|e| anyhow!("pasteboard service: {e}"))?,
            keyboard: None,
        })
    }

    pub async fn touch(&mut self, contact: bool, x: u16, y: u16) -> anyhow::Result<()> {
        let state = if contact {
            TOUCHSCREEN_STATE_CONTACT
        } else {
            TOUCHSCREEN_STATE_RELEASE
        };
        self.hid.send_touchscreen(state, x, y, None).await?;
        Ok(())
    }

    /// The hold is timed here so a slow link never turns it into a long press.
    pub async fn tap(&mut self, x: u16, y: u16) -> anyhow::Result<()> {
        self.touch(true, x, y).await?;
        sleep(HOLD).await;
        self.touch(false, x, y).await
    }

    /// `usages` is the full set of keys held down; empty releases all.
    pub async fn keys(&mut self, usages: &[u8]) -> anyhow::Result<()> {
        let pressed = usages
            .iter()
            .map(|&u| KeyboardUsage::new(u.into()))
            .collect::<Result<Vec<_>, _>>()?;
        if self.keyboard.is_none() {
            self.keyboard = Some(self.hid.create_main_keyboard().await?);
        }
        if let Some(keyboard) = self.keyboard.as_mut() {
            self.hid.set_main_keyboard_usages(keyboard, pressed).await?;
        }
        Ok(())
    }

    pub async fn button(&mut self, name: &str) -> anyhow::Result<()> {
        let usage = button_usage(name)?;
        self.buttons
            .send_button(CONSUMER_PAGE, usage, ButtonState::Down)
            .await?;
        sleep(HOLD).await;
        self.buttons
            .send_button(CONSUMER_PAGE, usage, ButtonState::Up)
            .await?;
        Ok(())
    }

    pub async fn paste(&mut self, text: &str) -> anyhow::Result<()> {
        self.pasteboard.set_text(text, "general").await?;
        self.keys(&[LEFT_COMMAND]).await?;
        sleep(MODIFIER_LEAD).await;
        self.keys(&[LEFT_COMMAND, KEY_V]).await?;
        sleep(HOLD).await;
        self.keys(&[]).await
    }
}
