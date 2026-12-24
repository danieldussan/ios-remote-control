//! The signed offline proof that the account may be used.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;

const DOMAIN: &str = "ares-connect-lease-v1\n";
/// How far behind the local clock may be.
const SKEW: u64 = 3600;

#[derive(Debug, Deserialize)]
pub struct Lease {
    v: u32,
    pub iat: u64,
    pub exp: u64,
}

fn key(text: &str) -> Option<VerifyingKey> {
    VerifyingKey::from_bytes(&B64.decode(text).ok()?.try_into().ok()?).ok()
}

/// Nothing in the payload is read before the signature holds.
pub fn verify(lease: &str, keys: &[String], now: u64) -> Option<Lease> {
    let (payload, signature) = lease.split_once('.')?;
    let signature = Signature::from_slice(&B64.decode(signature).ok()?).ok()?;
    let message = format!("{DOMAIN}{payload}");
    keys.iter()
        .filter_map(|text| key(text))
        .find(|key| key.verify_strict(message.as_bytes(), &signature).is_ok())?;
    let lease: Lease = serde_json::from_slice(&B64.decode(payload).ok()?).ok()?;
    (lease.v == 1 && lease.iat.saturating_sub(SKEW) <= now && now < lease.exp).then_some(lease)
}
