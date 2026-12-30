//! Whether a member who speaks cannot be heard, though the connection stands.
//!
//! The rules of `voiceMediaStalled` and of `VoiceQualityController` in the browser. Lost and
//! late packets are the decoder's to deal with; only a decoder that gives nothing is a stall.

use std::{collections::HashMap, time::Duration};

use libwebrtc::stats::{IceCandidatePairState, RtcStats};
use tokio::time::Instant;

use crate::recovery::History;

/// How often a connection is looked at.
pub const EVERY: Duration = Duration::from_secs(4);
const COOLDOWN: Duration = Duration::from_secs(15);
/// Half a second of nothing but filling in.
const SILENCE: u64 = 24_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counters {
    pub received: u64,
    /// Samples the decoder gave, whatever they were made of.
    pub emitted: u64,
    /// Samples of silence it made up.
    pub silent: u64,
}

pub struct Stream {
    pub id: String,
    pub track: String,
    pub counters: Counters,
}

pub struct Look<'a> {
    pub at: Instant,
    pub is_connected: bool,
    pub has_route: bool,
    /// The member's own word for it.
    pub speaks: bool,
    /// The tracks that carry their microphone now.
    pub microphones: &'a [String],
    pub streams: Vec<Stream>,
    pub history: &'a History,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    Stalled,
    /// Every stream gives sound.
    Moves,
    Unclear,
}

#[derive(Default)]
pub struct Stalls {
    /// `None` before the first look.
    before: Option<HashMap<String, Counters>>,
    in_a_row: u32,
}

impl Stalls {
    pub fn look(&mut self, look: &Look) -> Heard {
        let next = look.streams.iter();
        let next = next.map(|stream| (stream.id.clone(), stream.counters));
        let Some(before) = self.before.replace(next.collect()) else {
            return Heard::Unclear;
        };
        let expects = |track: &String| look.speaks && look.microphones.contains(track);
        let mut is_stalled = look.streams.is_empty()
            && look.speaks
            && !look.microphones.is_empty()
            && look.has_route;
        let mut all_move = !look.streams.is_empty();
        for stream in &look.streams {
            let now = stream.counters;
            let same = before.get(&stream.id).filter(|last| {
                now.received >= last.received
                    && now.emitted >= last.emitted
                    && now.silent >= last.silent
            });
            let Some(last) = same else {
                all_move = false;
                continue;
            };
            let gives_nothing = now.emitted == last.emitted
                || (now.received == last.received && now.silent - last.silent >= SILENCE);
            is_stalled |= gives_nothing && expects(&stream.track);
            all_move &= now.emitted > last.emitted;
        }
        if !look.is_connected || !is_stalled {
            self.in_a_row = 0;
            return if look.is_connected && all_move {
                Heard::Moves
            } else {
                Heard::Unclear
            };
        }
        self.in_a_row += 1;
        let asked = look.history.asked_for_sound;
        let may_ask = asked.is_none_or(|asked| look.at.duration_since(asked) >= COOLDOWN);
        if self.in_a_row >= 2 && may_ask {
            self.in_a_row = 0;
            return Heard::Stalled;
        }
        Heard::Unclear
    }
}

