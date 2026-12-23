//! Reuses the pymobiledevice3 RemotePairing record. Read only, never logged.

use anyhow::Context;
use ed25519_dalek::{SigningKey, VerifyingKey};
use idevice::remote_pairing::RpPairingFile;
use uuid::Uuid;

/// Same rule as pymobiledevice3. The identifier is signed during pair-verify, so
/// the case of the UUID matters (idevice itself would generate it in lowercase).
pub fn identifier(record: &plist::Dictionary, hostname: &str) -> String {
    record
        .get("host_identifier")
        .and_then(plist::Value::as_string)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            Uuid::new_v3(&Uuid::NAMESPACE_DNS, hostname.as_bytes())
                .to_string()
                .to_uppercase()
        })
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

/// Reads `~/.pymobiledevice3/remote_<udid>.plist`. Errors never carry the path
/// (it holds the UDID) or the content.
pub fn load(udid: &str, hostname: &str) -> anyhow::Result<RpPairingFile> {
    let home = std::env::var_os("HOME").context("HOME is not set")?;
    let path = std::path::PathBuf::from(home)
        .join(".pymobiledevice3")
        .join(format!("remote_{udid}.plist"));
    let record: plist::Dictionary = plist::from_file(path)
        .ok()
        .context("cannot read the pymobiledevice3 pairing record of this device")?;
    from_record(&record, hostname)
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
    fn rejects_record_without_keys() {
        assert!(from_record(&plist::Dictionary::new(), "h").is_err());
    }
}
