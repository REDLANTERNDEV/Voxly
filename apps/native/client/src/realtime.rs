//! The part of Socket.IO that Voxly uses: one WebSocket, text events, and acks.
//!
//! Engine.IO 4 / Socket.IO 5 framing. The published Rust client has not moved
//! since early 2025, and this is small enough to own.

use std::{collections::HashMap, time::Duration};

use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, sleep, timeout, timeout_at},
};
use tokio_tungstenite::{
    Connector, connect_async_tls_with_config,
    tungstenite::{Message, client::IntoClientRequest, http::HeaderValue},
};
use voxly_contract::{
    Unreadable,
    events::{Acknowledged, AskVoiceSnapshot, ClientEvent},
};

use crate::session::Session;

const ACK_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug)]
pub enum RealtimeEvent {
    /// Also after every reconnect: a channel has to be joined again.
    Connected,
    /// Lost, or refused: only HTTP says for certain whether the session is over.
    Disconnected {
        /// The server ended it, and it is not the network.
        on_purpose: bool,
    },
    Message(String, Vec<Value>),
    /// To what was asked with that ticket, in its place among the messages. After a loss
    /// nothing is answered anymore.
    Answered(u64, Value),
    /// Whether the server has been out of reach for so long that the member is told.
    Interrupted(bool),
}

struct Outgoing {
    name: &'static str,
    /// `Null` for an event that carries nothing.
    argument: Value,
    ack: Option<Ack>,
}

/// Where an acknowledgement goes.
enum Ack {
    Waiting(oneshot::Sender<Value>),
    /// Among the events, under this name.
    InOrder(&'static str),
    /// Among the events, for whoever has the ticket.
    Ticket(u64),
}

#[derive(Clone)]
pub struct Realtime(mpsc::UnboundedSender<Outgoing>);

impl Realtime {
    pub fn connect(session: Session) -> (Self, mpsc::UnboundedReceiver<RealtimeEvent>) {
        let (outgoing, commands) = mpsc::unbounded_channel();
        let (events, incoming) = mpsc::unbounded_channel();
        tokio::spawn(run(session, commands, events));
        (Self(outgoing), incoming)
    }

    pub fn emit<E: ClientEvent>(&self, sent: &E::Sent) {
        if let Ok(argument) = serde_json::to_value(sent) {
            let _ = self.0.send(Outgoing {
                name: E::NAME,
                argument,
                ack: None,
            });
        }
    }

    /// The answer is also an event of the same name. It arrives as one, in its place among
    /// the others, so an older answer never follows newer news.
    pub fn ask_who_is_in_voice(&self, room: &str) {
        let name = AskVoiceSnapshot::NAME;
        let _ = self.0.send(Outgoing {
            name,
            argument: room.into(),
            ack: Some(Ack::InOrder(name)),
        });
    }

    /// The answer is an event, so that it is neither older nor newer than what is around it.
    pub fn ask<E: Acknowledged>(&self, sent: &E::Sent, ticket: u64) {
        if let Ok(argument) = serde_json::to_value(sent) {
            let _ = self.0.send(Outgoing {
                name: E::NAME,
                argument,
                ack: Some(Ack::Ticket(ticket)),
            });
        }
    }

