//! A signed-in Device: its session, its socket, and what it knows about the server.
//!
//! It decides who is connected to whom; the media crate does the connecting.

pub mod address;
mod call;
mod client;
mod controls;
pub mod cues;
mod drawer;
pub mod health;
mod held;
mod holds;
pub mod idle;
pub mod installations;
pub mod keep;
pub mod known;
pub mod link;
mod lists;
mod outage;
pub mod places;
mod realtime;
mod relays;
pub mod roster;
pub mod session;
pub mod shortcuts;
pub mod sound;
pub mod trouble;
mod trust;
pub mod updates;
pub mod workspace;

pub use call::{CallTrouble, MicrophoneTest, OwnVoice, Removed};
pub use client::{Client, ClientCommand, ClientEvent, Profiled};
/// Only for the test that it has no `Debug`.
pub use realtime::RealtimeEvent;

/// Starts the log, without what the libraries below would write into it: the WebSocket one
/// writes down its request, and that holds the session. No setting brings them back.
/// Whatever else writes an address, as GPUI does when no browser opens, it is left out.
pub fn start_log(mut log: env_logger::Builder) {
    let log = Quiet(log.build());
    log::set_max_level(log.0.filter());
    if log::set_boxed_logger(Box::new(log)).is_err() {
        log::warn!("there is a log already");
    }
}

struct Quiet(env_logger::Logger);

impl log::Log for Quiet {
    fn enabled(&self, about: &log::Metadata) -> bool {
        let library = about.target().split("::").next().unwrap_or_default();
        let sends = [
            "tungstenite",
            "tokio_tungstenite",
            "reqwest",
            "hyper",
            "hyper_util",
            "rustls",
        ];
        !sends.contains(&library) && self.0.enabled(about)
    }

    fn log(&self, line: &log::Record) {
        if self.enabled(line.metadata()) {
            let text = without_addresses(&line.args().to_string());
            self.0.log(
                &log::Record::builder()
                    .metadata(line.metadata().clone())
                    .module_path(line.module_path())
                    .file(line.file())
                    .line(line.line())
                    .args(format_args!("{text}"))
                    .build(),
            );
        }
    }

    fn flush(&self) {
        self.0.flush();
    }
}

fn without_addresses(text: &str) -> String {
    let words = text.split_inclusive(char::is_whitespace);
    let words = words.map(|word| {
        if word.contains("://") {
            word.replace(word.trim_end(), "<address>")
        } else {
            word.into()
        }
    });
    words.collect()
}
