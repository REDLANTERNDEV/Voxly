//! Voxly Preview without a window, driven by lines on standard input, so a script
//! can put it in a call with real browsers. Sound and pictures are synthetic.

use std::io::Write;

use anyhow::{Context, Result};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    sync::oneshot,
};
use voxly_client::{
    Client, ClientCommand, ClientEvent, OwnVoice, health::Socket, session::Session,
};
use voxly_contract::signal::MediaKind;
use voxly_media::{
    devices::{Devices, Pretend},
    video::Watching,
};
use voxly_platform::capture;

fn say(value: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{value}");
    let _ = out.flush();
}

fn kind(name: Option<&str>) -> MediaKind {
    if name == Some("camera") {
        MediaKind::Camera
    } else {
        MediaKind::Screen
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    voxly_client::start_log(env_logger::Builder::from_default_env());
    let address = std::env::args()
        .nth(1)
        .context("usage: headless <address>")?;
    let session = Session::new(&address)?;
    let mut lines = BufReader::new(tokio::io::stdin()).lines();

    // The Link code arrives on standard input: arguments show in a process list.
    let claim = loop {
        let code = lines
            .next_line()
            .await?
            .context("expected a Link code or link")?;
        match session.claim(&code).await {
            Ok(claim) => break claim,
            Err(error) => say(json!({ "event": "refused", "text": format!("{error:#}") })),
        }
    };
    say(json!({ "event": "claimed", "confirmation": claim.confirmation }));
    let user = session.collect(claim).await?;
    say(json!({ "event": "signed-in", "user": user.id }));

    let computer = Pretend::default();
    let (commands, mut events) = Client::start(session, user, Devices::Pretend(computer.clone()));
    let mut videos = std::collections::HashMap::new();
    let mut socket = Socket::Connecting;
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Some(line) = line? else { break };
                let words: Vec<&str> = line.split_whitespace().collect();
                let command = match words.as_slice() {
                    ["join", room] => ClientCommand::Join((*room).into()),
                    ["leave"] => ClientCommand::Leave,
                    ["mute"] => ClientCommand::Mute(true),
                    ["unmute"] => ClientCommand::Mute(false),
                    ["deafen"] => ClientCommand::Deafen(true),
                    ["undeafen"] => ClientCommand::Deafen(false),
                    ["unplug"] => {
                        computer.set_microphones(&[]);
                        continue;
                    }
                    ["plug"] => {
                        computer.set_microphones(&["microphone"]);
                        continue;
                    }
                    ["watch", user, rest @ ..] => ClientCommand::Watch {
                        user: (*user).into(), kind: kind(rest.first().copied()), on: true,
                    },
                    ["unwatch", user, rest @ ..] => ClientCommand::Watch {
                        user: (*user).into(), kind: kind(rest.first().copied()), on: false,
                    },
                    ["share"] => ClientCommand::Share {
                        source: capture::sources().into_iter().next().context("nothing to share")?,
                        sound: true,
                    },
                    ["unshare"] => ClientCommand::StopSharing,
                    ["sign-out"] => ClientCommand::SignOut,
                    ["stats"] => {
                        let (answer, stats) = oneshot::channel();
                        let _ = commands.send(ClientCommand::Stats(answer));
                        let shown: u64 = videos.values()
                            .map(|video: &std::sync::Arc<Watching>|
                                video.received.load(std::sync::atomic::Ordering::Relaxed))
                            .sum();
                        say(json!({ "event": "stats", "peers": stats.await?, "shown": shown }));
                        continue;
                    }
                    ["quit"] => break,
                    _ => continue,
                };
                let _ = commands.send(command);
            }
            event = events.recv() => match event {
                None => break,
                Some(ClientEvent::Listed) => say(json!({ "event": "rooms" })),
                Some(ClientEvent::Joined { room, voice }) => {
                    say(json!({ "event": "joined", "room": room, "heard": voice.heard }));
                    say(own(voice));
                }
                Some(ClientEvent::Voice(voice)) => say(own(voice)),
                Some(ClientEvent::Troubles(troubles)) => {
                    let troubles: Vec<_> = troubles.iter().map(|it| format!("{it:?}")).collect();
                    say(json!({ "event": "troubles", "troubles": troubles }));
                }
                Some(ClientEvent::Left(reason)) => {
                    let reason = reason.map(|reason| format!("{reason:?}"));
                    say(json!({ "event": "left", "reason": reason }));
                }
                Some(ClientEvent::PeerLink { user, link }) => {
                    let state = link.map(|link| format!("{link:?}"));
                    say(json!({ "event": "peer", "user": user, "state": state }));
                }
                Some(ClientEvent::Video { user, kind, video }) => {
                    videos.insert((user.clone(), kind), video);
                    say(json!({ "event": "video", "user": user, "kind": kind }));
                }
                Some(ClientEvent::VideoGone { user, kind }) => {
                    videos.remove(&(user.clone(), kind));
                    say(json!({ "event": "video-gone", "user": user, "kind": kind }));
                }
                Some(ClientEvent::Picture { user, kind }) => {
                    // Take it, as a window would, so memory is what a viewer pays.
                    if let Some(video) = videos.get(&(user, kind)) {
                        drop(video.take());
                    }
                }
                Some(ClientEvent::Sharing(name)) => say(json!({ "event": "sharing", "name": name })),
                Some(ClientEvent::Connection(now)) => {
                    if now.socket == Socket::Lost && socket != Socket::Lost {
                        say(json!({ "event": "offline" }));
                    }
                    socket = now.socket;
                }
                Some(ClientEvent::Outdated(which)) => {
                    say(json!({ "event": "outdated", "text": which.to_string() }));
                    break;
                }
                Some(ClientEvent::SignedOut(why)) => {
                    say(json!({ "event": "signed-out", "why": format!("{why:?}") }));
                }
                Some(ClientEvent::SignOutFailed) => say(json!({ "event": "sign-out-failed" })),
                Some(ClientEvent::StatusFailed) => say(json!({ "event": "status-failed" })),
                Some(ClientEvent::Problem(text)) => say(json!({ "event": "problem", "text": text })),
                Some(ClientEvent::NotJoined) => say(json!({ "event": "not-joined" })),
                Some(
                    ClientEvent::Servers(_)
                    | ClientEvent::Channels { .. }
                    | ClientEvent::Late(_)
                    | ClientEvent::Roster { .. }
                    | ClientEvent::Status(_)
                    | ClientEvent::Devices(_)
                    | ClientEvent::Picked(..)
                    | ClientEvent::MicrophoneTest(_)
                    | ClientEvent::Recorded { .. }
                    | ClientEvent::NotRecording { .. }
                    | ClientEvent::LinkIsInvite
                    | ClientEvent::Members { .. },
                ) => {}
            }
        }
    }
    drop(commands);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    Ok(())
}

fn own(voice: OwnVoice) -> serde_json::Value {
    json!({
        "event": "voice", "heard": voice.heard, "deafened": voice.deafened,
        "ownerMuted": voice.owner_muted, "ownerDeafened": voice.owner_deafened,
        "locked": voice.locked,
    })
}
