//! When to repair a connection, when to replace it, and when to leave it alone.
//!
//! The rules of `voicePeerRecovery.ts` and of `recoverPeer` in the browser. It has no clock
//! of its own, so that a test can give it one.

use std::time::Duration;

use tokio::time::Instant;

/// A route often returns by itself.
const GRACE: Duration = Duration::from_secs(3);
/// For a new connection and for each repair.
const LIMIT: Duration = Duration::from_secs(10);
/// Before each replacement in a row.
const PAUSES: [Duration; 4] = [
    Duration::ZERO,
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
];

/// What a connection leaves to the one that replaces it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct History {
    /// Replacements since it last worked.
    failures: usize,
    /// When its sound was last asked for anew.
    pub asked_for_sound: Option<Instant>,
}

/// How a connection looks to the member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Connecting,
    Connected,
    Reconnecting,
}

#[derive(Clone, Debug, PartialEq)]
enum Reason {
    Route,
    /// The route may look fine all the while.
    Sound,
    /// The route still works, so only a new name on it shows that it was renewed.
    Credentials {
        old: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    Connecting,
    Stable,
    Grace,
    Repairing(Reason),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// A new route on the same connection.
    Restart,
    /// Only the member who sends can repair their sound.
    AskForSound,
    Replace {
        after: Duration,
        history: History,
    },
}

/// What the connection is like now.
pub struct Now<'a> {
    pub at: Instant,
    pub is_connected: bool,
    /// The name of the route on this side, in the description both sides agreed on.
    pub route: Option<&'a str>,
}

#[derive(Debug)]
pub struct Recovery {
    phase: Phase,
    deadline: Option<Instant>,
    history: History,
}

impl Recovery {
    pub fn new(now: Instant, history: History) -> Self {
        Self {
            phase: Phase::Connecting,
            deadline: Some(now + LIMIT),
            history,
        }
    }

    pub fn wake(&self) -> Option<Instant> {
        self.deadline
    }

    /// A renewal does not show: the member is still heard.
    pub fn link(&self) -> Link {
        match &self.phase {
            Phase::Connecting if self.history.failures == 0 => Link::Connecting,
            Phase::Stable | Phase::Grace | Phase::Repairing(Reason::Credentials { .. }) => {
                Link::Connected
            }
            Phase::Connecting | Phase::Repairing(_) => Link::Reconnecting,
        }
    }

    pub fn connected(&mut self, now: &Now) {
        let is_settled = match &self.phase {
            Phase::Repairing(Reason::Sound) => false,
            Phase::Repairing(Reason::Credentials { old }) => now.route != old.as_deref(),
            _ => true,
        };
        if is_settled {
            self.settle();
        }
    }

    fn settle(&mut self) {
        self.phase = Phase::Stable;
        self.deadline = None;
        self.history.failures = 0;
    }

    /// The route is gone, perhaps for a moment.
    pub fn lost(&mut self, now: Instant) {
        match self.phase {
            Phase::Stable => {
                self.phase = Phase::Grace;
                self.deadline = Some(now + GRACE);
            }
            // The renewal is under way, and is now a repair.
            Phase::Repairing(Reason::Credentials { .. }) => {
                self.phase = Phase::Repairing(Reason::Route);
            }
            Phase::Connecting | Phase::Grace | Phase::Repairing(_) => {}
        }
    }

    fn repair(&mut self, now: Instant, reason: Reason, step: Step) -> Option<Step> {
        self.phase = Phase::Repairing(reason);
        self.deadline = Some(now + LIMIT);
        Some(step)
    }

    fn if_stable(&mut self, now: Instant, reason: Reason, step: Step) -> Option<Step> {
        if self.phase == Phase::Stable {
            self.repair(now, reason, step)
        } else {
            None
        }
    }

    /// The other side has lost the route, and only this one can restart it.
    pub fn asked(&mut self, now: Instant) -> Option<Step> {
        self.if_stable(now, Reason::Route, Step::Restart)
    }

    pub fn stalled(&mut self, now: Instant) -> Option<Step> {
        let step = self.if_stable(now, Reason::Sound, Step::AskForSound);
        if step.is_some() {
            self.history.asked_for_sound = Some(now);
        }
        step
    }

