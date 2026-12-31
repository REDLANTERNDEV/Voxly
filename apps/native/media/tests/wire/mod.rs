//! The way between two connections on this computer.
#![allow(dead_code)]

use std::{
    collections::{BTreeMap, HashMap, hash_map::Entry},
    io::{self, ErrorKind},
    net::{Ipv4Addr, SocketAddr},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use tokio::net::UdpSocket;
use voxly_contract::signal::PeerSignal;

/// Every packet between the two goes through here, so that a route can be lost.
#[derive(Clone, Default)]
pub struct Wire {
    /// The routes that exist now are dead. Later ones are not.
    cut: Arc<parking_lot::Mutex<Vec<Arc<AtomicBool>>>>,
    /// And neither is any other.
    pub down: Arc<AtomicBool>,
    notes: Notes,
}

/// A test that fails shows what became of the packets, because nothing else would.
impl Drop for Wire {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("on the wire: {:#?}", self.notes.0.lock());
        }
    }
}

/// What happened to the packets, and how often.
#[derive(Clone, Default)]
struct Notes(Arc<parking_lot::Mutex<BTreeMap<String, usize>>>);

impl Notes {
    fn note(&self, what: String) {
        *self.0.lock().entry(what).or_default() += 1;
    }

    fn sent(&self, way: &str, sent: io::Result<usize>) {
        self.note(match sent {
            Ok(_) => format!("{way}: sent"),
            Err(error) => format!("{way}: not sent: {error}"),
        });
    }

    /// The next packet, or `None` when the socket is of no more use.
    async fn next(
        &self,
        way: &str,
        socket: &UdpSocket,
        packet: &mut [u8],
    ) -> Option<(usize, SocketAddr)> {
        loop {
            match socket.recv_from(packet).await {
                Ok(received) => return Some(received),
                // Windows says here that nobody took the last packet. The next one may arrive.
                Err(error) if error.kind() == ErrorKind::ConnectionReset => {
                    self.note(format!("{way}: nobody there"));
                }
                Err(error) => {
                    self.note(format!("{way}: closed: {error}"));
                    return None;
                }
            }
        }
    }
}

impl Wire {
    pub fn cut(&self) {
        for route in self.cut.lock().drain(..) {
            route.store(true, Ordering::Relaxed);
        }
    }

    /// Another address for whoever listens at `real`, which is the address of an adapter.
    ///
    /// Windows lets nothing pass between such an address and 127.0.0.1. The firewall of macOS
    /// lets a program that nobody allowed hear nothing but what 127.0.0.1 sent or gets, and
    /// every build of a test is a new program.
    async fn stand_in_for(&self, real: SocketAddr) -> SocketAddr {
        let ip = if cfg!(windows) {
            real.ip()
        } else {
            Ipv4Addr::LOCALHOST.into()
        };
        let here = SocketAddr::new(ip, 0);
        let socket = Arc::new(UdpSocket::bind(here).await.unwrap());
        let address = socket.local_addr().unwrap();
        let is_cut = Arc::new(AtomicBool::new(self.down.load(Ordering::Relaxed)));
        self.cut.lock().push(is_cut.clone());
        let notes = self.notes.clone();
        notes.note(format!("{real} is reached through {address}"));
        tokio::spawn(async move {
            let mut backs: HashMap<SocketAddr, Arc<UdpSocket>> = HashMap::new();
            let mut packet = [0; 2048];
            while let Some((size, from)) = notes.next("there", &socket, &mut packet).await {
                if is_cut.load(Ordering::Relaxed) {
                    continue;
                }
                if let Entry::Vacant(place) = backs.entry(from) {
                    let back = Arc::new(UdpSocket::bind(here).await.unwrap());
                    let (answers, front, is_cut) = (back.clone(), socket.clone(), is_cut.clone());
                    let notes = notes.clone();
                    tokio::spawn(async move {
                        let mut packet = [0; 2048];
                        while let Some((size, _)) = notes.next("back", &answers, &mut packet).await
                        {
                            if !is_cut.load(Ordering::Relaxed) {
                                let sent = front.send_to(&packet[..size], from).await;
                                notes.sent("back", sent);
                            }
                        }
                    });
                    place.insert(back);
                }
                let sent = backs[&from].send_to(&packet[..size], real).await;
                notes.sent("there", sent);
            }
        });
        address
    }

    /// What the other side gets to read. Only the offering side's addresses do, and each
    /// under another name: the rest is found through them.
    pub async fn carry(&self, offers: bool, signal: PeerSignal) -> Option<PeerSignal> {
        let PeerSignal::Candidate { mut candidate } = signal else {
            return Some(signal);
        };
        let mut words: Vec<String> = candidate.candidate.split(' ').map(Into::into).collect();
        if !offers || !words[2].eq_ignore_ascii_case("udp") || words[4].contains(':') {
            return None;
        }
        let real = format!("{}:{}", words[4], words[5]).parse().unwrap();
        let stand_in = self.stand_in_for(real).await;
        words[4] = stand_in.ip().to_string();
        words[5] = stand_in.port().to_string();
        candidate.candidate = words.join(" ");
        Some(PeerSignal::Candidate { candidate })
    }
}
