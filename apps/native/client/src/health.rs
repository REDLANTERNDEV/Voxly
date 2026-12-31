//! Whether the server answers. A socket can look open long after the other end is gone.
//!
//! It stands between the socket and the client's task, so that nothing the task waits for
//! can hold it up.

use std::{
    net::UdpSocket,
    time::{Duration, Instant},
};

use tokio::{
    sync::mpsc,
    time::{sleep_until, timeout},
};
use voxly_contract::events::ProbeConnection;

use crate::{
    client::ClientEvent,
    realtime::{Realtime, RealtimeEvent},
};

const PROBE_EVERY: Duration = Duration::from_secs(5);
const PROBE_PATIENCE: Duration = Duration::from_millis(2500);
/// A short loss is nothing to stop a member for.
const BLOCK_AFTER: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Socket {
    /// Not once so far.
    #[default]
    Connecting,
    Live,
    /// The socket is open, and the server says nothing.
    Silent,
    Lost,
}

/// What the member waits for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Waiting {
    #[default]
    ForServer,
    /// Lost, and tried again since.
    Trying,
    /// This computer has no network at all.
    ForNetwork,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Connection {
    pub socket: Socket,
    pub waiting: Waiting,
    /// Nothing can be used until the server has answered again.
    pub blocked: bool,
}

/// It has no clock of its own, so that a test can give it one.
struct Health {
    connection: Connection,
    /// Counts connects and losses. An answer from another one says nothing.
    generation: u64,
    lost: Option<Instant>,
    asked: Option<Instant>,
    next: Option<Instant>,
    /// Whether the last probe was answered. A reconnect alone does not say so.
    answers: bool,
    has_network: fn() -> bool,
}

impl Health {
    fn new(now: Instant, has_network: fn() -> bool) -> Self {
        Self {
            connection: Connection::default(),
            generation: 0,
            lost: Some(now),
            asked: None,
            next: None,
            answers: true,
            has_network,
        }
    }

    fn connected(&mut self, now: Instant) {
        self.generation += 1;
        self.lost = None;
        self.asked = None;
        self.next = Some(now);
        self.connection.socket = if self.answers {
            Socket::Live
        } else {
            Socket::Silent
        };
    }

    /// Also after each attempt that failed.
    fn disconnected(&mut self, now: Instant) {
        self.generation += 1;
        self.asked = None;
        self.next = None;
        let again = self.connection.socket == Socket::Lost;
        self.connection.socket = Socket::Lost;
        if !self.connection.blocked {
            self.lost.get_or_insert(now);
        }
        self.wait(again);
    }

    fn wait(&mut self, tried: bool) {
        let tried = tried || self.connection.waiting == Waiting::Trying;
        self.connection.waiting = match ((self.has_network)(), tried) {
            (false, _) => Waiting::ForNetwork,
            (true, true) => Waiting::Trying,
            (true, false) => Waiting::ForServer,
        };
    }

    fn answered(&mut self, generation: u64) {
        if generation == self.generation && self.asked.take().is_some() {
            self.answers = true;
            self.connection = Connection {
                socket: Socket::Live,
                ..Connection::default()
            };
        }
    }

    /// When there is something to do by itself.
    fn wake(&self) -> Option<Instant> {
        let patience = self.asked.map(|at| at + PROBE_PATIENCE);
        let block = self.lost.map(|at| at + BLOCK_AFTER);
        [patience, block, self.next].into_iter().flatten().min()
    }

    /// Says whether to ask the server now.
    fn woke(&mut self, now: Instant) -> bool {
        let due = |at: Option<Instant>, after: Duration| at.is_some_and(|at| at + after <= now);
        if due(self.asked, PROBE_PATIENCE) {
            self.asked = None;
            self.answers = false;
            self.connection.socket = Socket::Silent;
        }
        if due(self.lost, BLOCK_AFTER) {
            self.lost = None;
            self.connection.blocked = true;
            self.wait(false);
        }
        let ask = due(self.next, Duration::ZERO);
        if ask {
            self.asked = Some(now);
            self.next = Some(now + PROBE_EVERY);
        }
        ask
    }
}

