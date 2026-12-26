//! Actions on the iPhone over a tunnel kept open between calls.

mod app;
mod input;
mod restore;
mod secret;

use std::{collections::HashMap, path::PathBuf, time::Duration};

use anyhow::{Context, anyhow, bail};
use tokio::{sync::Mutex, time::sleep};

use crate::{
    config::{self, Config, Entry, Mode},
    device::{
        Device, Target,
        arrival::{arriving, reason},
        lockdown,
    },
    layout::{self, State},
    stats::{Meter, Reason},
    viewer_client::Viewer,
};

pub type Point = (u16, u16);

/// How long a written layout may take to be readable.
const LAYOUT_TIMEOUT: Duration = Duration::from_secs(5);
/// idevice calls have no timeout of their own: a dead link must not hang a tool.
const ACTION_TIMEOUT: Duration = Duration::from_secs(60);
const STALLED: &str = "el iPhone dejó de enviar la captura: la red está muy lenta. \
                       Espera un momento y vuelve a intentarlo";

struct Link {
    target: Target,
    device: Device,
}

/// One registered iPhone.
pub struct Phone {
    id: String,
    config_path: PathBuf,
    agent_url: String,
    link: Mutex<Option<Link>>,
    /// Two gestures at once would mix.
    gesture: Mutex<()>,
    /// App names of the last `list_apps`, by bundle id.
    names: std::sync::Mutex<HashMap<String, String>>,
}

#[derive(serde::Serialize)]
pub struct App {
    pub name: String,
    pub bundle_id: String,
}

/// How to reach this entry's iPhone, never another entry's.
async fn target(config: &Config, entry: &Entry) -> anyhow::Result<Target> {
    let others: Vec<&String> = config
        .devices
        .iter()
        .filter(|d| d.id != entry.id)
        .filter_map(|d| d.udid.as_ref())
        .collect();
    let cabled = async || {
        let attached = lockdown::attached().await;
        attached.into_iter().find(|udid| match &entry.udid {
            Some(own) => own == udid,
            None => !others.contains(&udid),
        })
    };
    let network = match entry.mode {
        Mode::Usb => false,
        Mode::Network => true,
        Mode::Auto => cabled().await.is_none(),
    };
    if !network {
        let udid = match &entry.udid {
            Some(udid) => Some(udid.clone()),
            // Alone, an unassigned entry takes whatever is on the cable.
            None if others.is_empty() => None,
            None => Some(cabled().await.context("no iPhone on USB")?),
        };
        return Ok(Target::Usb { udid });
    }
    match (&entry.host, &entry.udid) {
        (Some(host), Some(udid)) => Ok(Target::Network {
            host: host.clone(),
            port: entry.port,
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
    pub fn new(config_path: PathBuf, agent_url: impl Into<String>, id: impl Into<String>) -> Phone {
        Phone {
            id: id.into(),
            config_path,
            agent_url: agent_url.into(),
            link: Mutex::new(None),
            gesture: Mutex::new(()),
            names: Default::default(),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// What people call it: its name, or its id while it has none.
    pub fn label(&self) -> String {
        let config = Config::load(&self.config_path);
        let entry = config.devices.into_iter().find(|d| d.id == self.id);
        entry
            .and_then(|d| d.name)
            .unwrap_or_else(|| self.id.clone())
    }

    /// Drops the tunnel, after whatever is using it has finished.
    pub async fn close(&self) {
        self.link.lock().await.take();
    }

    /// The tunnel for the current config, reused while the route stays the same.
    async fn open<'a>(&self, link: &'a mut Option<Link>) -> anyhow::Result<&'a mut Device> {
        let config = Config::read(&self.config_path)?;
        let entry = config.devices.iter().find(|d| d.id == self.id);
        let entry = entry.context("ese iPhone ya no está registrado")?;
        let target = target(&config, entry).await?;
        if link.as_ref().is_some_and(|l| l.target != target) {
            link.take(); // The cable or the mode changed.
        }
        let link = match link {
            Some(link) => link,
            None => link.insert(Link {
                // Boxed: the futures of `idevice` are too large to nest on a stack.
                device: Box::pin(Device::connect(&target, &Meter::default())).await?,
                target,
            }),
        };
        Ok(&mut link.device)
    }

    /// JPEG or PNG bytes at native size. `full`: never one the app makes from the video.
    pub async fn screenshot(&self, full: bool) -> anyhow::Result<Vec<u8>> {
        let taken = match self.app_still(full).await {
            Ok(Some(image)) => return Ok(image),
            // The one retry, over a connection of its own.
            Ok(None) => self.own_capture().await,
            Err(error) => Err(error),
        };
        taken.map_err(|error| match reason(&error) {
            Reason::Stalled => anyhow!(STALLED),
            _ => error,
        })
    }

    /// Through the app's connection when it is streaming: one tunnel less on the link.
    async fn app_still(&self, full: bool) -> anyhow::Result<Option<Vec<u8>>> {
        let key_path = self.config_path.with_file_name("access.key");
        let alone = Config::load(&self.config_path).devices.len() == 1;
        match Viewer::find(&self.agent_url, &key_path, &self.id, alone).await {
            Some(viewer) => viewer.still(full).await,
            None => Ok(None),
        }
    }

    async fn own_capture(&self) -> anyhow::Result<Vec<u8>> {
        let mut link = self.link.lock().await;
        let result = async {
            let device = bounded(self.open(&mut link)).await?;
            let meter = device.meter().clone();
            arriving(|| meter.received(), device.capture()).await
        }
        .await;
        forget_on_error(&mut link, result)
    }

    pub async fn list_apps(&self) -> anyhow::Result<Vec<App>> {
        let mut link = self.link.lock().await;
        let result = bounded(async { self.open(&mut link).await?.apps().await }).await;
        let apps = forget_on_error(&mut link, result)?;
        if let Ok(mut names) = self.names.lock() {
            let listed = apps.iter();
            *names = listed
                .map(|a| (a.bundle_identifier.clone(), a.name.clone()))
                .collect();
        }
        Ok(apps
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
                .map_err(|_| anyhow!("the device did not report the new layout"))?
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
        let name = format!("home-layout-backup-{}.plist", self.id);
        let backup = self.config_path.with_file_name(name);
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
            report.push("huecos no restaurados: deteccion sin validar en este dispositivo".into());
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
        .map_err(|_| anyhow!("the device did not answer in {ACTION_TIMEOUT:?}"))?
}

/// Never retried: repeating a touch or a write could run it twice.
fn forget_on_error<T>(link: &mut Option<Link>, result: anyhow::Result<T>) -> anyhow::Result<T> {
    if result.is_err() {
        link.take();
    }
    result
}
