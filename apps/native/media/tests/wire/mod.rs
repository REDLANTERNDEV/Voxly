//! The way between two connections on this computer.
#![allow(dead_code)]

use std::{
    collections::{HashMap, hash_map::Entry},
    net::SocketAddr,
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
}

impl Wire {
    pub fn cut(&self) {
        for route in self.cut.lock().drain(..) {
            route.store(true, Ordering::Relaxed);
        }
    }

    /// Another address for whoever listens at `real`.
    async fn stand_in_for(&self, real: SocketAddr) -> SocketAddr {
        // A firewall may stop what comes to a program from outside, and this is not.
        let here = "127.0.0.1:0";
        let socket = Arc::new(UdpSocket::bind(here).await.unwrap());
        let address = socket.local_addr().unwrap();
        let is_cut = Arc::new(AtomicBool::new(self.down.load(Ordering::Relaxed)));
        self.cut.lock().push(is_cut.clone());
        tokio::spawn(async move {
            let mut backs: HashMap<SocketAddr, Arc<UdpSocket>> = HashMap::new();
            let mut packet = [0; 2048];
            while let Ok((size, from)) = socket.recv_from(&mut packet).await {
                if is_cut.load(Ordering::Relaxed) {
                    continue;
                }
                if let Entry::Vacant(place) = backs.entry(from) {
                    let back = Arc::new(UdpSocket::bind(here).await.unwrap());
                    let (answers, front, is_cut) = (back.clone(), socket.clone(), is_cut.clone());
                    tokio::spawn(async move {
                        let mut packet = [0; 2048];
                        while let Ok((size, _)) = answers.recv_from(&mut packet).await {
                            if !is_cut.load(Ordering::Relaxed) {
                                let _ = front.send_to(&packet[..size], from).await;
                            }
                        }
                    });
                    place.insert(back);
                }
                let _ = backs[&from].send_to(&packet[..size], real).await;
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