    pub async fn request<E: Acknowledged>(&self, sent: &E::Sent) -> Result<E::Answer> {
        let name = E::NAME;
        let (ack, answer) = oneshot::channel();
        self.0
            .send(Outgoing {
                name,
                argument: serde_json::to_value(sent)?,
                ack: Some(Ack::Waiting(ack)),
            })
            .ok()
            .context("The connection is closed")?;
        let answer = timeout(ACK_TIMEOUT, answer)
            .await
            .with_context(|| format!("{name} was not answered"))?
            .with_context(|| format!("{name} was interrupted"))?;
        // Without the parser's words, which can quote what was in it.
        serde_json::from_value(answer).map_err(|_| Unreadable(name).into())
    }
}

async fn run(
    session: Session,
    mut commands: mpsc::UnboundedReceiver<Outgoing>,
    events: mpsc::UnboundedSender<RealtimeEvent>,
) {
    let mut wait = Duration::from_millis(500);
    loop {
        let started = Instant::now();
        let mut on_purpose = false;
        match serve(&session, &mut commands, &events).await {
            Ok(End::Finished) => return,
            Ok(End::Closed) => {
                on_purpose = true;
                log::info!("the server ended the connection");
            }
            Ok(End::Refused(reason)) => log::info!("the server refused the connection: {reason}"),
            Err(error) => {
                let reason = session.without_address(&format!("{error:#}"));
                log::info!("realtime connection ended: {reason}");
            }
        }
        let lost = RealtimeEvent::Disconnected { on_purpose };
        if events.send(lost).is_err() {
            return;
        }
        if started.elapsed() > Duration::from_secs(30) {
            wait = Duration::from_millis(500);
        }
        tokio::select! {
            () = sleep(wait) => {}
            () = events.closed() => return,
        }
        // The server refuses what was meant for the old connection.
        while commands.try_recv().is_ok() {}
        wait = (wait * 2).min(Duration::from_secs(10));
    }
}

enum End {
    Finished,
    /// By the server, and not by the network.
    Closed,
    Refused(String),
}

async fn serve(
    session: &Session,
    commands: &mut mpsc::UnboundedReceiver<Outgoing>,
    events: &mpsc::UnboundedSender<RealtimeEvent>,
) -> Result<End> {
    let mut request = session.socket_url().as_str().into_client_request()?;
    request
        .headers_mut()
        .insert("Origin", HeaderValue::from_str(&session.origin())?);
    request
        .headers_mut()
        .insert("Cookie", HeaderValue::from_str(&session.cookie_header())?);
    // Without a connector of ours, the library would trust a list of its own.
    let trust = Some(Connector::Rustls(session.trust()));
    let connecting = connect_async_tls_with_config(request, None, false, trust);
    let (socket, _) = timeout(CONNECT_TIMEOUT, connecting).await??;
    let (mut writer, mut reader) = socket.split();

    let mut pending = HashMap::<u64, Ack>::new();
    let mut next_ack = 0_u64;
    let mut silence = CONNECT_TIMEOUT;
    let mut deadline = Instant::now() + silence;
    let mut open = false;

    loop {
        tokio::select! {
            () = events.closed() => {
                let _ = writer.send(Message::text("41")).await;
                let _ = writer.close().await;
                return Ok(End::Finished);
            }
            command = commands.recv(), if open => {
                let Some(command) = command else {
                    let _ = writer.send(Message::text("41")).await;
                    let _ = writer.close().await;
                    return Ok(End::Finished);
                };
                // Whoever stopped waiting for a server that says nothing.
                pending.retain(|_, ack| !matches!(ack, Ack::Waiting(ack) if ack.is_closed()));
                let id = command.ack.map(|ack| {
                    next_ack += 1;
                    pending.insert(next_ack, ack);
                    next_ack
                });
                writer.send(Message::text(encode_event(id, command.name, &command.argument))).await?;
            }
            message = timeout_at(deadline, reader.next()) => {
                let text = match message.context("The server went quiet")?.context("The server closed the connection")?? {
                    Message::Text(text) => text,
                    Message::Close(_) => bail!("The server closed the connection"),
                    _ => continue,
                };
                deadline = Instant::now() + silence;
                match decode(&text)? {
                    Packet::Open { silence: allowed } => {
                        silence = allowed;
                        deadline = Instant::now() + silence;
                        writer.send(Message::text("40")).await?;
                    }
                    Packet::Ping => writer.send(Message::text("3")).await?,
                    Packet::Connected => {
                        open = true;
                        if events.send(RealtimeEvent::Connected).is_err() {
                            return Ok(End::Finished);
                        }
                    }
                    Packet::Refused(reason) => return Ok(End::Refused(reason)),
                    Packet::Closed => return Ok(End::Closed),
                    Packet::Gone => bail!("The server closed the connection"),
                    Packet::Event(name, arguments) => {
                        if events.send(RealtimeEvent::Message(name, arguments)).is_err() {
                            return Ok(End::Finished);
                        }
                    }
                    Packet::Ack(id, value) => {
                        match pending.remove(&id) {
                            Some(Ack::Waiting(ack)) => drop(ack.send(value)),
                            Some(Ack::InOrder(name)) => {
                                let event = RealtimeEvent::Message(name.into(), vec![value]);
                                let _ = events.send(event);
                            }
                            Some(Ack::Ticket(ticket)) => {
                                let _ = events.send(RealtimeEvent::Answered(ticket, value));
                            }
                            None => {}
                        }
                    }
                    Packet::Ignored => {}
                }
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum Packet {
    Open {
        silence: Duration,
    },
    Ping,
    Connected,
    Refused(String),
    /// The server ended this connection.
    Closed,
    /// The one below it is over, as when the server stops.
    Gone,
    Event(String, Vec<Value>),
    Ack(u64, Value),
    Ignored,
}

fn encode_event(id: Option<u64>, name: &str, argument: &Value) -> String {
    let id = id.map(|id| id.to_string()).unwrap_or_default();
    let mut event = vec![name.into()];
    if !argument.is_null() {
        event.push(argument.clone());
    }
    format!("42{id}{}", Value::Array(event))
}

fn decode(text: &str) -> Result<Packet> {
    let mut characters = text.chars();
    match characters.next() {
        Some('0') => {
            let open: Value = serde_json::from_str(characters.as_str())?;
            let part = |name: &str| open[name].as_u64().unwrap_or(25_000);
            Ok(Packet::Open {
                silence: Duration::from_millis(part("pingInterval") + part("pingTimeout")),
            })
        }
        Some('1') => Ok(Packet::Gone),
        Some('2') => Ok(Packet::Ping),
        Some('4') => decode_message(characters.as_str()),
        _ => Ok(Packet::Ignored),
    }
}

fn decode_message(text: &str) -> Result<Packet> {
    let kind = text.chars().next();
    let rest = text.get(1..).unwrap_or_default();
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (id, body) = rest.split_at(digits);
    match kind {
        Some('0') => Ok(Packet::Connected),
        Some('1') => Ok(Packet::Closed),
        Some('2') => {
            let Value::Array(mut values) = serde_json::from_str(body)? else {
                bail!("An event was not a list");
            };
            if values.is_empty() {
                bail!("An event had no name");
            }
            let arguments = values.split_off(1);
            let name = values[0]
                .as_str()
                .context("An event had no name")?
                .to_owned();
            Ok(Packet::Event(name, arguments))
        }
        Some('3') => {
            let values: Vec<Value> = serde_json::from_str(body)?;
            Ok(Packet::Ack(
                id.parse()?,
                values.into_iter().next().unwrap_or(Value::Null),
            ))
        }
        Some('4') => {
            let reason: Value = serde_json::from_str(rest).unwrap_or(Value::Null);
            Ok(Packet::Refused(
                reason["message"].as_str().unwrap_or("refused").to_owned(),
            ))
        }
        _ => Ok(Packet::Ignored),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_every_packet_voxly_receives() {
        assert_eq!(
            decode(r#"0{"sid":"a","upgrades":[],"pingInterval":25000,"pingTimeout":20000}"#)
                .unwrap(),
            Packet::Open {
                silence: Duration::from_secs(45)
            }
        );
        assert_eq!(decode("2").unwrap(), Packet::Ping);
        // Only the first of these is the server's own decision about this member.
        assert_eq!(decode("41").unwrap(), Packet::Closed);
        assert_eq!(decode("1").unwrap(), Packet::Gone);
        assert_eq!(decode(r#"40{"sid":"b"}"#).unwrap(), Packet::Connected);
        assert_eq!(
            decode(r#"44{"message":"unauthorized"}"#).unwrap(),
            Packet::Refused("unauthorized".into())
        );
        assert_eq!(
            decode(r#"42["voice:left",{"roomId":"r","userId":"u"}]"#).unwrap(),
            Packet::Event(
                "voice:left".into(),
                vec![json!({ "roomId": "r", "userId": "u" })]
            )
        );
        assert_eq!(
            decode(r#"4312[{"ok":true}]"#).unwrap(),
            Packet::Ack(12, json!({ "ok": true }))
        );
    }

    #[test]
    fn writes_events_with_and_without_an_ack() {
        assert_eq!(
            encode_event(None, "voice:leave", &json!("r")),
            r#"42["voice:leave","r"]"#
        );
        assert_eq!(
            encode_event(Some(7), "a", &json!({ "b": 1 })),
            r#"427["a",{"b":1}]"#
        );
        assert_eq!(
            encode_event(Some(8), "connection:probe", &Value::Null),
            r#"428["connection:probe"]"#
        );
    }

    #[test]
    fn a_malformed_event_is_an_error_not_a_panic() {
        for text in ["42", "42[]", "42[1]", "43[]", "4", ""] {
            let _ = decode(text);
        }
        assert!(decode("42[]").is_err());
    }
}
