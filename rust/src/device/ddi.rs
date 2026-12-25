//! The iOS 27 developer image (a Cryptex1 bundle), installed over `cryptexd`.
//! The cache folder is the one pymobiledevice3 uses, so both agents share it.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, anyhow};
use idevice::cryptexd::{Cryptex1Assets, install_ddi, installed_ddi};
use tokio::{sync::Mutex, time::timeout};

use super::{Device, Target};

const FILES: [&str; 5] = [
    "BuildManifest.plist",
    "Image.dmg",
    "Image.dmg.trustcache",
    "Image.dmg.cryptex_info",
    "Image.dmg.root_hash",
];
const SOURCE: &str = "https://raw.githubusercontent.com/doronz88/DeveloperDiskImage/main/PersonalizedImages/Xcode_iOS_DDI_Cryptex";
/// Far above the 17 MB of the image: only stops a runaway answer.
const SIZE_LIMIT: u64 = 200 * 1024 * 1024;
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
/// Includes Apple signing the ticket and sending the image.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(180);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);

fn cache() -> anyhow::Result<PathBuf> {
    let home = std::env::home_dir().context("no home folder")?;
    Ok(home.join(".pymobiledevice3/Xcode_iOS_DDI_Cryptex"))
}

fn complete(dir: &Path) -> bool {
    FILES.iter().all(|name| dir.join(name).is_file())
}

/// Fills a folder next to `dir` and renames it, so the cache is never half written.
fn download_into(
    dir: &Path,
    fetch: impl Fn(&str) -> anyhow::Result<Vec<u8>>,
) -> anyhow::Result<()> {
    let parent = dir.parent().context("no cache folder")?;
    let temporary = parent.join(format!(".ddi-{}", std::process::id()));
    let filled = (|| {
        std::fs::create_dir_all(&temporary)?;
        for name in FILES {
            std::fs::write(temporary.join(name), fetch(name)?)?;
        }
        if dir.exists() {
            std::fs::remove_dir_all(dir)?;
        }
        std::fs::rename(&temporary, dir)?;
        anyhow::Ok(())
    })();
    let _ = std::fs::remove_dir_all(&temporary);
    filled.context("developer image download")
}

fn fetch(name: &str) -> anyhow::Result<Vec<u8>> {
    let http: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
        .build()
        .into();
    Ok(http
        .get(format!("{SOURCE}/{name}"))
        .call()?
        .body_mut()
        .with_config()
        .limit(SIZE_LIMIT)
        .read_to_vec()?)
}

async fn download(dir: PathBuf) -> anyhow::Result<()> {
    tokio::task::spawn_blocking(move || download_into(&dir, fetch)).await?
}

async fn install(device: &mut Device, dir: &Path) -> anyhow::Result<()> {
    let assets = Cryptex1Assets::load(dir)
        .await
        .map_err(|e| anyhow!("developer image: {e}"))?;
    let tunnel = &mut device.tunnel;
    timeout(
        INSTALL_TIMEOUT,
        Box::pin(install_ddi(
            &mut tunnel.adapter,
            &mut tunnel.handshake,
            &assets,
        )),
    )
    .await
    .context("developer image install: timed out")?
    .map_err(|e| anyhow!("developer image install: {e}"))?;
    Ok(())
}

/// Installs the image if the iPhone does not have it, and then reconnects: the
/// service list read before the install is stale. `log` gets one line per step.
pub async fn ensure(
    device: &mut Device,
    target: &Target,
    log: &dyn Fn(&str),
) -> anyhow::Result<()> {
    let tunnel = &mut device.tunnel;
    let installed = timeout(
        CHECK_TIMEOUT,
        Box::pin(installed_ddi(&mut tunnel.adapter, &mut tunnel.handshake)),
    )
    .await
    .context("developer image check: timed out")?
    .map_err(|e| anyhow!("developer image check: {e}"))?;
    if installed.is_some() {
        return Ok(());
    }
    // ponytail: installs one at a time. The download folder is named by pid, and a
    // re-download deletes the cache another iPhone may be reading.
    static INSTALLING: Mutex<()> = Mutex::const_new(());
    let _one_at_a_time = INSTALLING.lock().await;

    let dir = cache()?;
    let cached = complete(&dir);
    if !cached {
        log("downloading the developer image");
        download(dir.clone()).await?;
    }
    log("installing the developer image");
    if let Err(error) = install(device, &dir).await {
        if !cached {
            return Err(error);
        }
        // The cached copy may be for an older iOS.
        log(&format!("{error:#}; downloading the image again"));
        download(dir.clone()).await?;
        install(device, &dir).await?;
    }
    let meter = device.meter().clone();
    *device = Device::connect(target, &meter).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_download_leaves_the_cache_untouched() {
        let root = std::env::temp_dir().join(format!("iosrc-ddi-{}", std::process::id()));
        let dir = root.join("cache");
        let half = |name: &str| match name {
            "Image.dmg" => Err(anyhow!("cut")),
            _ => Ok(b"x".to_vec()),
        };
        assert!(download_into(&dir, half).is_err());
        assert!(!dir.exists());

        download_into(&dir, |_| Ok(b"new".to_vec())).unwrap();
        assert!(complete(&dir));
        assert!(download_into(&dir, half).is_err());
        assert!(complete(&dir));
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }
}
