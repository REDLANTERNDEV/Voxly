//! Two real connections to each other, over a route that a test can cut.

use std::{
    borrow::Cow,
    collections::{HashMap, hash_map::Entry},
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use tokio::{
    net::UdpSocket,
    sync::{mpsc, oneshot},
    time::{Instant, sleep, timeout},
};
use voxly_contract::signal::{MediaKind, PeerSignal};
use voxly_media::{
    connection::{Command, Connection, LocalStream, Replaced, Report},
    libwebrtc::{
        audio_frame::AudioFrame,
        audio_source::{AudioSourceOptions, native::NativeAudioSource},
        peer_connection_factory::{PeerConnectionFactory, native::PeerConnectionFactoryExt},
    },
    recovery::{History, Link},
    stats::summarize,
};

type Reports = mpsc::UnboundedReceiver<Report>;

/// Who offers has the lower name.
const OFFERS: &str = "a";
const ANSWERS: &str = "b";

struct Side {
    own: &'static str,
    commands: mpsc::UnboundedSender<Command>,
    reports: Reports,
}

/// A microphone that sends a tone for as long as somebody holds on to the sender.
fn microphone(factory: &PeerConnectionFactory, id: &str, sounds: bool) -> LocalStream {
    let source = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 1, 0);
    let track = factory.create_audio_track(&format!("{id}-track"), source.clone());
    if sounds {
        tokio::spawn(async move {
            let mut every = tokio::time::interval(Duration::from_millis(10));
            for block in 0_i64.. {
                every.tick().await;
                let tone = (0..480).map(|index| {
                    let time = (block * 480 + index) as f32 / 48_000.0;
                    ((time * 300.0 * std::f32::consts::TAU).sin() * 9000.0) as i16
                });
                let frame = AudioFrame {
                    data: Cow::Owned(tone.collect()),
                    sample_rate: 48_000,
                    num_channels: 1,
                    samples_per_channel: 480,
                };
                if source.capture_frame(&frame).await.is_err() {
                    return;
                }
            }
        });
    }
    LocalStream {
        id: id.into(),
        kind: MediaKind::Audio,
        tracks: vec![track.into()],
    }
}

fn side(own: &'static str, streams: Vec<LocalStream>, factory: &PeerConnectionFactory) -> Side {
    let peer = if own == OFFERS { ANSWERS } else { OFFERS };
    let (report, reports) = mpsc::unbounded_channel();
    let commands = Connection::spawn(
        factory,
        Vec::new(),
        own,
        peer,
        streams,
        History::default(),
        move |said| drop(report.send(said)),
    );
    Side {
        own,
        commands: commands.unwrap(),
        reports,
    }
}

impl Side {
    fn tell(&self, command: Command) {
        assert!(self.commands.send(command).is_ok(), "{} is gone", self.own);
    }

    async fn packets(&self) -> u64 {
        let (answer, stats) = oneshot::channel();
        self.tell(Command::Stats(answer));
        summarize("", 0.0, &stats.await.unwrap()).audio_packets
    }

    /// The next signal that is not a candidate.
    async fn next(&mut self) -> PeerSignal {
        let found = async {
            loop {
                match self.reports.recv().await.expect("the connection ended") {
                    Report::Send(PeerSignal::Candidate { .. }) => {}
                    Report::Send(signal) => return signal,
                    Report::Replace { .. } => panic!("replaced"),
                    _ => {}
                }
            }
        };
        timeout(Duration::from_secs(5), found)
            .await
            .expect("nothing was sent")
    }

    async fn says_nothing(&mut self, long: Duration) {
        assert!(
            timeout(long, self.next()).await.is_err(),
            "it said something"
        );
    }
}

/// Every packet between the two goes through here, so that a route can be lost.
#[derive(Clone, Default)]
struct Wire {
    /// The routes that exist now are dead. Later ones are not.
    cut: Arc<parking_lot::Mutex<Vec<Arc<AtomicBool>>>>,
    /// And neither is any other.
    down: Arc<AtomicBool>,
}

