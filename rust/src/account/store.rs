//! `account.json`, shared by every process of the agent.

use std::{fs::File, io, path::Path};

use anyhow::Context;
use serde::{Deserialize, Serialize};

use crate::config::write_private;

/// The last clear refusal, kept so that it survives a restart.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Refusal {
    Inactive,
    Suspended,
}

/// No `Debug`: it holds the tokens.
#[derive(Clone, Serialize, Deserialize)]
pub struct Tokens {
    pub client_id: String,
    pub access_token: String,
    pub refresh_token: String,
    pub access_expires: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    #[serde(flatten)]
    pub tokens: Option<Tokens>,
    pub lease: Option<String>,
    pub refusal: Option<Refusal>,
    pub contact_url: Option<String>,
}

impl Data {
    pub fn sign_out(&mut self) {
        *self = Data {
            contact_url: self.contact_url.take(),
            ..Data::default()
        };
    }
}

/// No file, or one that makes no sense, means signed out. A failed read says
/// nothing (Windows can refuse one for a moment), so it is an error.
pub fn load(path: &Path) -> io::Result<Data> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Data::default()),
        Err(error) => Err(error),
    }
}

pub fn save(path: &Path, data: &Data) -> anyhow::Result<()> {
    write_private(path, &serde_json::to_vec(data)?)
}

/// Held until dropped. A file of its own, because `account.json` is replaced by rename.
pub fn lock(path: &Path) -> anyhow::Result<File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).context("cannot create the settings folder")?;
    }
    // `read`: Windows refuses to lock a file opened only for appending.
    let file = File::options()
        .create(true)
        .read(true)
        .append(true)
        .open(path.with_extension("lock"))
        .context("cannot open the account lock")?;
    file.lock().context("cannot lock the account")?;
    Ok(file)
}
