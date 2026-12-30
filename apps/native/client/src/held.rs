//! What one connection wanted to say while the server took no signals from this side.

use voxly_contract::signal::PeerSignal;

const MAX_SIGNALS: usize = 256;

#[derive(Default)]
pub struct Held {
    /// Nobody else's connection can use them, not even the next one to the same member.
    generation: u64,
    signals: Vec<PeerSignal>,
    /// An offer is out that nobody has seen. The connection says it again by itself, after
    /// what is kept here, and what belongs to it.
    offering: bool,
}

impl Held {
    pub fn keep(&mut self, generation: u64, signal: PeerSignal) {
        if self.generation != generation {
            *self = Self {
                generation,
                ..Self::default()
            };
        }
        match signal {
            // An answer from before it is still waited for.
            PeerSignal::Offer { .. } => self.offering = true,
            PeerSignal::Candidate { .. } if self.offering => {}
            // Whatever else was to be said is about a connection that has to go.
            PeerSignal::RecoveryRequest => self.signals = vec![signal],
            PeerSignal::IceRestartRequest if self.signals.contains(&signal) => {}
            _ if self.signals.len() < MAX_SIGNALS => {
                if matches!(signal, PeerSignal::Answer { .. }) {
                    self.offering = false;
                }
                self.signals.push(signal);
            }
            _ => {}
        }
    }

    pub fn of(self, generation: u64) -> Vec<PeerSignal> {
        if self.generation == generation {
            self.signals
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use voxly_contract::signal::PeerCandidate;

    use super::*;

    fn offer() -> PeerSignal {
        PeerSignal::Offer {
            sdp: "offer".into(),
            streams: Vec::new(),
        }
    }

    fn answer() -> PeerSignal {
        PeerSignal::Answer {
            sdp: "answer".into(),
            streams: Vec::new(),
        }
    }

    fn candidate(name: &str) -> PeerSignal {
        PeerSignal::Candidate {
            candidate: PeerCandidate {
                candidate: name.into(),
                ..PeerCandidate::default()
            },
        }
    }

    fn kept(signals: impl IntoIterator<Item = PeerSignal>) -> Vec<PeerSignal> {
        let mut held = Held::default();
        for signal in signals {
            held.keep(1, signal);
        }
        held.of(1)
    }

    #[test]
    fn an_offer_and_its_candidates_are_left_to_the_connection() {
        assert_eq!(kept([offer(), candidate("a"), offer()]), []);
        // Offers crossed, and this one gave way.
        let theirs = [answer(), candidate("b")];
        let all = [offer(), candidate("a")].into_iter().chain(theirs.clone());
        assert_eq!(kept(all), theirs);
    }

    #[test]
    fn an_offer_does_not_take_the_place_of_the_answer_before_it() {
        let answered = [answer(), candidate("a")];
        let all = answered
            .clone()
            .into_iter()
            .chain([offer(), candidate("b")]);
        assert_eq!(kept(all), answered);
    }

    #[test]
    fn a_request_is_kept_once_and_a_new_connection_makes_the_rest_pointless() {
        let restart = PeerSignal::IceRestartRequest;
        assert_eq!(
            kept([restart.clone(), restart.clone()]),
            std::slice::from_ref(&restart)
        );
        let anew = PeerSignal::RecoveryRequest;
        assert_eq!(kept([answer(), restart, anew.clone()]), [anew]);
    }

    #[test]
    fn only_the_same_connection_says_it() {
        let mut held = Held::default();
        held.keep(1, answer());
        held.keep(2, PeerSignal::IceRestartRequest);
        assert_eq!(held.of(2), [PeerSignal::IceRestartRequest]);
        let mut held = Held::default();
        held.keep(1, answer());
        assert_eq!(held.of(2), []);
    }
}