impl Wire {
    fn cut(&self) {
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
    async fn carry(&self, from: &str, signal: PeerSignal) -> Option<PeerSignal> {
        let PeerSignal::Candidate { mut candidate } = signal else {
            return Some(signal);
        };
        let mut words: Vec<String> = candidate.candidate.split(' ').map(Into::into).collect();
        if from != OFFERS || !words[2].eq_ignore_ascii_case("udp") || words[4].contains(':') {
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

/// What happened between the two, in order.
#[derive(Debug, PartialEq)]
enum Happened {
    Said(&'static str, &'static str),
    Link(&'static str, Link),
    Replaced(&'static str),
}

struct Pair {
    offers: Side,
    answers: Side,
    wire: Wire,
    happened: Vec<Happened>,
    replaced: Option<Replaced>,
}

impl Pair {
    fn new(sounds: [Option<bool>; 2]) -> Self {
        let factory = PeerConnectionFactory::default();
        let streams = |own: &'static str, sounds: Option<bool>| {
            let stream = sounds.map(|sounds| microphone(&factory, own, sounds));
            stream.into_iter().collect::<Vec<_>>()
        };
        let pair = Self {
            offers: side(OFFERS, streams(OFFERS, sounds[0]), &factory),
            answers: side(ANSWERS, streams(ANSWERS, sounds[1]), &factory),
            wire: Wire::default(),
            happened: Vec::new(),
            replaced: None,
        };
        pair.offers.tell(Command::Begin);
        pair.answers.tell(Command::Begin);
        pair
    }

    /// Carries what they say to each other until `done`, or for so long.
    async fn run(&mut self, limit: Duration, done: impl Fn(&Self) -> bool) -> bool {
        let end = Instant::now() + limit;
        while !done(self) {
            let (own, report) = tokio::select! {
                Some(report) = self.offers.reports.recv() => (OFFERS, report),
                Some(report) = self.answers.reports.recv() => (ANSWERS, report),
                () = tokio::time::sleep_until(end) => return false,
            };
            match report {
                Report::Send(signal) => {
                    let name = match &signal {
                        PeerSignal::Offer { .. } => "offer",
                        PeerSignal::Answer { .. } => "answer",
                        PeerSignal::Candidate { .. } => "",
                        PeerSignal::RecoveryRequest => "recovery",
                        PeerSignal::IceRestartRequest => "restart",
                    };
                    if !name.is_empty() {
                        self.happened.push(Happened::Said(own, name));
                    }
                    if let Some(signal) = self.wire.carry(own, signal).await {
                        let other = if own == OFFERS {
                            &self.answers
                        } else {
                            &self.offers
                        };
                        let _ = other.commands.send(Command::Signal(signal));
                    }
                }
                Report::Link(link) => self.happened.push(Happened::Link(own, link)),
                Report::Replace { replaced, .. } => {
                    self.happened.push(Happened::Replaced(own));
                    self.replaced = Some(replaced);
                }
                Report::Track { .. } => {}
            }
        }
        true
    }

    fn has(&self, happened: &Happened) -> bool {
        self.happened.contains(happened)
    }

    async fn connect(&mut self) {
        let up = |own| Happened::Link(own, Link::Connected);
        let both = self
            .run(Duration::from_secs(8), |pair| {
                pair.has(&up(OFFERS)) && pair.has(&up(ANSWERS))
            })
            .await;
        assert!(both, "{:?}", self.happened);
        self.happened.clear();
    }

    async fn is_heard(&mut self) -> bool {
        let before = [self.offers.packets().await, self.answers.packets().await];
        self.run(Duration::from_millis(500), |_| false).await;
        let after = [self.offers.packets().await, self.answers.packets().await];
        after[0] > before[0] + 5 && after[1] > before[1] + 5
    }
}

const SOUND: [Option<bool>; 2] = [Some(true); 2];

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_route_is_repaired_on_the_same_connection() {
    let mut pair = Pair::new(SOUND);
    pair.connect().await;
    assert!(pair.is_heard().await);
    pair.wire.cut();
    let repaired = pair
        .run(Duration::from_secs(20), |pair| {
            let last = |own| {
                let links = pair.happened.iter().filter_map(|happened| match happened {
                    Happened::Link(whose, link) if *whose == own => Some(*link),
                    _ => None,
                });
                links.collect::<Vec<_>>() == [Link::Reconnecting, Link::Connected]
            };
            last(OFFERS) && last(ANSWERS)
        })
        .await;
    assert!(repaired, "{:?}", pair.happened);
    // The side that answers can only ask, and it does not ask for a new connection.
    assert!(pair.has(&Happened::Said(ANSWERS, "restart")));
    assert!(pair.has(&Happened::Said(OFFERS, "offer")));
    assert!(!pair.has(&Happened::Said(ANSWERS, "recovery")));
    assert!(pair.is_heard().await);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_route_that_stays_lost_ends_in_a_new_connection() {
    let mut pair = Pair::new(SOUND);
    pair.connect().await;
    pair.wire.down.store(true, Ordering::Relaxed);
    pair.wire.cut();
    let replaced = pair
        .run(Duration::from_secs(30), |pair| pair.replaced.is_some())
        .await;
    assert!(replaced, "{:?}", pair.happened);
    let replaced = pair.replaced.unwrap();
    assert!(replaced.ask_peer && replaced.replay.is_none());
    assert_eq!(replaced.after, Duration::ZERO);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_who_speaks_and_is_not_heard_is_asked_for_a_new_connection() {
    // The offering side listens: only the member who sends can repair their sound.
    let mut pair = Pair::new([Some(true), Some(false)]);
    pair.connect().await;
    pair.offers.tell(Command::Speaks(true));
    pair.answers.tell(Command::Speaks(true));
    let replaced = pair
        .run(Duration::from_secs(16), |pair| {
            pair.has(&Happened::Replaced(ANSWERS))
        })
        .await;
    assert!(replaced, "{:?}", pair.happened);
    assert!(pair.has(&Happened::Said(OFFERS, "recovery")));
    assert!(
        !pair.has(&Happened::Said(ANSWERS, "recovery")),
        "that one is heard"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn both_may_change_what_they_send_at_once() {
    let mut pair = Pair::new([None, None]);
    pair.connect().await;
    let factory = PeerConnectionFactory::default();
    for side in [&pair.offers, &pair.answers] {
        let stream = microphone(&factory, side.own, true);
        side.tell(Command::Publish(vec![stream]));
    }
    // Neither knows of the other's offer yet: nothing is carried until both have one.
    sleep(Duration::from_millis(300)).await;
    pair.run(Duration::from_secs(2), |_| false).await;
    assert!(pair.has(&Happened::Said(OFFERS, "offer")));
    assert!(pair.has(&Happened::Said(ANSWERS, "offer")));
    assert!(pair.is_heard().await, "{:?}", pair.happened);
}

/// Whoever joined without a microphone still has to be offered a place for sound.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_sends_nothing_still_hears() {
    let mut pair = Pair::new([None, Some(true)]);
    pair.connect().await;
    let before = pair.offers.packets().await;
    pair.run(Duration::from_millis(500), |_| false).await;
    assert!(pair.offers.packets().await > before + 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn new_credentials_leave_a_route_without_a_relay_alone() {
    let mut pair = Pair::new(SOUND);
    pair.connect().await;
    pair.offers.tell(Command::IceServers(Vec::new()));
    pair.answers.tell(Command::IceServers(Vec::new()));
    pair.run(Duration::from_secs(1), |_| false).await;
    assert_eq!(pair.happened, []);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_offer_nobody_answered_is_said_again_after_the_return_and_when_asked() {
    let factory = PeerConnectionFactory::default();
    let mut offers = side(OFFERS, vec![microphone(&factory, "m", true)], &factory);
    offers.tell(Command::Begin);
    let first = offers.next().await;
    assert!(matches!(first, PeerSignal::Offer { .. }));
    offers.tell(Command::Begin);
    offers.says_nothing(Duration::from_millis(300)).await;
    offers.tell(Command::Rejoined);
    assert_eq!(offers.next().await, first);
    offers.tell(Command::Signal(PeerSignal::IceRestartRequest));
    assert_eq!(offers.next().await, first);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_side_that_offers_restarts_when_asked() {
    let factory = PeerConnectionFactory::default();
    let mut answers = side(ANSWERS, Vec::new(), &factory);
    answers.tell(Command::Begin);
    answers.tell(Command::Signal(PeerSignal::IceRestartRequest));
    answers.says_nothing(Duration::from_millis(500)).await;

    let mut pair = Pair::new(SOUND);
    pair.connect().await;
    pair.offers
        .tell(Command::Signal(PeerSignal::IceRestartRequest));
    pair.run(Duration::from_secs(2), |_| false).await;
    let said: Vec<_> = pair
        .happened
        .iter()
        .filter(|happened| matches!(happened, Happened::Said(..)))
        .collect();
    let restarted = [
        Happened::Said(OFFERS, "offer"),
        Happened::Said(ANSWERS, "answer"),
    ];
    assert_eq!(said, restarted.iter().collect::<Vec<_>>());
    assert!(pair.is_heard().await);
}

/// An offer that was said twice is answered twice.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_answer_changes_nothing() {
    let factory = PeerConnectionFactory::default();
    let mut offers = side(OFFERS, vec![microphone(&factory, "m", true)], &factory);
    let mut answers = side(ANSWERS, vec![microphone(&factory, "n", true)], &factory);
    offers.tell(Command::Begin);
    let offer = offers.next().await;
    answers.tell(Command::Signal(offer));
    let answer = answers.next().await;
    offers.tell(Command::Signal(answer.clone()));
    offers.tell(Command::Signal(answer));
    offers.says_nothing(Duration::from_millis(300)).await;
    // Nothing is left waiting, so there is nothing to say again.
    offers.tell(Command::Rejoined);
    offers.says_nothing(Duration::from_millis(300)).await;
}

/// The offer may have been about a microphone and not about the route.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_offer_does_not_take_the_place_of_the_restart_that_was_asked_for() {
    let mut pair = Pair::new([None, None]);
    pair.connect().await;
    let name_of = |signal: &PeerSignal| match signal {
        PeerSignal::Offer { sdp, .. } => {
            let name = sdp.lines().find(|line| line.starts_with("a=ice-ufrag:"));
            name.unwrap().to_owned()
        }
        other => panic!("{other:?}"),
    };
    let stream = microphone(&PeerConnectionFactory::default(), "late", true);
    pair.offers.tell(Command::Publish(vec![stream]));
    let lost = pair.offers.next().await;
    pair.offers
        .tell(Command::Signal(PeerSignal::IceRestartRequest));
    let again = pair.offers.next().await;
    assert_eq!(again, lost);
    pair.answers.tell(Command::Signal(again));
    let answer = pair.answers.next().await;
    pair.offers.tell(Command::Signal(answer));
    let restart = pair.offers.next().await;
    assert_ne!(name_of(&restart), name_of(&lost));
}
