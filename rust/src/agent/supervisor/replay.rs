//! The same flow with a recording in place of the iPhone.

use std::future::pending;

use tokio::sync::watch;

use super::{Supervisor, follow_video, streaming, until};
use crate::{
    agent::devmode::Backend,
    device::{AccessUnit, lockdown::DeviceInfo},
    viewer::{session, side},
};

impl<B: Backend> Supervisor<B> {
    /// Serves a recording: everything but the iPhone.
    pub async fn replay(&self, units: &[AccessUnit], mut shutdown: watch::Receiver<bool>) {
        let device = DeviceInfo {
            name: "Grabación".into(),
            ..DeviceInfo::default()
        };
        while !*shutdown.borrow() {
            let kept = self.state.kept.clone();
            let mut viewer = self.front.open(&self.id, "replay", kept);
            let (stop, mut stopped) = watch::channel(false);
            let pictures = follow_video(&self.state, viewer.hub.video());
            self.state.set_typist(Some(viewer.sender.clone()));
            self.state.publish(streaming(&viewer, None, &device));
            let source = session::replay(
                units,
                viewer.hub.clone(),
                &mut viewer.commands,
                &mut stopped,
            );
            let interrupt = async {
                tokio::select! {
                    () = self.state.restart.notified() => {}
                    () = self.state.reconfigure.notified() => {}
                    _ = shutdown.wait_for(|down| *down) => {}
                }
            };
            tokio::select! {
                _ = until(source, interrupt, &stop) => {}
                () = pictures => {}
                () = side::run(None, &mut viewer.asks) => pending().await,
            }
            viewer.close();
            self.state.set_typist(None);
            self.state.set_video(false);
            if !*shutdown.borrow() {
                self.reconnecting().await;
            }
        }
    }
}
