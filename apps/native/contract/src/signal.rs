//! Signals between two peers, and the rules both must answer the same way.
//!
//! Ported from `packages/shared/src/index.ts`. Ids compare as strings throughout.

use serde::{Deserialize, Serialize};

use crate::voice::VisualMediaKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Audio,
    Camera,
    Screen,
}

impl From<VisualMediaKind> for MediaKind {
    fn from(kind: VisualMediaKind) -> Self {
        match kind {
            VisualMediaKind::Camera => Self::Camera,
            VisualMediaKind::Screen => Self::Screen,
        }
    }
}

impl MediaKind {
    /// `None` for a microphone, which nobody has to ask for.
    pub fn visual(self) -> Option<VisualMediaKind> {
        match self {
            Self::Audio => None,
            Self::Camera => Some(VisualMediaKind::Camera),
            Self::Screen => Some(VisualMediaKind::Screen),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SignalStreamDescriptor {
    pub id: String,
    pub kind: MediaKind,
}

/// One route to the sender. A candidate without text only says there are no more.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PeerCandidate {
    #[serde(default)]
    pub candidate: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sdp_mid: Option<String>,
    #[serde(rename = "sdpMLineIndex", skip_serializing_if = "Option::is_none")]
    pub sdp_m_line_index: Option<i32>,
    /// Also in the candidate's own text, which is where libwebrtc reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username_fragment: Option<String>,
}

/// `PeerSignal` in `packages/shared`. To the server a signal is opaque.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PeerSignal {
    Offer {
        sdp: String,
        #[serde(default)]
        streams: Vec<SignalStreamDescriptor>,
    },
    Answer {
        sdp: String,
        #[serde(default)]
        streams: Vec<SignalStreamDescriptor>,
    },
    Candidate {
        candidate: PeerCandidate,
    },
    RecoveryRequest,
    IceRestartRequest,
}

/// How far an offer and its answer have got.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum VoiceSignalingState {
    Stable,
    HaveLocalOffer,
    HaveRemoteOffer,
    HaveLocalPranswer,
    HaveRemotePranswer,
    Closed,
}

/// As JavaScript orders strings, by UTF-16 unit. Bytes give another order past U+FFFF.
fn comes_before(own: &str, peer: &str) -> bool {
    own.encode_utf16().lt(peer.encode_utf16())
}

/// Exactly one of the two offers first.
pub fn should_initiate_peer_connection(own: &str, peer: &str) -> bool {
    comes_before(own, peer)
}

/// When both offered at once, whether this side's offer stands and the other's is
/// dropped. `making_offer` covers the time before the state shows an own offer.
pub fn should_ignore_incoming_offer(
    own: &str,
    peer: &str,
    state: VoiceSignalingState,
    making_offer: bool,
) -> bool {
    let collides = making_offer || state != VoiceSignalingState::Stable;
    let polite = comes_before(peer, own);
    collides && !polite
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn signals_match_the_wire() {
        let cases = [
            (
                PeerSignal::Offer {
                    sdp: "v=0".into(),
                    streams: vec![SignalStreamDescriptor {
                        id: "s".into(),
                        kind: MediaKind::Screen,
                    }],
                },
                json!({ "type": "offer", "sdp": "v=0", "streams": [{ "id": "s", "kind": "screen" }] }),
            ),
            (
                PeerSignal::RecoveryRequest,
                json!({ "type": "recovery-request" }),
            ),
            (
                PeerSignal::IceRestartRequest,
                json!({ "type": "ice-restart-request" }),
            ),
            (
                PeerSignal::Candidate {
                    candidate: PeerCandidate {
                        candidate: "candidate:1".into(),
                        sdp_mid: Some("0".into()),
                        sdp_m_line_index: Some(0),
                        username_fragment: None,
                    },
                },
                json!({ "type": "candidate", "candidate": { "candidate": "candidate:1", "sdpMid": "0", "sdpMLineIndex": 0 } }),
            ),
        ];
        for (signal, wire) in cases {
            assert_eq!(serde_json::to_value(&signal).unwrap(), wire);
            assert_eq!(serde_json::from_value::<PeerSignal>(wire).unwrap(), signal);
        }
        // A browser names more in a candidate than this side reads.
        assert!(serde_json::from_value::<PeerSignal>(json!({
            "type": "candidate",
            "candidate": { "candidate": "candidate:1", "sdpMid": "0", "sdpMLineIndex": 0, "usernameFragment": "x" }
        }))
        .is_ok());
    }

    #[test]
    fn exactly_one_side_offers_and_wins_a_collision() {
        let ignores =
            |own, peer| should_ignore_incoming_offer(own, peer, VoiceSignalingState::Stable, true);
        assert!(should_initiate_peer_connection("a", "b"));
        assert!(!should_initiate_peer_connection("b", "a"));
        assert!(ignores("a", "b") && !ignores("b", "a"));
    }
}
