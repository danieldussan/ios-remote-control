//! The pymobiledevice3 RemotePairing record: reused, and written in the same
//! format when pairing anew. Never logged.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, anyhow};
use ed25519_dalek::{SigningKey, VerifyingKey};
use idevice::{
    IdeviceService,
    remote_pairing::{RemotePairingClient, RemotePairingLockdownService, RpPairingFile},
};
use tokio::time::timeout;
use uuid::Uuid;

use super::lockdown::{self, Which};
use crate::config;

const VERIFY_TIMEOUT: Duration = Duration::from_secs(20);
/// USB pairing shows no prompt on the iPhone.
const PAIR_TIMEOUT: Duration = Duration::from_secs(60);

pub fn hostname() -> anyhow::Result<String> {
    gethostname::gethostname()
        .into_string()
        .ok()
        .context("cannot read the hostname")
}

fn default_identifier(hostname: &str) -> String {
    Uuid::new_v3(&Uuid::NAMESPACE_DNS, hostname.as_bytes())
        .to_string()
        .to_uppercase()
}

/// Same rule as pymobiledevice3. The identifier is signed during pair-verify, so
/// the case of the UUID matters (idevice itself would generate it in lowercase).
pub fn identifier(record: &plist::Dictionary, hostname: &str) -> String {
    record
        .get("host_identifier")
        .and_then(plist::Value::as_string)
        .map(str::to_owned)
        .unwrap_or_else(|| default_identifier(hostname))
}

// Built field by field: `RpPairingFile::from_bytes` logs the whole record.
pub fn from_record(record: &plist::Dictionary, hostname: &str) -> anyhow::Result<RpPairingFile> {
    let key = |name: &str| -> anyhow::Result<[u8; 32]> {
        record
            .get(name)
            .and_then(plist::Value::as_data)
            .and_then(|d| d.try_into().ok())
            .with_context(|| format!("pairing record: {name} is not 32 bytes"))
    };
    Ok(RpPairingFile {
        e_public_key: VerifyingKey::from_bytes(&key("public_key")?)
            .context("pairing record: invalid public_key")?,
        e_private_key: SigningKey::from_bytes(&key("private_key")?),
        identifier: identifier(record, hostname),
        alt_irk: None,
    })
}

fn record_in(home: &Path, udid: &str) -> PathBuf {
    home.join(".pymobiledevice3")
        .join(format!("remote_{udid}.plist"))
}

fn record_path(udid: &str) -> anyhow::Result<PathBuf> {
    let home = std::env::home_dir().context("no home folder")?;
    Ok(record_in(&home, udid))
}

/// Whether there is a record that the network mode can use. Not checked against the iPhone.
pub fn is_paired(udid: &str) -> bool {
    std::env::home_dir().is_some_and(|home| paired_in(&home, udid))
}

fn paired_in(home: &Path, udid: &str) -> bool {
    let record = plist::from_file::<_, plist::Dictionary>(record_in(home, udid));
    record.is_ok_and(|record| from_record(&record, "").is_ok())
}

fn read_record(udid: &str) -> Option<plist::Dictionary> {
    plist::from_file(record_path(udid).ok()?).ok()
}

/// Reads `~/.pymobiledevice3/remote_<udid>.plist`. Errors never carry the path
/// (it holds the UDID) or the content.
pub fn load(udid: &str, hostname: &str) -> anyhow::Result<RpPairingFile> {
    let record = read_record(udid)
        .context("cannot read the pymobiledevice3 pairing record of this device")?;
    from_record(&record, hostname)
}

/// What Python reads. Built field by field: idevice's own writer uses other names.
fn to_record(file: &RpPairingFile) -> plist::Dictionary {
    let data = |bytes: Vec<u8>| plist::Value::Data(bytes);
    let mut record = plist::Dictionary::new();
    record.insert("public_key".into(), data(file.public_key_bytes()));
    record.insert("private_key".into(), data(file.private_key_bytes()));
    record.insert("host_identifier".into(), file.identifier.clone().into());
    record.insert("remote_unlock_host_key".into(), "".into());
    if let Some(irk) = &file.alt_irk {
        record.insert("peer_alt_irk".into(), data(irk.clone()));
    }
    record
}

#[derive(Debug, PartialEq, Eq)]
pub enum Paired {
    AlreadyValid,
    New,
}

