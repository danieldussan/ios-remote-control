//! Secrets in the system key store. Only their names are written to a file.

use std::{
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

use keyring_core::{Entry, Error, api::CredentialStoreApi};

use crate::{config, secret::Secret};

const SERVICE: &str = "app.aresbot.connect";
/// `-` is in no secret name, so this is none even where case is ignored (Windows).
const BYPASS: &str = "bypass-mode";
const NAME_LIMIT: usize = 64;
pub const VALUE_LIMIT: usize = 1024;

/// No payload on purpose: a key store error may hold the value.
#[derive(Debug)]
pub struct Unusable;

pub trait KeyStore: Send + Sync {
    fn set(&self, name: &str, value: &Secret) -> Result<(), Unusable>;
    fn get(&self, name: &str) -> Result<Option<Secret>, Unusable>;
    /// Absent is `Ok`.
    fn delete(&self, name: &str) -> Result<(), Unusable>;
}

/// The key store of the system, opened on each call: it may start later than us.
pub struct SystemStore {
    service: &'static str,
}

impl SystemStore {
    fn new(service: &'static str) -> SystemStore {
        SystemStore { service }
    }

    fn entry(&self, name: &str) -> keyring_core::Result<Entry> {
        #[cfg(target_os = "linux")]
        let (store, modifiers) = (zbus_secret_service_keyring_store::Store::new()?, None);
        #[cfg(target_os = "macos")]
        let (store, modifiers) = (apple_native_keyring_store::keychain::Store::new()?, None);
        // The default, `Enterprise`, may roam to other computers of a domain.
        #[cfg(windows)]
        let (store, modifiers) = (
            windows_native_keyring_store::Store::new()?,
            Some(std::collections::HashMap::from([("persistence", "Local")])),
        );
        store.build(self.service, name, modifiers.as_ref())
    }
}

impl Default for SystemStore {
    fn default() -> SystemStore {
        SystemStore::new(SERVICE)
    }
}

impl KeyStore for SystemStore {
    fn set(&self, name: &str, value: &Secret) -> Result<(), Unusable> {
        self.entry(name)
            .and_then(|entry| entry.set_secret(value.expose().as_bytes()))
            .map_err(|_| Unusable)
    }

    fn get(&self, name: &str) -> Result<Option<Secret>, Unusable> {
        match self.entry(name).and_then(|entry| entry.get_secret()) {
            Ok(bytes) => String::from_utf8(bytes)
                .map(|value| Some(Secret::new(value)))
                .map_err(|_| Unusable),
            Err(Error::NoEntry) => Ok(None),
            Err(_) => Err(Unusable),
        }
    }

    fn delete(&self, name: &str) -> Result<(), Unusable> {
        match self.entry(name).and_then(|entry| entry.delete_credential()) {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(_) => Err(Unusable),
        }
    }
}

/// Like `BYPASS`, no secret name: it can be neither listed nor typed as one.
fn pin_name(id: &str) -> String {
    format!("unlock-{id}")
}

/// `^[A-Z][A-Z0-9_]{0,63}$`
pub fn valid_name(name: &str) -> bool {
    name.len() <= NAME_LIMIT
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// Every call may block and may show a system prompt: never call one on the async runtime.
/// Only `names` reads a file alone.
pub struct Vault {
    store: Box<dyn KeyStore>,
    names: PathBuf,
    writes: Mutex<()>,
}

impl Vault {
    pub fn new(store: Box<dyn KeyStore>, names: PathBuf) -> Vault {
        Vault {
            store,
            names,
            writes: Mutex::new(()),
        }
    }

    /// Sorted.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read(&self.names)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        names.retain(|name| valid_name(name));
        names.sort();
        names.dedup();
        names
    }

    fn keep_names(&self, names: &[String]) -> Result<(), Unusable> {
        let json = serde_json::to_vec(names).map_err(|_| Unusable)?;
        config::write_private(&self.names, &json).map_err(|_| Unusable)
    }

    pub fn save(&self, name: &str, value: Secret) -> Result<(), Unusable> {
        let _turn = self.writes.lock().unwrap_or_else(PoisonError::into_inner);
        self.keep(name, &value)?;
        let mut names = self.names();
        if !names.iter().any(|known| known == name) {
            names.push(name.to_string());
            names.sort();
        }
        self.keep_names(&names)
    }

    fn keep(&self, name: &str, value: &Secret) -> Result<(), Unusable> {
        self.store.set(name, value)?;
        // Some stores accept a write and keep nothing.
        match self.store.get(name) {
            Ok(Some(read)) if read.expose() == value.expose() => Ok(()),
            _ => {
                let _ = self.store.delete(name);
                Err(Unusable)
            }
        }
    }

    /// The unlock PIN of one iPhone.
    pub fn keep_pin(&self, id: &str, pin: &Secret) -> Result<(), Unusable> {
        self.keep(&pin_name(id), pin)
    }

    pub fn pin(&self, id: &str) -> Result<Option<Secret>, Unusable> {
        self.store.get(&pin_name(id))
    }

    pub fn forget_pin(&self, id: &str) -> Result<(), Unusable> {
        self.store.delete(&pin_name(id))
    }

    pub fn remove(&self, name: &str) -> Result<(), Unusable> {
        let _turn = self.writes.lock().unwrap_or_else(PoisonError::into_inner);
        self.store.delete(name)?;
        let mut names = self.names();
        names.retain(|known| known != name);
        self.keep_names(&names)
    }

    pub fn get(&self, name: &str) -> Result<Option<Secret>, Unusable> {
        self.store.get(name)
    }

    /// Whether the owner left "type without asking" on.
    pub fn bypass(&self) -> Result<bool, Unusable> {
        Ok(self.store.get(BYPASS)?.is_some())
    }

    pub fn keep_bypass(&self, on: bool) -> Result<(), Unusable> {
        if on {
            self.store.set(BYPASS, &Secret::new("on".into()))
        } else {
            self.store.delete(BYPASS)
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        collections::HashMap,
        path::PathBuf,
        sync::{Arc, Mutex},
    };

    use super::*;

    /// Values survive the vault, so a test can look at what reached the store.
    #[derive(Clone, Default)]
    struct Memory {
        values: Arc<Mutex<HashMap<String, String>>>,
        /// Accepts a write and keeps nothing.
        forgets: bool,
        broken: bool,
        /// Ignores case in names, as Windows does.
        folds_case: bool,
    }

    impl Memory {
        fn key(&self, name: &str) -> String {
            if self.folds_case {
                name.to_ascii_lowercase()
            } else {
                name.into()
            }
        }
    }

    impl KeyStore for Memory {
        fn set(&self, name: &str, value: &Secret) -> Result<(), Unusable> {
            if self.broken {
                return Err(Unusable);
            }
            if !self.forgets {
                let value = value.expose().to_string();
                self.values.lock().unwrap().insert(self.key(name), value);
            }
            Ok(())
        }
        fn get(&self, name: &str) -> Result<Option<Secret>, Unusable> {
            if self.broken {
                return Err(Unusable);
            }
            let value = self.values.lock().unwrap().get(&self.key(name)).cloned();
            Ok(value.map(Secret::new))
        }
        fn delete(&self, name: &str) -> Result<(), Unusable> {
            if self.broken {
                return Err(Unusable);
            }
            self.values.lock().unwrap().remove(&self.key(name));
            Ok(())
        }
    }

    pub(crate) fn memory(names: PathBuf) -> Vault {
        Vault::new(Box::new(Memory::default()), names)
    }

    /// Every call fails, as a locked keyring does.
    pub(crate) fn locked(names: PathBuf) -> Vault {
        let store = Memory {
            broken: true,
            ..Memory::default()
        };
        Vault::new(Box::new(store), names)
    }

    fn folder() -> PathBuf {
        std::env::temp_dir().join(format!("iosrc-vault-{}", uuid::Uuid::new_v4()))
    }

    fn vault(store: &Memory, dir: &std::path::Path) -> Vault {
        Vault::new(Box::new(store.clone()), dir.join("secret-names.json"))
    }

    fn value(vault: &Vault, name: &str) -> Option<String> {
        vault.get(name).unwrap().map(|s| s.expose().to_string())
    }

    #[test]
    fn save_replace_and_delete() {
        let (store, dir) = (Memory::default(), folder());
        let vault = vault(&store, &dir);
        vault
            .save("B_KEY", Secret::new("first-value".into()))
            .unwrap();
        vault
            .save("A_KEY", Secret::new("other-value".into()))
            .unwrap();
        vault
            .save("B_KEY", Secret::new("second-value".into()))
            .unwrap();
        assert_eq!(vault.names(), ["A_KEY", "B_KEY"]);
        assert_eq!(value(&vault, "B_KEY").as_deref(), Some("second-value"));
        let file = std::fs::read_to_string(dir.join("secret-names.json")).unwrap();
        assert!(!file.contains("value"), "{file}");
        vault.remove("B_KEY").unwrap();
        vault.remove("B_KEY").unwrap();
        assert_eq!(vault.names(), ["A_KEY"]);
        assert_eq!(value(&vault, "B_KEY"), None);
    }

    #[test]
    fn a_store_that_loses_or_refuses_writes_adds_no_name() {
        for store in [
            Memory {
                forgets: true,
                ..Memory::default()
            },
            Memory {
                broken: true,
                ..Memory::default()
            },
        ] {
            let dir = folder();
            let vault = vault(&store, &dir);
            assert!(vault.save("A", Secret::new("x".into())).is_err());
            assert!(vault.names().is_empty());
        }
    }

    #[test]
    fn the_bypass_is_kept_in_the_store_and_is_no_secret_name() {
        let (store, dir) = (Memory::default(), folder());
        let vault = vault(&store, &dir);
        assert!(!vault.bypass().unwrap());
        vault.keep_bypass(true).unwrap();
        assert!(self::vault(&store, &dir).bypass().unwrap());
        assert!(vault.names().is_empty() && !valid_name(BYPASS));
        vault.keep_bypass(false).unwrap();
        assert!(!vault.bypass().unwrap());
    }

    #[test]
    fn no_secret_is_the_bypass_in_a_store_that_ignores_case() {
        let store = Memory {
            folds_case: true,
            ..Memory::default()
        };
        let dir = folder();
        let vault = vault(&store, &dir);
        vault.save("BYPASS", Secret::new("x".into())).unwrap();
        assert!(!vault.bypass().unwrap());
        vault.keep_bypass(true).unwrap();
        vault.remove("BYPASS").unwrap();
        assert!(vault.bypass().unwrap());
        vault.save("BYPASS", Secret::new("x".into())).unwrap();
        vault.keep_bypass(false).unwrap();
        assert_eq!(value(&vault, "BYPASS").as_deref(), Some("x"));
    }

    #[test]
    fn only_capitals_digits_and_underscores_are_names() {
        for name in ["A", "PIN_2", &"A".repeat(64)] {
            assert!(valid_name(name), "{name}");
        }
        for name in ["", "a", "2A", "_A", "A-B", "A B", "Ñ", &"A".repeat(65)] {
            assert!(!valid_name(name), "{name}");
        }
        let dir = folder();
        config::write_private(&dir.join("secret-names.json"), br#"["bad name","OK"]"#).unwrap();
        assert_eq!(vault(&Memory::default(), &dir).names(), ["OK"]);
    }

    /// Only by hand: it may open a system prompt.
    #[test]
    #[ignore]
    fn real_key_store() {
        let store = SystemStore::new("app.aresbot.connect.test");
        let name = "SELF_TEST";
        let ok = |result: Result<(), Unusable>| assert!(result.is_ok());
        ok(store.set(name, &Secret::new("test-value".into())));
        let read = store
            .get(name)
            .map(|s| s.map(|s| s.expose() == "test-value"));
        ok(store.delete(name));
        assert!(matches!(read, Ok(Some(true))));
        assert!(matches!(store.get(name), Ok(None)));
        ok(store.delete(name));
    }
}
