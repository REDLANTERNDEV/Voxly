//! What a call does while the server cannot be reached, and until everything is back.
//!
//! Sound does not travel through the server, so a short outage changes nothing. A longer one
//! ends the connections to the others, and after ten minutes the call itself. It has no
//! clock of its own, so that a test can give it one.

use std::time::{Duration, Instant};

/// From the first loss. Losing the connection again on the way back does not extend it.
const WINDOW: Duration = Duration::from_secs(10 * 60);
/// Inside the 15 seconds for which the server holds the member's place.
const GRACE: Duration = Duration::from_secs(12);
const RETRY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// The outage was longer than a moment. Whoever comes back later starts anew.
    EndConnections,
    Rejoin,
    GiveUp,
}

#[derive(Default)]
pub struct Outage {
    /// When the call is over. `None` while everything is as it should be.
    end: Option<Instant>,
    is_connected: bool,
    grace: Option<Instant>,
    retry: Option<Instant>,
    /// The server does not take signals from this side.
    away: bool,
}

impl Outage {
    /// Also after each attempt to connect that failed.
    pub fn lost(&mut self, now: Instant, on_purpose: bool) {
        let is_news = self.end.is_none() || self.is_connected;
        self.end.get_or_insert(now + WINDOW);
        self.is_connected = false;
        self.away = true;
        self.retry = None;
        if is_news {
            self.grace = Some(if on_purpose { now } else { now + GRACE });
        }
    }

    pub fn connected(&mut self, now: Instant) {
        if self.end.is_some() {
            self.is_connected = true;
            self.grace = None;
            self.retry = Some(now);
        }
    }

    /// The channel is joined again, so signals get through.
    pub fn rejoined(&mut self) {
        self.away = false;
    }

    /// And so is everything that was watched in it.
    pub fn restored(&mut self) {
        *self = Self::default();
    }

    pub fn failed(&mut self, now: Instant) {
        if self.is_connected {
            self.retry = Some(now + RETRY);
        }
    }

    pub fn is_away(&self) -> bool {
        self.away
    }

    /// Whether everything of the call is there.
    pub fn is_settled(&self) -> bool {
        self.end.is_none()
    }

    /// An attempt under way may still end well after the last moment.
    fn end(&self) -> Option<Instant> {
        self.end
            .filter(|_| !self.is_connected || self.retry.is_some())
    }

    /// What to do now. Each is said once.
    pub fn due(&mut self, now: Instant) -> Option<Due> {
        let is_due = |at: Option<Instant>| at.is_some_and(|at| at <= now);
        if is_due(self.end()) {
            self.restored();
            return Some(Due::GiveUp);
        }
        if is_due(self.grace) {
            self.grace = None;
            return Some(Due::EndConnections);
        }
        if is_due(self.retry) {
            self.retry = None;
            return Some(Due::Rejoin);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn a_short_outage_only_joins_again() {
        let start = Instant::now();
        let mut outage = Outage::default();
        assert_eq!(outage.due(start), None);
        assert!(!outage.is_away());
        outage.lost(start, false);
        assert!(outage.is_away());
        assert_eq!(outage.due(start + 11 * SECOND), None);
        outage.connected(start + 11 * SECOND);
        assert_eq!(outage.due(start + 11 * SECOND), Some(Due::Rejoin));
        // One attempt at a time.
        assert_eq!(outage.due(start + 11 * SECOND), None);
        assert!(outage.is_away(), "the server refuses signals until then");
        outage.rejoined();
        assert!(!outage.is_away());
        outage.restored();
        assert_eq!(outage.due(start + 900 * SECOND), None);
    }

    #[test]
    fn connections_end_after_twelve_seconds_and_once() {
        let start = Instant::now();
        let mut outage = Outage::default();
        outage.lost(start, false);
        // Each attempt that fails says so again.
        outage.lost(start + 8 * SECOND, false);
        assert_eq!(outage.due(start + 12 * SECOND), Some(Due::EndConnections));
        outage.lost(start + 20 * SECOND, false);
        assert_eq!(outage.due(start + 60 * SECOND), None);
    }

    #[test]
    fn whoever_was_disconnected_on_purpose_gets_no_grace() {
        let start = Instant::now();
        let mut outage = Outage::default();
        outage.lost(start, true);
        assert_eq!(outage.due(start), Some(Due::EndConnections));
        assert_eq!(outage.due(start), None);
    }

    #[test]
    fn a_failed_return_is_tried_again_every_two_seconds_until_the_end() {
        let start = Instant::now();
        let mut outage = Outage::default();
        outage.lost(start, false);
        outage.connected(start + SECOND);
        assert_eq!(outage.due(start + SECOND), Some(Due::Rejoin));
        outage.failed(start + 2 * SECOND);
        assert_eq!(outage.due(start + 3 * SECOND), None);
        assert_eq!(outage.due(start + 4 * SECOND), Some(Due::Rejoin));
        outage.failed(start + 600 * SECOND);
        assert_eq!(outage.due(start + 600 * SECOND), Some(Due::GiveUp));
        assert_eq!(outage.due(start + 601 * SECOND), None);
    }

    #[test]
    fn losing_the_connection_again_does_not_begin_the_ten_minutes_anew() {
        let start = Instant::now();
        let mut outage = Outage::default();
        outage.lost(start, false);
        outage.connected(start + 100 * SECOND);
        assert_eq!(outage.due(start + 100 * SECOND), Some(Due::Rejoin));
        // The channel is back, and what was watched in it is not yet.
        outage.rejoined();
        outage.lost(start + 101 * SECOND, false);
        assert!(outage.is_away());
        assert_eq!(outage.due(start + 113 * SECOND), Some(Due::EndConnections));
        assert_eq!(outage.due(start + 599 * SECOND), None);
        assert_eq!(outage.due(start + 600 * SECOND), Some(Due::GiveUp));

        // Once everything was back, the next outage is one of its own.
        let mut outage = Outage::default();
        outage.lost(start, false);
        outage.connected(start);
        outage.due(start);
        outage.rejoined();
        outage.restored();
        outage.lost(start + 100 * SECOND, false);
        outage.due(start + 112 * SECOND);
        assert_eq!(outage.due(start + 699 * SECOND), None);
        assert_eq!(outage.due(start + 700 * SECOND), Some(Due::GiveUp));
    }

    /// The computer slept: on waking, everything is overdue at once.
    #[test]
    fn a_call_that_slept_through_its_ten_minutes_is_settled() {
        let start = Instant::now();
        let mut outage = Outage::default();
        outage.lost(start, false);
        outage.connected(start + 3600 * SECOND);
        assert_eq!(outage.due(start + 3600 * SECOND), Some(Due::GiveUp));
    }
}
