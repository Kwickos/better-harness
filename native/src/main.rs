//! Better Harness 2: the window is drawn by GPUI, straight to the GPU. The only web view is the page of the built-in browser.

mod agents;
mod app;
mod btw;
mod convo;
mod demo;
mod engine;
mod fade;
mod files;
mod find;
mod glass;
mod hands;
mod icons;
mod ink;
mod motion;
mod pages;
mod pal;
mod panes;
mod pictures;
mod preview;
mod settings;
mod side;
mod term;
mod sim;
mod usage;
mod under;
mod view;
mod watch;
mod web;

use app::Shell;
use engine::{hub::Hub, i18n, servers::Servers, rt, shellenv, updates::Updates};
use gpui_kit::*;
use std::path::PathBuf;
use std::sync::Arc;

actions!(harness, [Quit]);

/// Apart from the web version's folder, so both can run side by side.
const APP_ID: &str = "dev.betterharness.native";
const WEB_ID: &str = "dev.betterharness.desktop";

/// The settings of the web version are taken over once; its files are only read.
/// `BH_DATA` names another folder: a trial run then leaves the user's settings alone.
fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("BH_DATA") {
        return dir.into();
    }
    let base = dirs::config_dir().unwrap_or_default();
    let dir = base.join(APP_ID);
    if !dir.join("settings.json").exists() && std::fs::create_dir_all(&dir).is_ok() {
        for f in ["settings.json", "archived.json"] {
            let _ = std::fs::copy(base.join(WEB_ID).join(f), dir.join(f));
        }
    }
    dir
}

/// Speaks the language of the setting everywhere: our words, and the kit's own (Copy, Paste…).
pub fn speak(setting: &str) {
    let lang = language(setting);
    i18n::set(lang);
    gpui_kit::component::set_locale(lang);
}

/// The menu of the app, in the language of the moment.
pub fn menus(cx: &mut App) {
    cx.set_menus([Menu::new("Better Harness").items([MenuItem::action(i18n::tr("Quit", "Quitter"), Quit)])]);
}

fn language(setting: &str) -> &'static str {
    let french = match setting {
        "fr" => true,
        "system" => std::process::Command::new("/usr/bin/defaults")
            .args(["read", "-g", "AppleLanguages"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| s.split('"').nth(1).map(|l| l.starts_with("fr")))
            .unwrap_or(false),
        _ => false,
    };
    if french { "fr" } else { "en" }
}

fn main() {
    let demo = std::env::var_os("BH_DEMO").is_some();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let (hub, dir) = if demo {
        speak(std::env::var("BH_DEMO").as_deref().unwrap_or("fr"));
        (None, std::env::temp_dir().join("better-harness-demo"))
    } else {
        let dir = data_dir();
        let hub = Hub::new(dir.clone(), dirs::cache_dir().unwrap_or_default().join(APP_ID));
        speak(&hub.settings.lock().unwrap().language);
        hub.set_channel(tx.clone());
        hub.restore();
        rt::spawn(hub.clone().supervise());
        rt::spawn(hub.clone().stay_awake());
        // Warms up the shell PATH lookup so the first message goes out fast.
        rt::spawn(async {
            shellenv::path().await;
        });
        rt::spawn_blocking(engine::simulator::available);
        (Some(hub), dir)
    };

    let servers = hub.clone().map(Servers::new);
    let updates = hub.clone().map(|hub| Arc::new(Updates::new(hub, dirs::cache_dir().unwrap_or_default().join(APP_ID))));
    if let Some(u) = updates.clone() {
        rt::spawn(engine::updates::watch(u));
    }

    gpui_kit::application().with_assets(icons::Icons).run(move |cx| {
        gpui_kit::init(cx);
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        menus(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        if let Some(hub) = hub.clone() {
            let (servers, updates) = (servers.clone(), updates.clone());
            cx.on_app_quit(move |_| {
                hub.shutdown_all();
                if let Some(s) = &servers {
                    s.shutdown_all();
                }
                if let Some(u) = &updates {
                    u.finish();
                }
                async {}
            })
            .detach();
        }

        if !demo {
            watch::start(dir.join("freezes"), cx);
        }
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1240.), px(820.)), cx))),
            window_min_size: Some(size(px(720.), px(480.))),
            titlebar: Some(TitlebarOptions { title: Some("Better Harness".into()), appears_transparent: true, traffic_light_position: Some(point(px(20.), px(23.))) }),
            // The desktop shows through the sidebar, blurred.
            window_background: WindowBackgroundAppearance::Blurred,
            ..Default::default()
        };
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(hub, servers, tx, dir, window, cx);
                shell.releases = updates;
                if demo {
                    demo::fill(&mut shell, cx);
                }
                shell
            })
        });
        cx.spawn(async move |cx| {
            let Ok((window, shell)) = opened.await else { return };
            let _ = window.update(cx, |_, window, _| window.activate_window());
            while let Some(mut ev) = rx.recv().await {
                if convo::names_files(&ev) {
                    let cwd = shell.read_with(cx, |s, _| s.cwd_of(&ev));
                    if let Some(cwd) = cwd {
                        ev = convo::prepare(cwd, vec![ev]).await.remove(0);
                    }
                }
                let _ = window.update(cx, |_, window, cx| shell.update(cx, |s, cx| s.on_event(ev, window, cx)));
            }
        })
        .detach();
    });
}