/// Pairs over USB for later use over the network. A record that still verifies
/// is left alone.
pub async fn pair_usb(udid: &str) -> anyhow::Result<Paired> {
    let hostname = hostname()?;
    let which = Which::Udid(udid.to_owned());
    let connect = async || {
        let provider = lockdown::provider(&which).await?;
        let service = RemotePairingLockdownService::connect(&provider)
            .await
            .map_err(|e| anyhow!("remote pairing service: {e}"))?;
        anyhow::Ok(
            service
                .into_client(&hostname)
                .map_err(|e| anyhow!("remote pairing service: {e}"))?,
        )
    };

    if let Ok(mut existing) = load(udid, &hostname) {
        let verified = timeout(VERIFY_TIMEOUT, async {
            let mut client = connect().await?;
            anyhow::Ok(verify(&mut client, &mut existing).await)
        })
        .await
        .context("pairing check: timed out")??;
        if verified {
            return Ok(Paired::AlreadyValid);
        }
    }

    // `pair` replaces the keys; only the identifier of this one is used.
    let placeholder = SigningKey::from_bytes(&[0; 32]);
    let mut file = RpPairingFile {
        e_public_key: placeholder.verifying_key(),
        e_private_key: placeholder,
        identifier: default_identifier(&hostname),
        alt_irk: None,
    };
    timeout(PAIR_TIMEOUT, async {
        let mut client = connect().await?;
        client
            .attempt_pair_verify()
            .await
            .map_err(|e| anyhow!("pairing handshake: {e}"))?;
        client
            .pair(&mut file, async || "000000".to_string())
            .await
            .map_err(|e| anyhow!("pairing: {e}"))
    })
    .await
    .context("pairing: timed out")??;

    let mut bytes = Vec::new();
    plist::to_writer_xml(&mut bytes, &to_record(&file))?;
    config::write_private(&record_path(udid)?, &bytes)
        .map_err(|_| anyhow!("cannot write the pairing record"))?;
    Ok(Paired::New)
}

async fn verify<S>(client: &mut RemotePairingClient<S>, file: &mut RpPairingFile) -> bool
where
    S: idevice::remote_pairing::RpPairingSocketProvider,
{
    client.attempt_pair_verify().await.is_ok() && client.validate_pairing(file).await.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifier_prefers_record_value() {
        let mut record = plist::Dictionary::new();
        record.insert("host_identifier".into(), "abc".into());
        assert_eq!(identifier(&record, "host"), "abc");
    }

    #[test]
    fn identifier_falls_back_to_uppercase_uuid3_of_hostname() {
        // python: str(uuid.uuid3(uuid.NAMESPACE_DNS, "python.org")).upper()
        assert_eq!(
            identifier(&plist::Dictionary::new(), "python.org"),
            "6FA459EA-EE8A-3CA4-894E-DB77E160355E"
        );
    }

    #[test]
    fn builds_pairing_file_from_generated_keys() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let public = key.verifying_key().to_bytes();
        let mut record = plist::Dictionary::new();
        record.insert("public_key".into(), plist::Value::Data(public.to_vec()));
        record.insert("private_key".into(), plist::Value::Data(vec![7; 32]));
        let file = from_record(&record, "python.org").unwrap();
        assert_eq!(file.public_key_bytes(), public);
        assert_eq!(file.private_key_bytes(), vec![7; 32]);
        assert!(file.alt_irk.is_none());
    }

    #[test]
    fn a_written_record_reads_back_with_the_names_python_uses() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let file = RpPairingFile {
            e_public_key: key.verifying_key(),
            e_private_key: key,
            identifier: default_identifier("python.org"),
            alt_irk: Some(vec![1; 16]),
        };
        let record = to_record(&file);
        let mut names: Vec<&str> = record.keys().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "host_identifier",
                "peer_alt_irk",
                "private_key",
                "public_key",
                "remote_unlock_host_key"
            ]
        );
        let read = from_record(&record, "other").unwrap();
        assert_eq!(read.identifier, file.identifier);
        assert_eq!(read.private_key_bytes(), file.private_key_bytes());
    }

    #[test]
    fn paired_means_a_record_that_can_be_used() {
        let home = std::env::temp_dir().join(format!("iosrc-pair-{}", Uuid::new_v4()));
        assert!(!paired_in(&home, "U"));
        let path = record_in(&home, "U");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not a record").unwrap();
        assert!(!paired_in(&home, "U"));
        let key = SigningKey::from_bytes(&[7; 32]);
        let file = RpPairingFile {
            e_public_key: key.verifying_key(),
            e_private_key: key,
            identifier: "id".into(),
            alt_irk: None,
        };
        plist::to_file_xml(&path, &to_record(&file)).unwrap();
        assert!(paired_in(&home, "U"));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn rejects_record_without_keys() {
        assert!(from_record(&plist::Dictionary::new(), "h").is_err());
    }
}
