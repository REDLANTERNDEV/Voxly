//! Signals between two peers, and the rules both must answer the same way.
//!
//! The offer rules are ported from `packages/shared/src/index.ts`, and
//! `is_new_connection` from `apps/bot/src/mesh.ts`. Ids compare as strings throughout.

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

fn line<'a>(sdp: &'a str, prefix: &str) -> Option<&'a str> {
    sdp.lines()
        .find_map(|line| line.strip_prefix(prefix))
        .map(str::trim)
}

/// Whether an offer comes from a connection built anew rather than one restarting:
/// both the session and the certificate changed.
pub fn is_new_connection(current: &str, offered: &str) -> bool {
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

    #[test]
    fn a_restart_is_not_a_new_connection() {
        let first = "v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\na=fingerprint:sha-256 AA\r\n";
        let restarted = "v=0\r\no=- 1 3 IN IP4 127.0.0.1\r\na=fingerprint:sha-256 AA\r\n";
        let rebuilt = "v=0\r\no=- 9 2 IN IP4 127.0.0.1\r\na=fingerprint:sha-256 BB\r\n";
        assert!(!is_new_connection(first, restarted));
        assert!(is_new_connection(first, rebuilt));
    }
}
