//! The same flow with a recording in place of the iPhone.

use std::{cell::Cell, io::Cursor, time::Duration};

use image::{ImageFormat, Rgb, RgbImage};
use tokio::{
    sync::{mpsc, watch},
    time::sleep,
};

use super::{Supervisor, follow_video, streaming, until};
use crate::{
    activity::{Actor, Kind, Link},
    agent::{devmode::Backend, state::Vitals},
    device::{AccessUnit, lockdown::DeviceInfo},
    stats::Stats,
    turn::now_ms,
    viewer::{
        light,
        session::{self, Hub},
        side::{self, Ask},
    },
};

/// By position, so that several fake iPhones look apart.
/// The third one is an iPad with a home button.
const MODELS: [&str; 3] = ["iPhone17,1", "iPhone17,1", "iPad12,1"];
const BATTERY: [u8; 10] = [80, 64, 41, 27, 93, 55, 12, 70, 33, 48];

fn picture(position: usize) -> Vec<u8> {
    let tint = (position * 70 % 256) as u8;
    let image = RgbImage::from_fn(390, 844, |x, y| {
        Rgb([tint, (x * 255 / 390) as u8, (y * 255 / 844) as u8])
    });
    let mut png = Cursor::new(Vec::new());
    // Writing into memory: it does not fail.
    let _ = image.write_to(&mut png, ImageFormat::Png);
    png.into_inner()
}

/// What the fake link takes to answer.
const LATENCY: Duration = Duration::from_millis(18);

/// As often as the vitals of an iPhone are read. Never returns.
async fn pings(stats: &Stats) {
    loop {
        stats.latency(LATENCY, now_ms());
        sleep(Duration::from_secs(15)).await;
    }
}

/// What an iPhone would answer. Never returns while the viewer is up.
async fn answer(
    asks: &mut mpsc::Receiver<Ask>,
    position: usize,
    hub: &Hub,
    vitals: impl Fn() -> Vitals,
) {
    let mut paused = None;
    let pictures = async |ask| {
        let fake = async |_png| Ok(picture(position));
        if let Err(error) = light::answer(hub, ask, &mut paused, fake).await {
            eprintln!("request failed: {error:#}");
        }
    };
    let others = async |mut asks: mpsc::Receiver<Ask>| {
        while let Some(ask) = asks.recv().await {
            match ask {
                Ask::Vitals(reply) => drop(reply.send(vitals())),
                Ask::Locked(reply) => drop(reply.send(vitals().locked == Some(true))),
                // Dropped: there is no iPhone to ask.
                _ => {}
            }
        }
    };
    side::lanes(asks, pictures, others).await;
    std::future::pending().await
}

impl<B: Backend> Supervisor<B> {
    /// Serves a recording: everything but the iPhone.
    pub async fn replay(&self, units: &[AccessUnit], mut shutdown: watch::Receiver<bool>) {
        let device = DeviceInfo {
            name: "Grabación".into(),
            ..DeviceInfo::default()
        };
        let entries = self.registry.list();
        let position = entries.iter().position(|e| e.id == self.id).unwrap_or(0);
        let locked = Cell::new(false);
        let by = Actor::Ai;
        // Something for the panel to show.
        self.state.record(Kind::Connected { link: Link::Replay });
        self.state.record(Kind::AppOpened {
            by,
            app: "Ajustes".into(),
        });
        self.state.record(Kind::Used { by });
        let vitals = || Vitals {
            model: Some(MODELS[position % MODELS.len()].into()),
            ios: Some("27.0".into()),
            battery: Some(BATTERY[position % BATTERY.len()]),
            charging: Some(position == 0),
            locked: Some(locked.get()),
            ..Vitals::default()
        };
        while !*shutdown.borrow() {
            let kept = self.state.kept.clone();
            let mut viewer = self.front.open(&self.id, "replay", kept);
            let (stop, mut stopped) = watch::channel(false);
            let pictures = follow_video(&self.state, viewer.hub.video());
            self.state.set_typist(Some(viewer.sender.clone()));
            self.state.set_asker(Some(viewer.asker.clone()));
            self.state.set_screen(Some(viewer.hub.clone()));
            self.state.set_vitals(vitals());
            let stats = self.state.kept.stats();
            stats.connected(Link::Replay, now_ms());
            self.state.publish(streaming(&viewer, None, &device));
            let source = session::replay(
                units,
                viewer.hub.clone(),
                &mut viewer.commands,
                &mut stopped,
                |command| {
                    // The fake lock screen: its PIN is 123456.
                    let lock = match command {
                        session::Command::Button("lock") => true,
                        session::Command::Secret(pin) if pin.expose() == "123456" => false,
                        _ => return,
                    };
                    locked.set(lock);
                    self.state.set_vitals(vitals());
                },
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
                () = answer(&mut viewer.asks, position, &viewer.hub, vitals) => {}
                () = pings(stats) => {}
            }
            viewer.close();
            self.state.set_typist(None);
            self.state.set_asker(None);
            self.state.set_screen(None);
            self.state.set_video(false);
            self.state.forget_vitals();
            stats.dropped(now_ms());
            if !*shutdown.borrow() {
                self.reconnecting().await;
            }
        }
    }
}
