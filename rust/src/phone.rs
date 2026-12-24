//! Actions on the iPhone over a tunnel kept open between calls.

mod input;
mod restore;
mod secret;

use std::{path::PathBuf, time::Duration};

use anyhow::{Context, anyhow, bail};
use tokio::{sync::Mutex, time::sleep};

use crate::{
    config::{self, Config, Entry, Mode},
    device::{Device, Target},
    layout::{self, State},
};

pub type Point = (u16, u16);

const DEFAULT_AGENT_URL: &str = "http://127.0.0.1:8765";
/// How long a written layout may take to be readable.
const LAYOUT_TIMEOUT: Duration = Duration::from_secs(5);
/// idevice calls have no timeout of their own: a dead link must not hang a tool.
const ACTION_TIMEOUT: Duration = Duration::from_secs(60);

struct Link {
    target: Target,
    device: Device,
}

pub struct Phone {
    config_path: PathBuf,
    agent_url: String,
    link: Mutex<Option<Link>>,
    /// Two gestures at once would mix.
    gesture: Mutex<()>,
}

#[derive(serde::Serialize)]
pub struct App {
    pub name: String,
    pub bundle_id: String,
}

fn usb_present() -> impl Future<Output = bool> {
    use idevice::usbmuxd::{Connection, UsbmuxdConnection};
    let lookup = async {
        let mut usbmuxd = UsbmuxdConnection::default().await.ok()?;
        usbmuxd.get_devices().await.ok()
    };
    async {
        tokio::time::timeout(Duration::from_secs(5), lookup)
            .await
            .ok()
            .flatten()
            .is_some_and(|d| d.iter().any(|d| d.connection_type == Connection::Usb))
    }
}

async fn target(config: &Entry) -> anyhow::Result<Target> {
    let network = match config.mode {
        Mode::Usb => false,
        Mode::Network => true,
        Mode::Auto => !usb_present().await,
    };
    if !network {
        return Ok(Target::Usb { udid: None });
    }
    match (&config.host, &config.udid) {
        (Some(host), Some(udid)) => Ok(Target::Network {
            host: host.clone(),
            port: config.port,
            udid: udid.clone(),
        }),
        _ => bail!("network mode needs host and udid: pair over USB first"),
    }
}

/// Order and content of the non-empty pages: what a write must have achieved.
fn arrangement(state: &State) -> Vec<serde_json::Value> {
    layout::summarize(state)
        .into_iter()
        .map(|mut page| page["icons"].take())
        .filter(|icons| icons.as_array().is_some_and(|i| !i.is_empty()))
        .collect()
}

impl Phone {
    pub fn new(config_path: PathBuf, agent_url: impl Into<String>) -> Phone {
        Phone {
            config_path,
            agent_url: agent_url.into(),
            link: Mutex::new(None),
            gesture: Mutex::new(()),
        }
    }

    pub fn from_env() -> Phone {
        let url = std::env::var("IOSRC_AGENT_URL").unwrap_or_else(|_| DEFAULT_AGENT_URL.into());
        Phone::new(config::path(), url)
    }

    pub fn config_path(&self) -> &std::path::Path {
        &self.config_path
    }

    /// Drops the tunnel, after whatever is using it has finished.
    pub async fn close(&self) {
        self.link.lock().await.take();
    }

