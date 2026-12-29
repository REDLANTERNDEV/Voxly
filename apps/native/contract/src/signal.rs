//! Signals between two peers, and the rules both must answer the same way.
//!
//! Ported from `packages/shared/src/index.ts`. Ids compare as strings throughout.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Audio,
    Camera,
    Screen,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StreamDescriptor {
    pub id: String,
    pub kind: MediaKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub candidate: String,
    #[serde(default)]
    pub sdp_mid: Option<String>,
    #[serde(default, rename = "sdpMLineIndex")]
    pub sdp_m_line_index: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Signal {
    Offer {
        sdp: String,
        #[serde(default)]
        streams: Vec<StreamDescriptor>,
    },
    Answer {
        sdp: String,
        #[serde(default)]
        streams: Vec<StreamDescriptor>,
    },
    Candidate {
        candidate: Candidate,
    },
    RecoveryRequest,
    IceRestartRequest,
}

/// Exactly one of the two offers first.
pub fn offers_first(own: &str, peer: &str) -> bool {
    own < peer
}

/// When both offered at once, whether this side's offer stands and the other's is dropped.
pub fn ignores_colliding_offer(own: &str, peer: &str) -> bool {
    own < peer
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn signals_match_the_wire() {
        let cases = [
            (
                Signal::Offer {
                    sdp: "v=0".into(),
                    streams: vec![StreamDescriptor {
                        id: "s".into(),
                        kind: MediaKind::Screen,
                    }],
                },
                json!({ "type": "offer", "sdp": "v=0", "streams": [{ "id": "s", "kind": "screen" }] }),
            ),
            (
                Signal::RecoveryRequest,
                json!({ "type": "recovery-request" }),
            ),
            (
                Signal::IceRestartRequest,
                json!({ "type": "ice-restart-request" }),
            ),
            (
                Signal::Candidate {
                    candidate: Candidate {
                        candidate: "candidate:1".into(),
                        sdp_mid: Some("0".into()),
                        sdp_m_line_index: Some(0),
                    },
                },
                json!({ "type": "candidate", "candidate": { "candidate": "candidate:1", "sdpMid": "0", "sdpMLineIndex": 0 } }),
            ),
        ];
        for (signal, wire) in cases {
            assert_eq!(serde_json::to_value(&signal).unwrap(), wire);
            assert_eq!(serde_json::from_value::<Signal>(wire).unwrap(), signal);
        }
        // A browser names more in a candidate than this side reads.
        assert!(serde_json::from_value::<Signal>(json!({
            "type": "candidate",
            "candidate": { "candidate": "candidate:1", "sdpMid": "0", "sdpMLineIndex": 0, "usernameFragment": "x" }
        }))
        .is_ok());
    }

    #[test]
    fn exactly_one_side_offers_and_wins_a_collision() {
        assert!(offers_first("a", "b") && !offers_first("b", "a"));
        assert!(ignores_colliding_offer("a", "b") && !ignores_colliding_offer("b", "a"));
    }
}
