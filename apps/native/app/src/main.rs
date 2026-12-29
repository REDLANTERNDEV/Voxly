//! Voxly Preview: one process, no webview.
//!
//! voxly-preview [address] [--synthetic] [--lab]
//!
//! `--synthetic` uses a test tone instead of devices. `--lab` reads commands from
//! standard input so a script can drive the real window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod field;
mod look;
mod words;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use voxly_media::audio::Devices;
use voxly_platform::{identity, links};

fn main() {
    let options: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| options.iter().any(|option| option == name);
    let (synthetic, lab) = (has("--synthetic"), has("--lab"));
    #[cfg(windows)]
    if let Some(link) = options.iter().find(|option| option.starts_with("voxly:")) {
        return links::deliver(link);
    }
    links::stop();
    let address = options
        .iter()
        .find(|option| !option.starts_with("--"))
        .cloned();
    start_log();

    // Networking and media have their own threads; the window keeps the main one.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("the runtime could not start");
    let handle = runtime.handle().clone();

    gpui_platform::application().run(move |cx: &mut App| {
        cx.set_app_identity(identity::ID, identity::NAME);
        let bounds = Bounds::centered(None, size(px(1180.), px(760.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(860.), px(560.))),
            titlebar: Some(TitlebarOptions {
                title: Some(identity::NAME.into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let devices = if synthetic {
            Devices::Synthetic
        } else {
            Devices::Default
        };
        let opened = cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                app::Voxly::new(
                    address.unwrap_or_default(),
                    devices,
                    lab,
                    handle,
                    window,
                    cx,
                )
            })
        });
        cx.spawn(async move |cx| {
            if let Err(error) = opened.await {
                log::error!("the window could not open: {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.on_window_closed(|cx, _| {
            links::stop();
            cx.quit();
        })
        .detach();
        cx.activate(true);
    });
    runtime.shutdown_background();
}

/// Windows shows no console, so the log goes to a file the member can find and send.
/// It holds no address, code, cookie or message.
fn start_log() {
    let mut builder = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,libwebrtc=off"),
    );
    if cfg!(windows)
        && let Ok(file) = std::fs::File::create(std::env::temp_dir().join(identity::LOG_FILE))
    {
        builder.target(env_logger::Target::Pipe(Box::new(file)));
    }
    builder.init();
}