/// Passes on what the socket says, and tells the window how the connection is. Ends with
/// whoever listens.
pub(crate) fn watch(
    realtime: Realtime,
    mut incoming: mpsc::UnboundedReceiver<RealtimeEvent>,
    events: mpsc::UnboundedSender<ClientEvent>,
) -> mpsc::UnboundedReceiver<RealtimeEvent> {
    let (onwards, messages) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let mut health = Health::new(Instant::now(), has_network);
        let (answer, mut answers) = mpsc::unbounded_channel();
        let mut told = health.connection;
        loop {
            let wake = health.wake();
            tokio::select! {
                message = incoming.recv() => {
                    let Some(message) = message else { return };
                    match &message {
                        RealtimeEvent::Connected => health.connected(Instant::now()),
                        RealtimeEvent::Disconnected { .. } => health.disconnected(Instant::now()),
                        RealtimeEvent::Message(..)
                        | RealtimeEvent::Answered(..)
                        | RealtimeEvent::Interrupted(_) => {}
                    }
                    if onwards.send(message).is_err() {
                        return;
                    }
                }
                Some(generation) = answers.recv() => health.answered(generation),
                () = sleep_until(wake.unwrap_or_else(Instant::now).into()), if wake.is_some() => {
                    if health.woke(Instant::now()) {
                        let (realtime, answer) = (realtime.clone(), answer.clone());
                        let generation = health.generation;
                        tokio::spawn(async move {
                            let probe = realtime.request::<ProbeConnection>(&());
                            if let Ok(Ok(())) = timeout(PROBE_PATIENCE, probe).await {
                                let _ = answer.send(generation);
                            }
                        });
                    }
                }
                () = onwards.closed() => return,
            }
            if health.connection != told {
                let blocked = health.connection.blocked;
                if blocked != told.blocked {
                    let _ = onwards.send(RealtimeEvent::Interrupted(blocked));
                }
                told = health.connection;
                let _ = events.send(ClientEvent::Connection(told));
            }
        }
    });
    messages
}

/// Whether there is a way out of this computer. Nothing is sent: these addresses are set
/// aside for examples, and a datagram socket only looks up the way to one.
fn has_network() -> bool {
    [("0.0.0.0:0", "192.0.2.1:9"), ("[::]:0", "[2001:db8::1]:9")]
        .iter()
        .any(|(from, to)| UdpSocket::bind(from).is_ok_and(|socket| socket.connect(to).is_ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clock that a test moves, in milliseconds.
    struct Clock(Instant);

    impl Clock {
        fn at(&self, ms: u64) -> Instant {
            self.0 + Duration::from_millis(ms)
        }
    }

    fn start() -> (Clock, Health) {
        let clock = Clock(Instant::now());
        let health = Health::new(clock.at(0), || true);
        (clock, health)
    }

    #[test]
    fn it_asks_at_once_and_then_every_five_seconds() {
        let (clock, mut health) = start();
        health.connected(clock.at(100));
        assert_eq!(health.wake(), Some(clock.at(100)));
        assert!(health.woke(clock.at(100)));
        health.answered(health.generation);
        assert_eq!(health.wake(), Some(clock.at(5100)));
        assert!(!health.woke(clock.at(5000)));
        assert!(health.woke(clock.at(5100)));
        // One at a time: the next thing is to stop waiting for this one.
        assert_eq!(health.wake(), Some(clock.at(7600)));
        assert!(!health.woke(clock.at(7600)));
        assert_eq!(health.connection.socket, Socket::Silent);
        assert!(!health.connection.blocked);
        // Too late to count.
        health.answered(health.generation);
        assert_eq!(health.connection.socket, Socket::Silent);
        assert!(health.woke(clock.at(10_100)));
        health.answered(health.generation);
        assert_eq!(health.connection.socket, Socket::Live);
    }

    #[test]
    fn it_blocks_after_three_seconds_and_until_the_server_answers() {
        let (clock, mut health) = start();
        health.connected(clock.at(0));
        health.woke(clock.at(0));
        health.answered(health.generation);

        // Back in time.
        health.disconnected(clock.at(1000));
        health.disconnected(clock.at(1600));
        assert_eq!(health.connection.socket, Socket::Lost);
        assert_eq!(health.wake(), Some(clock.at(4000)));
        health.connected(clock.at(2000));
        assert!(health.woke(clock.at(2000)) && !health.connection.blocked);
        health.answered(health.generation);

        // Attempts in between do not start the three seconds anew.
        health.disconnected(clock.at(10_000));
        assert_eq!(health.connection.waiting, Waiting::ForServer);
        health.disconnected(clock.at(12_000));
        assert_eq!(health.connection.waiting, Waiting::Trying);
        health.woke(clock.at(12_999));
        assert!(!health.connection.blocked);
        health.woke(clock.at(13_000));
        assert!(health.connection.blocked);
        let before = health.generation;
        health.connected(clock.at(14_000));
        assert!(health.connection.blocked, "a reconnect alone is no answer");
        assert!(health.woke(clock.at(14_000)));
        health.answered(before);
        assert!(health.connection.blocked, "an answer to another connection");
        health.answered(health.generation);
        let live = Connection {
            socket: Socket::Live,
            ..Connection::default()
        };
        assert_eq!(health.connection, live);
        assert_eq!(health.wake(), Some(clock.at(19_000)));
    }

    #[test]
    fn a_server_that_was_never_reached_blocks_too() {
        let (clock, mut health) = start();
        assert_eq!(health.connection.socket, Socket::Connecting);
        health.has_network = || false;
        health.woke(clock.at(3000));
        assert!(health.connection.blocked);
        assert_eq!(health.connection.waiting, Waiting::ForNetwork);
    }
}