/// The sound of a report, and whether the connection has a route that works.
pub fn read(reports: &[RtcStats]) -> (Vec<Stream>, bool) {
    let streams = reports.iter().filter_map(|report| match report {
        RtcStats::InboundRtp(inbound) if inbound.stream.kind == "audio" => Some(Stream {
            id: format!("{} {}", inbound.rtc.id, inbound.stream.ssrc),
            track: inbound.inbound.track_identifier.clone(),
            counters: Counters {
                received: inbound.received.packets_received,
                emitted: inbound.inbound.jitter_buffer_emitted_count,
                silent: inbound.inbound.silent_concealed_samples,
            },
        }),
        _ => None,
    });
    let has_route = reports.iter().any(|report| {
        matches!(report, RtcStats::CandidatePair(pair)
            if pair.candidate_pair.nominated
                && pair.candidate_pair.state == Some(IceCandidatePairState::Succeeded))
    });
    (streams.collect(), has_route)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One look every four seconds at a member who speaks.
    struct Member {
        stalls: Stalls,
        history: History,
        start: Instant,
        speaks: bool,
        connected: bool,
    }

    impl Member {
        fn new() -> Self {
            Self {
                stalls: Stalls::default(),
                history: History::default(),
                start: Instant::now(),
                speaks: true,
                connected: true,
            }
        }

        fn look(&mut self, second: u64, streams: &[(&str, Counters)]) -> Heard {
            let now = self.start + Duration::from_secs(second);
            let heard = self.stalls.look(&Look {
                at: now,
                is_connected: self.connected,
                has_route: true,
                speaks: self.speaks,
                microphones: &["mic".into()],
                streams: streams
                    .iter()
                    .map(|(track, counters)| Stream {
                        id: format!("{track}-stream"),
                        track: (*track).into(),
                        counters: *counters,
                    })
                    .collect(),
                history: &self.history,
            });
            if heard == Heard::Stalled {
                self.history.asked_for_sound = Some(now);
            }
            heard
        }
    }

    /// So many seconds of sound have come and gone.
    fn played(seconds: u64) -> Counters {
        Counters {
            received: seconds * 50,
            emitted: seconds * 48_000,
            silent: 0,
        }
    }

    #[tokio::test]
    async fn two_looks_in_a_row_without_sound_are_a_stall_and_one_is_not() {
        let mut member = Member::new();
        assert_eq!(member.look(0, &[("mic", played(1))]), Heard::Unclear);
        assert_eq!(member.look(4, &[("mic", played(1))]), Heard::Unclear);
        assert_eq!(member.look(8, &[("mic", played(1))]), Heard::Stalled);

        let mut member = Member::new();
        member.look(0, &[("mic", played(1))]);
        member.look(4, &[("mic", played(1))]);
        assert_eq!(member.look(8, &[("mic", played(2))]), Heard::Moves);
        assert_eq!(member.look(12, &[("mic", played(2))]), Heard::Unclear);
        assert_eq!(member.look(16, &[("mic", played(2))]), Heard::Stalled);
    }

    #[tokio::test]
    async fn a_decoder_that_only_fills_in_silence_is_stalled_while_the_member_speaks() {
        let filled = |seconds: u64| Counters {
            received: 50,
            emitted: 48_000 * seconds,
            silent: 48_000 * seconds,
        };
        let mut member = Member::new();
        member.look(0, &[("mic", filled(1))]);
        member.look(4, &[("mic", filled(5))]);
        assert_eq!(member.look(8, &[("mic", filled(9))]), Heard::Stalled);
        // Packets that arrive and give no sound are one too.
        let deaf = |received| Counters {
            received,
            ..played(1)
        };
        let mut member = Member::new();
        member.look(0, &[("mic", deaf(50))]);
        member.look(4, &[("mic", deaf(250))]);
        assert_eq!(member.look(8, &[("mic", deaf(450))]), Heard::Stalled);
    }

    #[tokio::test]
    async fn whoever_is_quiet_is_not_stalled() {
        let mut member = Member::new();
        member.speaks = false;
        for second in [0, 4, 8, 12] {
            assert_ne!(member.look(second, &[("mic", played(1))]), Heard::Stalled);
        }
    }

    #[tokio::test]
    async fn a_silent_share_says_nothing_about_speech() {
        let mut member = Member::new();
        for second in [0, 4, 8, 12] {
            let streams = [("mic", played(second + 1)), ("screen", played(1))];
            assert_ne!(member.look(second, &streams), Heard::Stalled);
        }
    }

    #[tokio::test]
    async fn the_next_request_waits_fifteen_seconds_also_after_a_replacement() {
        let mut member = Member::new();
        member.look(0, &[("mic", played(1))]);
        member.look(4, &[("mic", played(1))]);
        assert_eq!(member.look(8, &[("mic", played(1))]), Heard::Stalled);
        member.stalls = Stalls::default();
        for second in [9, 13, 17, 21] {
            assert_eq!(member.look(second, &[("mic", played(1))]), Heard::Unclear);
        }
        assert_eq!(member.look(23, &[("mic", played(1))]), Heard::Stalled);
    }

    #[tokio::test]
    async fn counters_that_began_anew_are_not_compared() {
        let mut member = Member::new();
        member.look(0, &[("mic", played(9))]);
        member.look(4, &[("mic", played(9))]);
        assert_eq!(member.look(8, &[("mic", played(1))]), Heard::Unclear);
        assert_eq!(member.look(12, &[("mic", played(1))]), Heard::Unclear);
        assert_eq!(member.look(16, &[("mic", played(1))]), Heard::Stalled);
    }

    /// Nothing at all has arrived on a microphone that was agreed on.
    #[tokio::test]
    async fn speech_without_a_single_packet_needs_a_connection_that_works() {
        let mut member = Member::new();
        member.look(0, &[]);
        assert_eq!(member.look(4, &[]), Heard::Unclear);
        assert_eq!(member.look(8, &[]), Heard::Stalled);

        let mut member = Member::new();
        member.connected = false;
        for second in [0, 4, 8, 12] {
            assert_eq!(member.look(second, &[]), Heard::Unclear);
        }
    }
}
