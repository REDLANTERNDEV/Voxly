//! One connection to one other member.
//!
//! Each connection is a task that takes one thing from its queue at a time, so an
//! offer, an answer and a change of tracks can never overlap. The browser client
//! has to re-check its state after every wait; here there is nobody to race.

use std::{collections::HashMap, time::Duration};

use anyhow::Result;
use libwebrtc::{
    MediaType,
    ice_candidate::IceCandidate,
    media_stream_track::MediaStreamTrack,
    peer_connection::{
        AnswerOptions, BitrateSettings, OfferOptions, PeerConnection, PeerConnectionState,
        SignalingState,
    },
    peer_connection_factory::{
        ContinualGatheringPolicy, IceServer, PeerConnectionFactory, RtcConfiguration,
    },
    rtp_parameters::{DegradationPreference, RtpCodecCapability},
    rtp_transceiver::{RtpTransceiverDirection, RtpTransceiverInit},
    session_description::{SdpType, SessionDescription},
    stats::{IceCandidateType, RtcStats},
};
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, sleep_until},
};

use voxly_contract::signal::{
    MediaKind, PeerCandidate, PeerSignal, SignalStreamDescriptor, VoiceSignalingState,
    should_ignore_incoming_offer, should_initiate_peer_connection,
};

use crate::{
    recovery::{History, Link, Now, Recovery, Step},
    stalls::{self, Heard, Look, Stalls},
};

const MAX_HELD_CANDIDATES: usize = 128;

#[derive(Clone)]
pub struct LocalStream {
    pub id: String,
    pub kind: MediaKind,
    pub tracks: Vec<MediaStreamTrack>,
}

pub enum Command {
    Signal(PeerSignal),
    /// Everything this member should be sent now.
    Publish(Vec<LocalStream>),
    /// Offer once, if it falls to this side.
    Begin,
    /// The socket is back in the channel; an unanswered offer may never have arrived.
    Rejoined,
    /// Relay credentials expire. A route that may need them is renewed at once.
    IceServers(Vec<IceServer>),
    /// Whether that member says they are speaking. Without it, silence is only silence.
    Speaks(bool),
    Stats(oneshot::Sender<Vec<RtcStats>>),
}

pub enum Report {
    Send(PeerSignal),
    Track {
        kind: MediaKind,
        track: MediaStreamTrack,
    },
    Link(Link),
    /// This connection is beyond a restart. What still arrives in `queue` belongs to its
    /// replacement.
    Replace {
        replaced: Replaced,
        queue: mpsc::UnboundedReceiver<Command>,
    },
}

pub struct Replaced {
    /// The other side holds on to a connection that is gone.
    pub ask_peer: bool,
    /// For the replacement to begin with.
    pub replay: Option<PeerSignal>,
    /// How long to wait before the replacement.
    pub after: Duration,
    pub history: History,
}

enum Inner {
    Candidate(PeerCandidate),
    Track(String, MediaStreamTrack),
    State(PeerConnectionState),
}

pub struct Connection {
    own: String,
    peer: String,
    pc: PeerConnection,
    inner: mpsc::UnboundedReceiver<Inner>,
    report: Box<dyn Fn(Report) + Send + Sync>,
    video_codecs: Vec<RtpCodecCapability>,
    kinds: HashMap<String, MediaKind>,
    streams: Vec<LocalStream>,
    held: Vec<PeerCandidate>,
    ignoring_offer: bool,
    offer_wanted: bool,
    offered: bool,
    /// The offer not yet answered, and the candidates sent after it. The library
    /// only shows descriptions that have been agreed on.
    unanswered: Option<(String, Vec<PeerCandidate>)>,
    recovery: Recovery,
    link: Option<Link>,
    stalls: Stalls,
    look_at: Instant,
    speaks: bool,
    /// The tracks that brought this member's microphone.
    microphones: Vec<String>,
    /// Set once this connection has to go.
    replaced: Option<Replaced>,
}

