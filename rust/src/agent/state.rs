//! What the panel sees, and what it can ask the supervisor for.

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use serde::Serialize;
use tokio::sync::{Notify, watch};

use super::gate;
use crate::{
    account::{self, Status},
    device::lockdown::DeviceInfo,
};

const LOG_LINES: usize = 200;

#[derive(Debug, Clone, Serialize)]
pub struct Device {
    pub name: String,
    pub model: String,
    pub ios: String,
    pub udid: String,
}

impl From<&DeviceInfo> for Device {
    fn from(info: &DeviceInfo) -> Device {
        Device {
            name: info.name.clone(),
            model: info.model.clone(),
            ios: info.ios.clone(),
            udid: info.udid.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Snapshot {
    pub stage: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<Device>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewer_port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewer_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewer_url: Option<String>,
    /// Filled in by `Shared`, never by who publishes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<Status>,
}

impl Snapshot {
    pub fn stage(stage: &'static str) -> Snapshot {
        Snapshot {
            stage,
            ..Snapshot::default()
        }
    }
}

pub struct Shared {
    snapshot: watch::Sender<Snapshot>,
    account: watch::Sender<Status>,
    logs: Mutex<VecDeque<String>>,
    /// Kept until the wizard is ready for it.
    pub activate: Notify,
    /// Only heard while there is a stream to restart.
    pub restart: Notify,
    pub reconfigure: Notify,
}

impl Default for Shared {
    fn default() -> Shared {
        Shared::new()
    }
}

impl Shared {
    pub fn new() -> Shared {
        let account = Status {
            state: account::State::Checking,
            contact_url: None,
        };
        let starting = Snapshot {
            account: Some(account.clone()),
            ..Snapshot::stage("starting")
        };
        Shared {
            snapshot: watch::channel(starting).0,
            account: watch::Sender::new(account),
            logs: Mutex::default(),
            activate: Notify::new(),
            restart: Notify::new(),
            reconfigure: Notify::new(),
        }
    }

    pub fn publish(&self, snapshot: Snapshot) {
        self.compose(|current| *current = snapshot);
    }

    pub fn set_account(&self, status: Status) {
        let status = gate::public(status);
        let changed = self.account.send_if_modified(|current| {
            let changed = *current != status;
            *current = status;
            changed
        });
        if changed {
            self.compose(|_| {});
        }
    }

    /// The only place where the account is put into a snapshot.
    fn compose(&self, change: impl FnOnce(&mut Snapshot)) {
        self.snapshot.send_modify(|snapshot| {
            change(snapshot);
            snapshot.account = Some(self.account.borrow().clone());
        });
    }

    pub fn account(&self) -> Status {
        self.account.borrow().clone()
    }

    pub fn watch_account(&self) -> watch::Receiver<Status> {
        self.account.subscribe()
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<Snapshot> {
        self.snapshot.subscribe()
    }

    /// Never give this a key, a UDID or typed text.
    pub fn log(&self, line: &str) {
        eprintln!("{line}");
        let mut logs = self.logs.lock().unwrap_or_else(PoisonError::into_inner);
        if logs.len() == LOG_LINES {
            logs.pop_front();
        }
        logs.push_back(line.to_string());
    }

    pub fn logs(&self) -> Vec<String> {
        let logs = self.logs.lock().unwrap_or_else(PoisonError::into_inner);
        logs.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_lines_are_kept_and_absent_fields_are_omitted() {
        let shared = Shared::new();
        for line in 0..LOG_LINES + 5 {
            shared.log(&line.to_string());
        }
        assert_eq!(shared.logs().len(), LOG_LINES);
        assert_eq!(shared.logs()[0], "5");
        assert_eq!(
            serde_json::to_string(&shared.snapshot()).unwrap(),
            r#"{"stage":"starting","account":{"state":"checking"}}"#
        );
    }

    #[test]
    fn every_snapshot_carries_the_account_and_a_change_of_it_alone_is_sent() {
        let shared = Shared::new();
        let mut snapshots = shared.subscribe();
        let inactive = |url: &str| Status {
            state: account::State::Inactive,
            contact_url: Some(url.into()),
        };
        shared.set_account(inactive("http://example.test"));
        assert!(snapshots.has_changed().unwrap());
        assert_eq!(snapshots.borrow_and_update().stage, "starting");

        shared.publish(Snapshot::stage("account"));
        let account = shared.snapshot().account.unwrap();
        assert_eq!(account.state, account::State::Inactive);
        assert_eq!(account.contact_url, None, "not https");

        shared.set_account(inactive("https://example.test"));
        let account = shared.snapshot().account.unwrap();
        assert_eq!(account.contact_url.as_deref(), Some("https://example.test"));
        snapshots.borrow_and_update();
        shared.set_account(inactive("https://example.test"));
        assert!(!snapshots.has_changed().unwrap(), "same status, no message");
    }
}
