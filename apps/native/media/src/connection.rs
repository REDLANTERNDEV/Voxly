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
    stats::RtcStats,
};
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, sleep_until},
};

use voxly_contract::signal::{
    MediaKind, PeerCandidate, PeerSignal, SignalStreamDescriptor, VoiceSignalingState,
    should_ignore_incoming_offer, should_initiate_peer_connection,
};

const DISCONNECT_GRACE: Duration = Duration::from_secs(3);
const RESTART_LIMIT: Duration = Duration::from_secs(12);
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
    /// Relay credentials expire; the next route has to use new ones.
    IceServers(Vec<IceServer>),
    Stats(oneshot::Sender<Vec<RtcStats>>),
}

pub enum Report {
    Send(PeerSignal),
    Track {
        kind: MediaKind,
        track: MediaStreamTrack,
    },
    State(PeerConnectionState),
    /// This connection is beyond a restart. `replay` and what still arrives in
    /// `queue` belong to its replacement.
    Replace {
        ask_peer: bool,
        replay: Option<PeerSignal>,
        queue: mpsc::UnboundedReceiver<Command>,
    },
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
    deadline: Option<Instant>,
    restarting: bool,
    /// Set once this connection has to go: `ask_peer` and `replay` of the report.
    replaced: Option<(bool, Option<PeerSignal>)>,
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
            deadline: None,
            restarting: false,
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
            let deadline = self
                .deadline
                .unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
            let result = tokio::select! {
                command = queue.recv() => match command {
                    Some(command) => self.command(command).await,
                    None => break,
                },
                Some(event) = self.inner.recv() => self.event(event).await,
                () = sleep_until(deadline) => self.overdue().await,
            };
            if let Err(error) = result {
                // One member's failed negotiation must not take the call down.
                log::warn!("connection step failed: {error:#}");
            }
            if let Some((ask_peer, replay)) = self.replaced.take() {
                self.pc.close();
                (self.report)(Report::Replace {
                    ask_peer,
                    replay,
                    queue,
                });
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
                (self.report)(Report::Track { kind, track });
            }
            Inner::State(state) => {
                (self.report)(Report::State(state));
                match state {
                    PeerConnectionState::Connected => {
                        self.deadline = None;
                        self.restarting = false;
                    }
                    PeerConnectionState::Failed if !self.restarting => self.restart().await?,
                    PeerConnectionState::Disconnected if self.deadline.is_none() => {
                        self.deadline = Some(Instant::now() + DISCONNECT_GRACE);
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    async fn overdue(&mut self) -> Result<()> {
        self.deadline = None;
        if self.pc.connection_state() == PeerConnectionState::Connected {
            return Ok(());
        }
        if self.restarting {
            self.replace(true, None);
            return Ok(());
        }
        self.restart().await
    }

    /// Repair the route first; replacing the connection is the last resort.
    async fn restart(&mut self) -> Result<()> {
        self.restarting = true;
        self.deadline = Some(Instant::now() + RESTART_LIMIT);
        if should_initiate_peer_connection(&self.own, &self.peer) {
            self.offer(true).await
        } else {
            self.send(PeerSignal::IceRestartRequest);
            Ok(())
        }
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
                self.replace(true, None);
                Ok(())
            }
            PeerSignal::IceRestartRequest => {
                if !should_initiate_peer_connection(&self.own, &self.peer) {
                    return Ok(());
                }
                self.resend_offer();
                if self.restarting {
                    Ok(())
                } else {
                    self.restart().await
                }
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
            self.replace(false, Some(PeerSignal::Offer { sdp, streams }));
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

    fn replace(&mut self, ask_peer: bool, replay: Option<PeerSignal>) {
        self.replaced = Some((ask_peer, replay));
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
    use super::*;

    #[test]
    fn a_restart_is_not_a_new_connection() {
        let first = "v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\na=fingerprint:sha-256 AA\r\n";
        let restarted = "v=0\r\no=- 1 3 IN IP4 127.0.0.1\r\na=fingerprint:sha-256 AA\r\n";
        let rebuilt = "v=0\r\no=- 9 2 IN IP4 127.0.0.1\r\na=fingerprint:sha-256 BB\r\n";
        assert!(!is_new_connection(first, restarted));
        assert!(is_new_connection(first, rebuilt));
    }
}