pub fn configuration(ice_servers: Vec<IceServer>) -> RtcConfiguration {
    let mut configuration = RtcConfiguration::default();
    configuration.ice_servers = ice_servers;
    configuration.continual_gathering_policy = ContinualGatheringPolicy::GatherOnce;
    configuration
}

/// Video codecs this computer can both send and receive.
///
/// The library otherwise offers to receive whatever it can send, and then refuses
/// its own offer when it has no decoder for one of them.
fn video_codecs(factory: &PeerConnectionFactory) -> Vec<RtpCodecCapability> {
    let sent = factory.get_rtp_sender_capabilities(MediaType::Video).codecs;
    let mut codecs = factory
        .get_rtp_receiver_capabilities(MediaType::Video)
        .codecs;
    codecs.retain(|codec| {
        sent.iter().any(|other| {
            other.mime_type == codec.mime_type && other.sdp_fmtp_line == codec.sdp_fmtp_line
        })
    });
    codecs
}

impl Connection {
    pub fn spawn(
        factory: &PeerConnectionFactory,
        ice_servers: Vec<IceServer>,
        own: &str,
        peer: &str,
        streams: Vec<LocalStream>,
        history: History,
        report: impl Fn(Report) + Send + Sync + 'static,
    ) -> Result<mpsc::UnboundedSender<Command>> {
        let pc = factory.create_peer_connection(configuration(ice_servers))?;
        let (events, inner) = mpsc::unbounded_channel();
        pc.on_ice_candidate(Some(Box::new({
            let events = events.clone();
            move |candidate| {
                let _ = events.send(Inner::Candidate(PeerCandidate {
                    candidate: candidate.candidate(),
                    sdp_mid: Some(candidate.sdp_mid()),
                    sdp_m_line_index: Some(candidate.sdp_mline_index()),
                    username_fragment: None,
                }));
            }
        })));
        pc.on_track(Some(Box::new({
            let events = events.clone();
            move |event| {
                let stream = event
                    .streams
                    .first()
                    .map(|stream| stream.id())
                    .unwrap_or_default();
                let _ = events.send(Inner::Track(stream, event.track));
            }
        })));
        pc.on_connection_state_change(Some(Box::new(move |state| {
            let _ = events.send(Inner::State(state));
        })));

        let connection = Self {
            own: own.into(),
            peer: peer.into(),
            pc,
            inner,
            report: Box::new(report),
            video_codecs: video_codecs(factory),
            kinds: HashMap::new(),
            streams: Vec::new(),
            held: Vec::new(),
            ignoring_offer: false,
            offer_wanted: false,
            offered: false,
            unanswered: None,
            recovery: Recovery::new(Instant::now(), history),
            link: None,
            stalls: Stalls::default(),
            look_at: Instant::now() + stalls::EVERY,
            speaks: false,
            microphones: Vec::new(),
            replaced: None,
        };
        let (commands, queue) = mpsc::unbounded_channel();
        tokio::spawn(connection.run(streams, queue));
        Ok(commands)
    }

