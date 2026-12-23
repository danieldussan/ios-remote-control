//! What the panel sees, and what it can ask the supervisor for.

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use serde::Serialize;
use tokio::sync::{Notify, watch};

use crate::device::lockdown::DeviceInfo;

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
        Shared {
            snapshot: watch::channel(Snapshot::stage("starting")).0,
            logs: Mutex::default(),
            activate: Notify::new(),
            restart: Notify::new(),
            reconfigure: Notify::new(),
        }
    }

    pub fn publish(&self, snapshot: Snapshot) {
        self.snapshot.send_replace(snapshot);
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
            r#"{"stage":"starting"}"#
        );
    }
}
