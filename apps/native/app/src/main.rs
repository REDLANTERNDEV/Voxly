//! Voxly Preview: one process, no webview.
//!
//! voxly-preview [address or voxly: link] [--synthetic] [--lab] [--gallery]
//!
//! `--synthetic` uses a test tone instead of devices. `--lab` reads commands from
//! standard input so a script can drive the real window. `--gallery`, in development
//! builds only, shows every part the screens are made of, to compare with the web client.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod arguments;
mod dates;
mod desk;
mod entry;
#[cfg(any(debug_assertions, feature = "lab"))]
mod gallery;
mod lab;
mod look;
// The gallery shows them all. Without it, some wait for the screen that will use them.
#[cfg_attr(not(any(debug_assertions, feature = "lab")), allow(dead_code))]
mod parts;
mod placement;
mod settings;
mod update;
// Written by the export, whole: the desktop has not got to all of it yet.
#[rustfmt::skip]
#[allow(dead_code)]
mod web;
mod words;

use std::{process::ExitCode, rc::Rc};

use gpui::{
    App, KeyBinding, Task, TitlebarOptions, WindowHandle, WindowOptions, actions, prelude::*,
};
use tokio::{runtime::Handle, sync::mpsc};
use voxly_client::link::OpenLink;
use voxly_media::devices::Devices;
use voxly_platform::{identity, instance, links::Links, tray::Tray};

use arguments::Arguments;
use desk::{Arrival, Computer};
use parts::layers;

actions!(voxly, [NextControl, PreviousControl, Dismiss]);

fn main() -> ExitCode {
    let given: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(waiting) = arguments::to_install(&given) {
        // An administrator's program now: no window, no log, and nothing else of this.
        return update::install(&waiting);
    }
    // What is not text is no link and no address either.
    let given = given.iter().map(|one| one.to_string_lossy().into_owned());
    let given: Vec<_> = given.collect();
    let given = Arguments::read(&given);
    let (synthetic, lab) = (given.synthetic, given.lab);
    // What a script or a developer opens stands beside the member's own, and leaves alone
    // what that one has on this computer.
    let gallery = given.gallery && cfg!(any(debug_assertions, feature = "lab"));
    let apart = lab || gallery;
    let folder = voxly_platform::local_folder().filter(|_| !apart);
    let first = folder.map(|folder| instance::take_place(&folder, &given.message()));
    let Some(first) = first.map_or(Some(None), |first| first.map(Some)) else {
        // Before the log, which is the first copy's.
        return ExitCode::SUCCESS;
    };
    start_log();
    let mut start = app::Start::new(apart);
    start.links.settle();
    if let Some(link) = &given.link
        && is_for_the_installed_one(link, &start.links)
    {
        return ExitCode::SUCCESS;
    }
    (start.address, start.link) = (given.address.clone(), given.link.clone());
    start.update_failed = given.update_failed;
    let (tell, arrivals) = mpsc::unbounded_channel::<Arrival>();
    start.arrivals = arrivals;
    if let Some(first) = &first {
        if !first.is_locked() {
            log::warn!("this computer cannot say whether another copy runs");
        }
        let tell = tell.clone();
        if let Err(error) = first.listen(move |message| tell.send(message.into()).is_ok()) {
            log::warn!("later copies will not be heard: {error:#}");
        }
    }

    // Networking and media have their own threads; the window keeps the main one.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("the runtime could not start");
    let handle = runtime.handle().clone();

    if let Some(updater) = start.updater.clone() {
        runtime.spawn(updater.keep_looking(|pause| pause));
    }

    let application = gpui_platform::application().with_assets(look::Icons);
    application.run(move |cx: &mut App| {
        cx.set_app_identity(identity::ID, identity::NAME);
        let file = voxly_platform::data_folder()
            // A script neither finds nor changes what someone chose on this computer.
            .filter(|_| !lab)
            .map(|folder| folder.join("settings.json"));
        let languages = voxly_platform::languages();
        settings::start(file, languages.iter().map(String::as_str), cx);
        listen_to_keys(cx);
        // One takes the place of another when there is an update.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        #[cfg(any(debug_assertions, feature = "lab"))]
        if gallery {
            return gallery::open(lab.then_some(handle), cx);
        }
        if !apart {
            let tell = tell.clone();
            let labels = app::labels(false, cx);
            let tray = Tray::start(labels, move |choice| _ = tell.send(choice.into()));
            start.desk = Rc::new(Computer::new(tray));
        }
        let devices = if synthetic {
            Devices::Synthetic
        } else {
            Devices::Default
        };
        let updater = start.updater.clone().filter(|_| given.is_plain());
        cx.spawn(async move |cx| {
            let mut card = None;
            if let Some(updater) = updater {
                let (runtime, desk) = (handle.clone(), start.desk.clone());
                let arrivals = &mut start.arrivals;
                match update::at_the_start(updater, runtime, desk, arrivals, &tell, cx).await {
                    update::Next::Window(shown) => card = shown,
                    update::Next::Nothing => return,
                }
            }
            let opened = cx.update(|cx| {
                let opened = open(start, devices, lab, handle, cx);
                cx.activate(true);
                opened
            });
            if let Err(error) = opened.await {
                log::error!("the window could not open: {error:#}");
                cx.update(|cx| cx.quit());
            }
            if let Some(card) = card {
                let _ = card.update(cx, |_, window, _| window.remove_window());
            }
        })
        .detach();
    });
    runtime.shutdown_background();
    ExitCode::SUCCESS
}

fn open(
    start: app::Start,
    devices: Devices,
    lab: bool,
    handle: Handle,
    cx: &mut App,
) -> Task<anyhow::Result<WindowHandle<app::Voxly>>> {
    let (display_id, bounds) = placement::to_open(start.placement.as_ref(), cx);
    let options = WindowOptions {
        display_id,
        window_bounds: Some(bounds),
        // Any narrower and the web client would have its layout for phones.
        window_min_size: Some(app::SMALLEST),
        titlebar: Some(TitlebarOptions {
            title: Some(identity::NAME.into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| app::Voxly::new(start, devices, lab, handle, window, cx))
    })
}

/// A sign-in that was killed leaves its entry behind, and Windows starts this program with
/// a link that today's Voxly should have.
fn is_for_the_installed_one(link: &str, links: &Links) -> bool {
    OpenLink::read(link).is_some() && links.pass_on(link)
}

/// Tab, Shift+Tab and Escape, in every window and also before anything has the focus.
fn listen_to_keys(cx: &mut App) {
    fn go(cx: &mut App, act: fn(&mut gpui::Window, &mut App)) {
        // The window is still busy with the key.
        cx.defer(move |cx| {
            // A window can have the keyboard before it is told that it is active.
            let window = cx.active_window().or_else(|| cx.windows().first().copied());
            if let Some(window) = window {
                let _ = window.update(cx, |_, window, cx| act(window, cx));
            }
        });
    }
    cx.bind_keys([
        KeyBinding::new("tab", NextControl, None),
        KeyBinding::new("shift-tab", PreviousControl, None),
        KeyBinding::new("escape", Dismiss, None),
    ]);
    cx.on_action(|_: &NextControl, cx| go(cx, |window, cx| layers::tab(false, window, cx)));
    cx.on_action(|_: &PreviousControl, cx| go(cx, |window, cx| layers::tab(true, window, cx)));
    cx.on_action(|_: &Dismiss, cx| {
        if layers::any(cx) {
            go(cx, |window, cx| _ = layers::leave(window, cx));
        } else {
            cx.propagate();
        }
    });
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
    voxly_client::start_log(builder);
}