    /// The tunnel for the current config, reused while the route stays the same.
    async fn open<'a>(&self, link: &'a mut Option<Link>) -> anyhow::Result<&'a mut Device> {
        let target = target(Config::load(&self.config_path).first()).await?;
        if link.as_ref().is_some_and(|l| l.target != target) {
            link.take(); // The cable or the mode changed.
        }
        let link = match link {
            Some(link) => link,
            None => link.insert(Link {
                // Boxed: the futures of `idevice` are too large to nest on a stack.
                device: Box::pin(Device::connect(&target)).await?,
                target,
            }),
        };
        Ok(&mut link.device)
    }

    /// JPEG or PNG bytes at native size.
    pub async fn screenshot(&self) -> anyhow::Result<Vec<u8>> {
        let mut link = self.link.lock().await;
        let result = bounded(async { self.open(&mut link).await?.capture().await }).await;
        forget_on_error(&mut link, result)
    }

    pub async fn list_apps(&self) -> anyhow::Result<Vec<App>> {
        let mut link = self.link.lock().await;
        let result = bounded(async { self.open(&mut link).await?.apps().await }).await;
        Ok(forget_on_error(&mut link, result)?
            .into_iter()
            .map(|a| App {
                name: a.name,
                bundle_id: a.bundle_identifier,
            })
            .collect())
    }

    pub async fn launch_app(&self, bundle_id: &str) -> anyhow::Result<()> {
        let mut link = self.link.lock().await;
        let result = bounded(async { self.open(&mut link).await?.launch(bundle_id).await }).await;
        forget_on_error(&mut link, result)
    }

    pub async fn layout(&self) -> anyhow::Result<State> {
        let mut link = self.link.lock().await;
        let result = bounded(async {
            let mut springboard = self.open(&mut link).await?.springboard().await?;
            layout::from_plist(springboard.read().await?)
        })
        .await;
        forget_on_error(&mut link, result)
    }

    /// Writes once and waits until a new connection reads it back.
    async fn write_layout(&self, state: &State) -> anyhow::Result<()> {
        let mut link = self.link.lock().await;
        let result = bounded(async {
            let device = self.open(&mut link).await?;
            let mut writer = device.springboard().await?;
            writer.write(layout::to_plist(state)).await?;
            let confirmed = async {
                loop {
                    let mut reader = device.springboard().await?;
                    let now = layout::from_plist(reader.read().await?)?;
                    if arrangement(&now) == arrangement(state) {
                        return anyhow::Ok(());
                    }
                    sleep(Duration::from_millis(250)).await;
                }
            };
            tokio::time::timeout(LAYOUT_TIMEOUT, confirmed)
                .await
                .map_err(|_| anyhow!("the iPhone did not report the new layout"))?
        })
        .await;
        forget_on_error(&mut link, result)
    }

    /// Moves apps into a folder and redoes the icon gaps where it can.
    pub async fn move_to_folder(
        &self,
        folder: &str,
        apps: &[String],
        page: i64,
    ) -> anyhow::Result<String> {
        let state = self.layout().await?;
        // Fails here, before anything is touched.
        let new = layout::move_to_folder(&state, folder, apps, page)?;
        let gaps = restore::enabled();
        let (cells, skipped) = if gaps {
            self.read_cells(&state).await?
        } else {
            Default::default()
        };
        let (new, moves, lost) = crate::gaps::plan(&state, &new, &cells);

        // Writing replaces the whole home screen: keep the previous one.
        let backup = self.config_path.with_file_name("home-layout-backup.plist");
        let mut xml = Vec::new();
        layout::to_plist(&state).to_writer_xml(&mut xml)?;
        config::write_private(&backup, &xml)?;
        self.write_layout(&new)
            .await
            .with_context(|| format!("copia anterior en {}", backup.display()))?;

        let mut report = vec![format!("ok (copia anterior en {})", backup.display())];
        if let Err(error) = self.restore(&new, &moves).await {
            report.push(format!("huecos no restaurados: {error:#}"));
        }
        if !gaps {
            report.push("huecos no restaurados: deteccion sin validar en este iPhone".into());
        }
        if !skipped.is_empty() {
            report.push(format!(
                "paginas cuyos huecos no se pudieron leer: {skipped:?}"
            ));
        }
        if !lost.is_empty() {
            report.push(format!("iconos cuyo sitio quedo ocupado: {lost:?}"));
        }
        Ok(report.join("; "))
    }
}

async fn bounded<T>(action: impl Future<Output = anyhow::Result<T>>) -> anyhow::Result<T> {
    tokio::time::timeout(ACTION_TIMEOUT, action)
        .await
        .map_err(|_| anyhow!("the iPhone did not answer in {ACTION_TIMEOUT:?}"))?
}

/// Never retried: repeating a touch or a write could run it twice.
fn forget_on_error<T>(link: &mut Option<Link>, result: anyhow::Result<T>) -> anyhow::Result<T> {
    if result.is_err() {
        link.take();
    }
    result
}