    async fn run(mut self, streams: Vec<LocalStream>, mut queue: mpsc::UnboundedReceiver<Command>) {
        // In place before the first offer arrives, so the answer can carry them.
        if let Err(error) = self.sync_tracks(streams) {
            log::warn!("could not prepare the tracks: {error:#}");
        }
        loop {
            let link = self.recovery.link();
            if self.replaced.is_none() && self.link.replace(link) != Some(link) {
                (self.report)(Report::Link(link));
            }
            let deadline = self.recovery.wake();
            let result = tokio::select! {
                command = queue.recv() => match command {
                    Some(command) => self.command(command).await,
                    None => break,
                },
                Some(event) = self.inner.recv() => self.event(event).await,
                () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                    self.overdue().await
                }
                () = sleep_until(self.look_at) => self.look().await,
            };
            if let Err(error) = result {
                // One member's failed negotiation must not take the call down.
                log::warn!("connection step failed: {error:#}");
            }
            if let Some(replaced) = self.replaced.take() {
                self.pc.close();
                (self.report)(Report::Replace { replaced, queue });
                return;
            }
        }
        self.pc.close();
    }

    async fn command(&mut self, command: Command) -> Result<()> {
        match command {
            Command::Signal(signal) => self.signal(signal).await,
            Command::Publish(streams) => {
                self.sync_tracks(streams)?;
                self.offer(false).await
            }
            Command::Begin => {
                if self.offered || !should_initiate_peer_connection(&self.own, &self.peer) {
                    return Ok(());
                }
                self.offer(false).await
            }
            Command::Rejoined => {
                self.resend_offer();
                Ok(())
            }
            Command::IceServers(ice_servers) => {
                self.pc.set_configuration(configuration(ice_servers))?;
                // A connection on its way, or under repair, takes them as it is.
                if !self.is_connected() || self.is_direct().await {
                    return Ok(());
                }
                let route = self.route();
                let step = self.recovery.renew(&self.now(route.as_deref()));
                self.take(step).await
            }
            Command::Speaks(speaks) => {
                self.speaks = speaks;
                Ok(())
            }
            Command::Stats(answer) => {
                let _ = answer.send(self.pc.get_stats().await.unwrap_or_default());
                Ok(())
            }
        }
    }

    async fn event(&mut self, event: Inner) -> Result<()> {
        match event {
            // An empty one only says that gathering ended.
            Inner::Candidate(candidate) if candidate.candidate.is_empty() => {}
            Inner::Candidate(candidate) => {
                if let Some((_, candidates)) = &mut self.unanswered {
                    candidates.push(candidate.clone());
                }
                self.send(PeerSignal::Candidate { candidate });
            }
            Inner::Track(stream, track) => {
                let kind = self.kinds.get(&stream).copied().unwrap_or(match track {
                    MediaStreamTrack::Audio(_) => MediaKind::Audio,
                    MediaStreamTrack::Video(_) => MediaKind::Camera,
                });
                if kind == MediaKind::Audio {
                    self.microphones.push(track.id());
                }
                (self.report)(Report::Track { kind, track });
            }
            Inner::State(PeerConnectionState::Connected) => {
                let route = self.route();
                self.recovery.connected(&self.now(route.as_deref()));
            }
            Inner::State(PeerConnectionState::Disconnected) => self.recovery.lost(Instant::now()),
            Inner::State(PeerConnectionState::Failed) => {
                let step = self.recovery.failed();
                self.take(Some(step)).await?;
            }
            Inner::State(_) => {}
        }
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.pc.connection_state() == PeerConnectionState::Connected
    }

    /// The name of the route on this side. A restart gives it another.
    fn route(&self) -> Option<String> {
        let agreed = self.pc.current_local_description()?.to_string();
        line(&agreed, "a=ice-ufrag:").map(Into::into)
    }

    fn now<'a>(&self, route: Option<&'a str>) -> Now<'a> {
        Now {
            at: Instant::now(),
            is_connected: self.is_connected(),
            route,
        }
    }

    async fn overdue(&mut self) -> Result<()> {
        let route = self.route();
        let step = self.recovery.due(&self.now(route.as_deref()));
        self.take(step).await
    }

    async fn take(&mut self, step: Option<Step>) -> Result<()> {
        match step {
            None => {}
            Some(Step::Restart) if should_initiate_peer_connection(&self.own, &self.peer) => {
                if let Err(error) = self.offer(true).await {
                    let failed = self.recovery.failed();
                    self.replace(failed, true, None);
                    return Err(error);
                }
            }
            // Only the side that offers can restart; asking it to rebuild would end a
            // connection it may already be repairing.
            Some(Step::Restart) => self.send(PeerSignal::IceRestartRequest),
            Some(Step::AskForSound) => self.send(PeerSignal::RecoveryRequest),
            Some(step @ Step::Replace { .. }) => self.replace(step, true, None),
        }
        Ok(())
    }

    /// Whether the route runs from one computer to the other. One that cannot be told
    /// may need a relay: losing it would be heard, and renewing it is not.
    async fn is_direct(&self) -> bool {
        let reports = self.pc.get_stats().await.unwrap_or_default();
        is_direct(&reports)
    }

    async fn look(&mut self) -> Result<()> {
        self.look_at = Instant::now() + stalls::EVERY;
        if !self.is_connected() {
            self.stalls = Stalls::default();
            return Ok(());
        }
        let reports = self.pc.get_stats().await?;
        let receiving = self.pc.transceivers().into_iter().filter(|transceiver| {
            matches!(
                transceiver.current_direction(),
                Some(RtpTransceiverDirection::SendRecv | RtpTransceiverDirection::RecvOnly)
            )
        });
        let receiving: Vec<String> = receiving
            .filter_map(|transceiver| Some(transceiver.receiver().track()?.id()))
            .collect();
        self.microphones.retain(|track| receiving.contains(track));
        let (mut streams, has_route) = stalls::read(&reports);
        // The numbers of a share that ended stay in the report.
        streams.retain(|stream| receiving.contains(&stream.track));
        let heard = self.stalls.look(&Look {
            at: Instant::now(),
            is_connected: self.is_connected(),
            has_route,
            speaks: self.speaks,
            microphones: &self.microphones,
            streams,
            history: &self.recovery.history(),
        });
        match heard {
            Heard::Stalled => {
                log::info!("a member who speaks is not heard");
                let step = self.recovery.stalled(Instant::now());
                self.take(step).await?;
            }
            Heard::Moves => self.recovery.sound_moves(),
            Heard::Unclear => {}
        }
        Ok(())
    }

    async fn signal(&mut self, signal: PeerSignal) -> Result<()> {
        match signal {
            PeerSignal::Offer { sdp, streams } => self.take_offer(sdp, streams).await,
            PeerSignal::Answer { sdp, streams } => {
                // A resent offer can be answered twice; the second has nothing to apply.
                if self.pc.signaling_state() != SignalingState::HaveLocalOffer {
                    return Ok(());
                }
                self.ignoring_offer = false;
                self.unanswered = None;
                self.remember(streams);
                self.pc
                    .set_remote_description(SessionDescription::parse(&sdp, SdpType::Answer)?)
                    .await?;
                self.settled().await
            }
            PeerSignal::Candidate { candidate } => {
                if self.ignoring_offer || candidate.candidate.is_empty() {
                    return Ok(());
                }
                if self.pc.current_remote_description().is_none()
                    && self.pc.signaling_state() != SignalingState::HaveRemoteOffer
                {
                    if self.held.len() < MAX_HELD_CANDIDATES {
                        self.held.push(candidate);
                    }
                    return Ok(());
                }
                self.add_candidate(candidate).await;
                Ok(())
            }
            PeerSignal::RecoveryRequest => {
                // Their decoder has stalled on a route that may look fine, so only a
                // new connection helps. The one that offers starts it.
                let step = self.recovery.failed();
                self.take(Some(step)).await
            }
            PeerSignal::IceRestartRequest => {
                if !should_initiate_peer_connection(&self.own, &self.peer) {
                    return Ok(());
                }
                self.resend_offer();
                let step = self.recovery.asked(Instant::now());
                self.take(step).await
            }
        }
    }

    async fn take_offer(
        &mut self,
        sdp: String,
        streams: Vec<SignalStreamDescriptor>,
    ) -> Result<()> {
        if let Some(current) = self.pc.current_remote_description()
            && is_new_connection(&current.to_string(), &sdp)
        {
            let step = Step::Replace {
                after: Duration::ZERO,
                history: self.recovery.history(),
            };
            self.replace(step, false, Some(PeerSignal::Offer { sdp, streams }));
            return Ok(());
        }
        self.remember(streams);
        let state = self.pc.signaling_state();
        // An own offer is made and set in one step of this task, so none is ever
        // half made when another arrives.
        if should_ignore_incoming_offer(&self.own, &self.peer, on_the_wire(state), false) {
            self.ignoring_offer = true;
            self.held.clear();
            return Ok(());
        }
        if state != SignalingState::Stable {
            self.pc
                .set_local_description(SessionDescription::parse("", SdpType::Rollback)?)
                .await?;
            self.unanswered = None;
            // What that offer was for still has to be said.
            self.offer_wanted = true;
        }
        self.ignoring_offer = false;
        self.pc
            .set_remote_description(SessionDescription::parse(&sdp, SdpType::Offer)?)
            .await?;
        self.flush_candidates().await;
        self.prefer_video_codecs()?;
        let answer = self.pc.create_answer(AnswerOptions::default()).await?;
        let sdp = answer.to_string();
        self.pc.set_local_description(answer).await?;
        self.offered = true;
        let streams = self.descriptors();
        self.send(PeerSignal::Answer { sdp, streams });
        self.settled().await
    }

    async fn settled(&mut self) -> Result<()> {
        self.flush_candidates().await;
        self.limit_senders();
        if std::mem::take(&mut self.offer_wanted) {
            self.offer(false).await?;
        }
        Ok(())
    }

    async fn offer(&mut self, ice_restart: bool) -> Result<()> {
        if self.pc.signaling_state() != SignalingState::Stable {
            self.offer_wanted = true;
            if ice_restart {
                self.pc.restart_ice();
            }
            return Ok(());
        }
        // Without a microphone there would be no audio section, and nothing for
        // the other side to answer with.
        let has_audio = self.pc.transceivers().iter().any(|transceiver| {
            matches!(
                transceiver.receiver().track(),
                Some(MediaStreamTrack::Audio(_))
            ) && transceiver.direction() != RtpTransceiverDirection::Stopped
        });
        if !has_audio {
            self.pc.add_transceiver_for_media(
                MediaType::Audio,
                RtpTransceiverInit {
                    direction: RtpTransceiverDirection::RecvOnly,
                    stream_ids: Vec::new(),
                    send_encodings: Vec::new(),
                },
            )?;
        }
        self.prefer_video_codecs()?;
        let offer = self
            .pc
            .create_offer(OfferOptions {
                ice_restart,
                offer_to_receive_audio: None,
                offer_to_receive_video: None,
            })
            .await?;
        let sdp = offer.to_string();
        self.pc.set_local_description(offer).await?;
        self.offered = true;
        self.unanswered = Some((sdp, Vec::new()));
        self.resend_offer();
        Ok(())
    }

    fn prefer_video_codecs(&self) -> Result<()> {
        for transceiver in self.pc.transceivers() {
            if matches!(
                transceiver.receiver().track(),
                Some(MediaStreamTrack::Video(_))
            ) && transceiver.direction() != RtpTransceiverDirection::Stopped
            {
                transceiver.set_codec_preferences(self.video_codecs.clone())?;
            }
        }
        Ok(())
    }

    fn sync_tracks(&mut self, streams: Vec<LocalStream>) -> Result<()> {
        let wanted: Vec<String> = streams
            .iter()
            .flat_map(|stream| stream.tracks.iter().map(MediaStreamTrack::id))
            .collect();
        for sender in self.pc.senders() {
            if let Some(track) = sender.track()
                && !wanted.contains(&track.id())
            {
                self.pc.remove_track(sender)?;
            }
        }
        let sent: Vec<String> = self
            .pc
            .senders()
            .iter()
            .filter_map(|sender| sender.track().map(|track| track.id()))
            .collect();
        for stream in &streams {
            for track in &stream.tracks {
                if !sent.contains(&track.id()) {
                    self.pc.add_track(track.clone(), &[&stream.id])?;
                }
            }
        }
        self.streams = streams;
        Ok(())
    }

    /// The limits of the browser's `high` screen profile, for every viewer alike.
    fn limit_senders(&self) {
        let Some(screen) = self
            .streams
            .iter()
            .find(|stream| stream.kind == MediaKind::Screen)
        else {
            return;
        };
        for sender in self.pc.senders() {
            let Some(MediaStreamTrack::Video(track)) = sender.track() else {
                continue;
            };
            if !screen.tracks.iter().any(|sent| sent.id() == track.id()) {
                continue;
            }
            let mut parameters = sender.parameters();
            if parameters
                .encodings
                .iter()
                .all(|encoding| encoding.max_bitrate.is_some())
            {
                continue;
            }
            for encoding in &mut parameters.encodings {
                encoding.max_bitrate = Some(3_000_000);
                encoding.max_framerate = Some(30.0);
            }
            parameters.set_degradation_preference(DegradationPreference::MaintainResolution);
            let applied = sender.set_parameters(parameters).and_then(|()| {
                self.pc.set_bitrate(BitrateSettings {
                    start_bitrate_bps: Some(1_500_000),
                    ..Default::default()
                })
            });
            if let Err(error) = applied {
                log::warn!("could not set the share's limits: {error}");
            }
        }
    }

    fn remember(&mut self, streams: Vec<SignalStreamDescriptor>) {
        self.kinds
            .extend(streams.into_iter().map(|stream| (stream.id, stream.kind)));
    }

    async fn flush_candidates(&mut self) {
        for candidate in std::mem::take(&mut self.held) {
            self.add_candidate(candidate).await;
        }
    }

    /// One left over from an ignored offer is refused; the ones behind it still count.
    async fn add_candidate(&self, candidate: PeerCandidate) {
        let parsed = IceCandidate::parse(
            candidate.sdp_mid.as_deref().unwrap_or_default(),
            candidate.sdp_m_line_index.unwrap_or_default(),
            &candidate.candidate,
        );
        if let Ok(parsed) = parsed {
            let _ = self.pc.add_ice_candidate(parsed).await;
        }
    }

    fn resend_offer(&self) {
        let Some((sdp, candidates)) = &self.unanswered else {
            return;
        };
        self.send(PeerSignal::Offer {
            sdp: sdp.clone(),
            streams: self.descriptors(),
        });
        for candidate in candidates {
            self.send(PeerSignal::Candidate {
                candidate: candidate.clone(),
            });
        }
    }

    fn descriptors(&self) -> Vec<SignalStreamDescriptor> {
        let describe = |stream: &LocalStream| SignalStreamDescriptor {
            id: stream.id.clone(),
            kind: stream.kind,
        };
        self.streams.iter().map(describe).collect()
    }

    fn send(&self, signal: PeerSignal) {
        (self.report)(Report::Send(signal));
    }

    fn replace(&mut self, step: Step, ask_peer: bool, replay: Option<PeerSignal>) {
        if let Step::Replace { after, history } = step {
            self.replaced = Some(Replaced {
                ask_peer,
                replay,
                after,
                history,
            });
        }
    }
}