    pub fn sound_moves(&mut self) {
        if self.phase == Phase::Repairing(Reason::Sound) {
            self.settle();
        }
    }

    /// New servers were given to a route that needs them.
    pub fn renew(&mut self, now: &Now) -> Option<Step> {
        let old = now.route.map(Into::into);
        self.if_stable(now.at, Reason::Credentials { old }, Step::Restart)
    }

    pub fn failed(&mut self) -> Step {
        let after = PAUSES[self.history.failures];
        self.history.failures = (self.history.failures + 1).min(PAUSES.len() - 1);
        Step::Replace {
            after,
            history: self.history,
        }
    }

    pub fn history(&self) -> History {
        self.history
    }

    pub fn due(&mut self, now: &Now) -> Option<Step> {
        if self.deadline.is_none_or(|deadline| now.at < deadline) {
            return None;
        }
        self.deadline = None;
        if now.is_connected {
            self.connected(now);
        }
        match self.phase {
            Phase::Stable => None,
            Phase::Grace => self.repair(now.at, Reason::Route, Step::Restart),
            Phase::Connecting | Phase::Repairing(_) => Some(self.failed()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn at(at: Instant, is_connected: bool) -> Now<'static> {
        Now {
            at,
            is_connected,
            route: Some("old"),
        }
    }

    fn connected(start: Instant) -> Recovery {
        let mut recovery = Recovery::new(start, History::default());
        recovery.connected(&at(start, true));
        recovery
    }

    fn is_repairing(recovery: &Recovery) -> bool {
        recovery.link() == Link::Reconnecting
    }

    fn pause(step: Option<Step>) -> Duration {
        match step {
            Some(Step::Replace { after, .. }) => after,
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_connection_that_never_comes_up_is_replaced_after_ten_seconds() {
        let start = Instant::now();
        let mut recovery = Recovery::new(start, History::default());
        assert_eq!(recovery.due(&at(start + 9 * SECOND, false)), None);
        assert_eq!(
            pause(recovery.due(&at(start + 10 * SECOND, false))),
            Duration::ZERO
        );

        // The route alone is not the connection: until it is ready, the time runs.
        let mut recovery = Recovery::new(start, History::default());
        recovery.lost(start + SECOND);
        assert_eq!(recovery.wake(), Some(start + 10 * SECOND));
        recovery.connected(&at(start + 2 * SECOND, true));
        assert_eq!(recovery.wake(), None);
    }

    #[tokio::test]
    async fn a_lost_route_is_repaired_in_place_after_three_seconds() {
        let start = Instant::now();
        let mut recovery = connected(start);
        recovery.lost(start);
        assert!(!is_repairing(&recovery));
        assert_eq!(recovery.due(&at(start + 2 * SECOND, false)), None);
        assert_eq!(
            recovery.due(&at(start + 3 * SECOND, false)),
            Some(Step::Restart)
        );
        assert!(is_repairing(&recovery));
        // Losing it again meanwhile changes nothing.
        recovery.lost(start + 4 * SECOND);
        assert_eq!(recovery.wake(), Some(start + 13 * SECOND));
        recovery.connected(&at(start + 5 * SECOND, true));
        assert!(!is_repairing(&recovery));
        assert_eq!(recovery.wake(), None);
    }

    #[tokio::test]
    async fn a_moment_without_a_route_is_not_a_reason() {
        let start = Instant::now();
        let mut recovery = connected(start);
        recovery.lost(start);
        recovery.connected(&at(start + 2 * SECOND, true));
        assert_eq!(recovery.due(&at(start + 60 * SECOND, true)), None);
    }

    #[tokio::test]
    async fn a_repair_that_does_not_help_ends_in_a_replacement() {
        let start = Instant::now();
        let mut recovery = connected(start);
        recovery.lost(start);
        recovery.due(&at(start + 3 * SECOND, false));
        assert_eq!(recovery.due(&at(start + 12 * SECOND, false)), None);
        assert_eq!(
            pause(recovery.due(&at(start + 13 * SECOND, false))),
            Duration::ZERO
        );
        // And so does one that fails sooner.
        let mut recovery = connected(start);
        assert_eq!(pause(Some(recovery.failed())), Duration::ZERO);
    }

    #[tokio::test]
    async fn replacements_in_a_row_wait_longer_until_one_works() {
        let start = Instant::now();
        let mut history = History::default();
        let mut pauses = Vec::new();
        for _ in 0..6 {
            let Step::Replace {
                after,
                history: left,
            } = Recovery::new(start, history).failed()
            else {
                panic!("not replaced");
            };
            pauses.push(after.as_secs());
            history = left;
        }
        assert_eq!(pauses, [0, 1, 2, 5, 5, 5]);
        let mut recovery = Recovery::new(start, history);
        assert!(
            is_repairing(&recovery),
            "a replacement is a repair to whoever looks"
        );
        recovery.connected(&at(start, true));
        assert_eq!(pause(Some(recovery.failed())), Duration::ZERO);
    }

    #[tokio::test]
    async fn being_asked_restarts_once_and_never_beside_another_repair() {
        let start = Instant::now();
        let mut recovery = connected(start);
        assert_eq!(recovery.asked(start), Some(Step::Restart));
        assert_eq!(recovery.asked(start + SECOND), None);
        // Nothing new has to happen for it to be over: the other side judges.
        assert_eq!(recovery.due(&at(start + 10 * SECOND, true)), None);
        assert!(!is_repairing(&recovery));

        let mut recovery = connected(start);
        recovery.lost(start);
        assert_eq!(recovery.asked(start + SECOND), None);
        assert_eq!(
            recovery.due(&at(start + 3 * SECOND, false)),
            Some(Step::Restart)
        );
    }

    #[tokio::test]
    async fn stalled_sound_is_over_only_once_sound_moves_again() {
        let start = Instant::now();
        let mut recovery = connected(start);
        assert_eq!(recovery.stalled(start), Some(Step::AskForSound));
        assert_eq!(recovery.stalled(start + SECOND), None);
        recovery.connected(&at(start + SECOND, true));
        assert!(is_repairing(&recovery), "the route never was the trouble");
        recovery.sound_moves();
        assert!(!is_repairing(&recovery));
        assert!(recovery.stalled(start + 20 * SECOND).is_some());

        let mut recovery = connected(start);
        recovery.stalled(start);
        assert_eq!(
            pause(recovery.due(&at(start + 10 * SECOND, true))),
            Duration::ZERO
        );

        // Sound says nothing about a route that is being repaired.
        let mut recovery = connected(start);
        recovery.lost(start);
        recovery.due(&at(start + 3 * SECOND, false));
        recovery.sound_moves();
        assert!(is_repairing(&recovery));
        assert_eq!(recovery.stalled(start + 4 * SECOND), None);
    }

    #[tokio::test]
    async fn renewed_credentials_count_once_the_route_has_a_new_name() {
        let start = Instant::now();
        let renewed = |at| Now {
            at,
            is_connected: true,
            route: Some("new"),
        };
        let mut recovery = connected(start);
        assert_eq!(recovery.renew(&at(start, true)), Some(Step::Restart));
        assert!(!is_repairing(&recovery), "the member is still heard");
        // Neither the state nor the deadline may take the old route for the new one.
        recovery.connected(&at(start + SECOND, true));
        assert_eq!(recovery.wake(), Some(start + 10 * SECOND));
        recovery.connected(&renewed(start + 2 * SECOND));
        assert_eq!(recovery.wake(), None);

        let mut recovery = connected(start);
        recovery.renew(&at(start, true));
        assert_eq!(recovery.due(&renewed(start + 10 * SECOND)), None);
        assert_eq!(recovery.wake(), None);

        let mut recovery = connected(start);
        recovery.renew(&at(start, true));
        assert_eq!(
            pause(recovery.due(&at(start + 10 * SECOND, true))),
            Duration::ZERO
        );

        // A real loss during it does show.
        let mut recovery = connected(start);
        recovery.renew(&at(start, true));
        recovery.lost(start + SECOND);
        assert!(is_repairing(&recovery));
    }

    #[tokio::test]
    async fn a_connection_still_on_its_way_takes_new_credentials_without_a_restart() {
        let start = Instant::now();
        let mut recovery = Recovery::new(start, History::default());
        assert_eq!(recovery.renew(&at(start, false)), None);
        assert_eq!(recovery.stalled(start), None);
        assert_eq!(recovery.asked(start), None);
    }
}
