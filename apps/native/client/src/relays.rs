//! The servers that help two members find each other, and when to ask for them again.
//!
//! The credentials of a relay end at a time of day, so they are renewed by the clock on the
//! wall: a computer that slept through that time notices as it wakes.

use std::time::{Duration, Instant};

use voxly_contract::requests::{RtcConfigResponse, RtcIceServer};
use voxly_media::libwebrtc::peer_connection_factory::IceServer;

const BEFORE_THE_END: i64 = 5 * 60;
/// However soon they end. In seconds, too.
const AT_MOST_EVERY: i64 = 60;
const RETRY: Duration = Duration::from_secs(10);
/// As in the web client: only for a server that has never said what to use.
const PUBLIC: &str = "stun:stun.l.google.com:19302";

#[derive(Default)]
pub struct Relays {
    servers: Option<Vec<IceServer>>,
    /// In seconds since 1970. `None` without a relay, which leaves nothing to renew.
    renew: Option<i64>,
    asking: bool,
    retry: Option<Instant>,
}

impl Relays {
    /// The last that the server said, even if asking again failed.
    pub fn servers(&self) -> Vec<IceServer> {
        self.servers.clone().unwrap_or_else(|| {
            vec![IceServer {
                urls: vec![PUBLIC.into()],
                username: String::new(),
                password: String::new(),
            }]
        })
    }

    pub fn is_fresh(&self, wall: i64) -> bool {
        self.servers.is_some() && self.renew.is_none_or(|at| wall < at)
    }

    pub fn is_asking(&self) -> bool {
        self.asking
    }

    /// Whether to ask now. Whoever is told so asks.
    pub fn ask(&mut self, now: Instant, wall: i64) -> bool {
        let is_resting = self.retry.is_some_and(|at| now < at);
        if self.asking || is_resting || self.is_fresh(wall) {
            return false;
        }
        self.asking = true;
        true
    }

    pub fn answered(&mut self, answer: RtcConfigResponse, wall: i64) {
        self.asking = false;
        self.retry = None;
        self.renew = answer
            .expires_at
            .map(|end| end.saturating_sub(BEFORE_THE_END).max(wall + AT_MOST_EVERY));
        self.servers = Some(answer.ice_servers.into_iter().map(ice_server).collect());
    }

    pub fn failed(&mut self, now: Instant) {
        self.asking = false;
        self.retry = Some(now + RETRY);
    }
}

fn ice_server(server: RtcIceServer) -> IceServer {
    IceServer {
        urls: server.urls.into(),
        username: server.username.unwrap_or_default(),
        password: server.credential.unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NOW: i64 = 1_798_550_000;

    fn answer(address: &str, expires_at: Option<i64>) -> RtcConfigResponse {
        let answer = json!({ "iceServers": [{ "urls": address }], "expiresAt": expires_at });
        serde_json::from_value(answer).unwrap()
    }

    fn addresses(relays: &Relays) -> Vec<String> {
        let servers = relays.servers().into_iter();
        servers.flat_map(|server| server.urls).collect()
    }

    #[test]
    fn the_public_server_is_only_for_before_the_first_answer() {
        let start = Instant::now();
        let mut relays = Relays::default();
        assert_eq!(addresses(&relays), [PUBLIC]);
        assert!(relays.ask(start, NOW));
        assert!(!relays.ask(start, NOW), "asked once at a time");
        relays.failed(start);
        assert_eq!(addresses(&relays), [PUBLIC]);
        relays.answered(answer("turn:own", Some(NOW + 3600)), NOW);
        assert!(relays.ask(start, NOW + 4000));
        relays.failed(start);
        assert_eq!(addresses(&relays), ["turn:own"], "the last good one");
    }

    #[test]
    fn credentials_are_renewed_five_minutes_before_their_end_by_the_wall_clock() {
        let start = Instant::now();
        let mut relays = Relays::default();
        relays.answered(answer("turn:own", Some(NOW + 3600)), NOW);
        assert!(!relays.ask(start, NOW + 3299));
        // Hours of sleep: nothing else tells of the time that passed.
        assert!(relays.ask(start, NOW + 30_000));
        relays.failed(start);
        assert!(!relays.ask(start + Duration::from_secs(9), NOW + 30_009));
        assert!(relays.ask(start + Duration::from_secs(10), NOW + 30_010));
        // Ones that end at once are not asked for all the time.
        relays.answered(answer("turn:own", Some(NOW)), NOW + 30_010);
        assert!(!relays.ask(start, NOW + 30_069));
        assert!(relays.ask(start, NOW + 30_070));
    }

    #[test]
    fn without_a_relay_nothing_is_renewed() {
        let mut relays = Relays::default();
        relays.answered(answer("stun:own", None), NOW);
        assert!(!relays.ask(Instant::now(), NOW * 2));
    }
}