fn on_the_wire(state: SignalingState) -> VoiceSignalingState {
    match state {
        SignalingState::Stable => VoiceSignalingState::Stable,
        SignalingState::HaveLocalOffer => VoiceSignalingState::HaveLocalOffer,
        SignalingState::HaveLocalPrAnswer => VoiceSignalingState::HaveLocalPranswer,
        SignalingState::HaveRemoteOffer => VoiceSignalingState::HaveRemoteOffer,
        SignalingState::HaveRemotePrAnswer => VoiceSignalingState::HaveRemotePranswer,
        SignalingState::Closed => VoiceSignalingState::Closed,
    }
}

/// Whether neither end of the route in use is a relay. `false` while nobody can tell.
fn is_direct(reports: &[RtcStats]) -> bool {
    let selected = reports.iter().find_map(|report| match report {
        RtcStats::Transport(transport) => {
            Some(transport.transport.selected_candidate_pair_id.as_str())
        }
        _ => None,
    });
    let ends = reports.iter().find_map(|report| match report {
        RtcStats::CandidatePair(pair) if Some(pair.rtc.id.as_str()) == selected => Some([
            pair.candidate_pair.local_candidate_id.as_str(),
            pair.candidate_pair.remote_candidate_id.as_str(),
        ]),
        _ => None,
    });
    let kind = |end: &str| {
        reports.iter().find_map(|report| {
            let (rtc, candidate) = match report {
                RtcStats::LocalCandidate(local) => (&local.rtc, &local.local_candidate),
                RtcStats::RemoteCandidate(remote) => (&remote.rtc, &remote.remote_candidate),
                _ => return None,
            };
            (rtc.id == end).then_some(candidate.candidate_type)?
        })
    };
    ends.is_some_and(|ends| {
        ends.map(kind)
            .iter()
            .all(|kind| kind.is_some_and(|kind| kind != IceCandidateType::Relay))
    })
}

