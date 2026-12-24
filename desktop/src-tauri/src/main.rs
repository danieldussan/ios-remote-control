// Without this, Windows opens a console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod links;
mod server;
mod update;

use agent::Agent;
use links::Navigation;
use server::AGENT_ADDR;
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Agent::default())
        .manage(update::Updates::default())
        .setup(|app| {
            if !server::up() {
                app.state::<Agent>().start()?;
            }
            let start = Instant::now();
            while !server::up() {
                if start.elapsed() > Duration::from_secs(60) {
                    return Err("el agente no arranco en 60 s".into());
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            // The key is only for our own agent: whatever else holds the port gets the notice.
            let url = if server::is_ours() {
                let key = server::access_key().map_or(String::new(), |k| format!("?key={k}"));
                WebviewUrl::External(format!("http://{AGENT_ADDR}/{key}").parse()?)
            } else {
                WebviewUrl::App("index.html".into())
            };
            let handle = app.handle().clone();
            WebviewWindowBuilder::new(app, "main", url)
                .title("Ares Connect")
                .inner_size(1000.0, 800.0)
                .min_inner_size(420.0, 520.0)
                .icon(Image::from_bytes(include_bytes!("../icons/icon.png"))?)?
                .on_new_window(|url, _| {
                    links::open_outside(&url);
                    NewWindowResponse::Deny
                })
                .on_navigation(move |url| match links::route(url) {
                    Navigation::Stay => true,
                    Navigation::Update => {
                        update::apply(handle.clone());
                        false
                    }
                    Navigation::Outside => {
                        links::open_outside(url);
                        false
                    }
                })
                // A reload forgets the notice: say it again.
                .on_page_load(|window, page| {
                    if page.event() == PageLoadEvent::Finished {
                        update::announce(&window);
                    }
                })
                .build()?;
            update::watch(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error al iniciar la app");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            handle.state::<Agent>().stop();
        }
    });
}