fn line<'a>(sdp: &'a str, prefix: &str) -> Option<&'a str> {
    sdp.lines()
        .find_map(|line| line.strip_prefix(prefix))
        .map(str::trim)
}

/// Whether an offer comes from a connection built anew rather than one restarting:
/// both the session and the certificate changed. As in `apps/bot/src/mesh.ts`.
fn is_new_connection(current: &str, offered: &str) -> bool {
    let session = |sdp| line(sdp, "o=").and_then(|origin| origin.split(' ').nth(1));
    let certificate = |sdp| line(sdp, "a=fingerprint:");
    match (
        session(current),
        session(offered),
        certificate(current),
        certificate(offered),
    ) {
        (Some(old), Some(new), Some(old_key), Some(new_key)) => old != new && old_key != new_key,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use IceCandidateType::{Host, Prflx, Relay, Srflx};
    use libwebrtc::stats::{
        CandidatePairStats, LocalCandidateStats, RemoteCandidateStats, TransportStats,
    };

    use super::*;

    #[test]
    fn a_restart_is_not_a_new_connection() {
        let first = "v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\na=fingerprint:sha-256 AA\r\n";
        let restarted = "v=0\r\no=- 1 3 IN IP4 127.0.0.1\r\na=fingerprint:sha-256 AA\r\n";
        let rebuilt = "v=0\r\no=- 9 2 IN IP4 127.0.0.1\r\na=fingerprint:sha-256 BB\r\n";
        assert!(!is_new_connection(first, restarted));
        assert!(is_new_connection(first, rebuilt));
    }

    #[test]
    fn a_relay_at_either_end_makes_a_route_relayed() {
        let route = |local_kind, remote_kind| {
            let mut transport = TransportStats::default();
            transport.transport.selected_candidate_pair_id = "used".into();
            let pair = |id: &str, local: &str, remote: &str| {
                let mut pair = CandidatePairStats::default();
                pair.rtc.id = id.into();
                pair.candidate_pair.local_candidate_id = local.into();
                pair.candidate_pair.remote_candidate_id = remote.into();
                RtcStats::CandidatePair(pair)
            };
            let mut local = LocalCandidateStats::default();
            local.rtc.id = "local".into();
            local.local_candidate.candidate_type = Some(local_kind);
            let mut remote = RemoteCandidateStats::default();
            remote.rtc.id = "remote".into();
            remote.remote_candidate.candidate_type = Some(remote_kind);
            vec![
                RtcStats::Transport(transport),
                pair("tried", "gone", "remote"),
                pair("used", "local", "remote"),
                RtcStats::LocalCandidate(local),
                RtcStats::RemoteCandidate(remote),
            ]
        };
        assert!(is_direct(&route(Host, Srflx)));
        assert!(is_direct(&route(Prflx, Host)));
        assert!(!is_direct(&route(Relay, Srflx)));
        assert!(!is_direct(&route(Srflx, Relay)));
        // One that cannot be told may need new credentials.
        assert!(!is_direct(&[]));
        assert!(!is_direct(&route(Host, Srflx)[..3]));
    }
}
