//! Whether the member is at their computer, and when a long absence parks them.
//!
//! It has no clock of its own, so that a test can give it one.

use std::time::{Duration, Instant};

use voxly_contract::rooms::RoomKind;
use voxly_platform::activity::Activity;

use crate::known::Known;

/// Out of a call no Server says how long. As `DEFAULT_AFK_TIMEOUT_MINUTES` on the server.
const TIMEOUT: Duration = Duration::from_secs(60 * 60);
/// Never sooner, whatever the Server says: a move is more than a mark.
const MOVE_AFTER: Duration = Duration::from_secs(30 * 60);

pub struct Idle {
    /// `None` once the computer was locked.
    active: Option<Instant>,
    /// Real input or speech. A lock is not a reason to be moved sooner.
    input: Instant,
    idle: bool,
    /// Input in every program is seen, and not only in this one.
    machine_wide: bool,
}

/// How long a Server waits before somebody in its voice channels is Idle.
pub fn timeout(known: &Known) -> Duration {
    let room = known.joined().and_then(|room| known.room(room));
    let mut servers = known.servers().into_iter().flatten();
    let server = room.and_then(|room| servers.find(|server| server.id == room.server_id));
    server.map_or(TIMEOUT, |server| {
        Duration::from_secs(u64::from(server.afk_timeout_minutes) * 60)
    })
}

impl Idle {
    pub fn new(now: Instant, machine_wide: bool) -> Self {
        Self {
            active: Some(now),
            input: now,
            idle: false,
            machine_wide,
        }
    }

    pub fn is_idle(&self) -> bool {
        self.idle
    }

    /// Says whether that changed whether the member is Idle. Speech is input too: somebody
    /// who talks for an hour without a hand on the mouse is not away.
    pub fn hear(&mut self, activity: Activity, now: Instant) -> bool {
        self.active = match activity {
            Activity::Input => {
                self.input = now;
                Some(now)
            }
            Activity::Locked => None,
        };
        self.turn(self.active.is_none())
    }

    /// After some time in which nothing was heard. Says whether it changed anything.
    pub fn check(&mut self, now: Instant, timeout: Duration) -> bool {
        let is_over = |at: Instant| now.saturating_duration_since(at) >= timeout;
        self.turn(self.active.is_none_or(is_over))
    }

    fn turn(&mut self, idle: bool) -> bool {
        std::mem::replace(&mut self.idle, idle) != idle
    }

    /// The AFK room to move the member into, if they have been away for so long. Only input
    /// seen in every program is a reason: without it, somebody in a game looks like somebody
    /// who left.
    // Nothing asks yet. The call follows it once Preview can show a move.
    pub fn moves_to<'a>(&self, now: Instant, known: &'a Known) -> Option<&'a str> {
        let room = known.room(known.joined()?)?;
        let away = now.saturating_duration_since(self.input);
        if !self.machine_wide || away < timeout(known).max(MOVE_AFTER) {
            return None;
        }
        let rooms = &known.channels(&room.server_id)?.rooms;
        let mut parked = rooms
            .iter()
            .filter(|room| room.is_afk && room.kind == RoomKind::Voice);
        let parked = parked.next()?;
        (parked.id != room.id).then_some(&parked.id)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use voxly_contract::requests::{JoinedServersResponse, RoomsResponse};

    use super::*;
    use crate::known::Channels;

    const MINUTE: Duration = Duration::from_secs(60);

    /// In a call in a Server that waits for `minutes`, in “lobby” or in the AFK room.
    fn in_call(room: &str, minutes: u32, has_afk_room: bool) -> Known {
        let mut known = Known::default();
        let servers = json!({ "servers": [{
            "id": "a", "name": "Friends", "role": "member", "nickname": null,
            "mentionCode": null, "afkTimeoutMinutes": minutes,
        }] });
        let servers: JoinedServersResponse = serde_json::from_value(servers).unwrap();
        known.set_servers(servers.servers);
        let voice = |id: &str, afk: bool| {
            json!({
                "id": id, "serverId": "a", "name": id, "kind": "voice", "position": 0,
                "categoryId": null, "isAfk": afk, "isPrivate": false, "listed": false,
                "canEnter": true,
            })
        };
        let rooms = [voice("lobby", false), voice("away", has_afk_room)];
        let rooms = json!({ "rooms": rooms, "categories": [], "uncategorizedPosition": 0 });
        let rooms: RoomsResponse = serde_json::from_value(rooms).unwrap();
        known.set_channels("a", Channels::of("a", rooms));
        known.set_joined(Some(room.into()));
        known
    }

    #[test]
    fn it_turns_after_the_time_of_the_servers_call_and_back_with_input() {
        let start = Instant::now();
        let mut idle = Idle::new(start, true);
        let wait = timeout(&Known::default());
        assert!(!idle.check(start + 59 * MINUTE, wait));
        assert!(idle.check(start + 60 * MINUTE, wait) && idle.is_idle());
        // Told once.
        assert!(!idle.check(start + 61 * MINUTE, wait));
        assert!(idle.hear(Activity::Input, start + 62 * MINUTE) && !idle.is_idle());
        assert!(!idle.hear(Activity::Input, start + 63 * MINUTE));

        let wait = timeout(&in_call("lobby", 15, false));
        assert!(!idle.check(start + 77 * MINUTE, wait));
        assert!(idle.check(start + 78 * MINUTE, wait));
    }

    #[test]
    fn a_locked_computer_is_idle_at_once_and_until_there_is_input() {
        let start = Instant::now();
        let mut idle = Idle::new(start, true);
        assert!(idle.hear(Activity::Locked, start) && idle.is_idle());
        assert!(!idle.hear(Activity::Locked, start + MINUTE));
        assert!(!idle.check(start + MINUTE, 60 * MINUTE) && idle.is_idle());
        assert!(idle.hear(Activity::Input, start + 2 * MINUTE));
    }

    #[test]
    fn a_long_absence_parks_the_member_in_the_afk_room() {
        let start = Instant::now();
        let idle = Idle::new(start, true);
        let after = |minutes| start + minutes * MINUTE;
        let lobby = in_call("lobby", 60, true);
        assert_eq!(idle.moves_to(after(59), &lobby), None);
        assert_eq!(idle.moves_to(after(60), &lobby), Some("away"));
        // Never within half an hour, whatever the Server says.
        let hasty = in_call("lobby", 15, true);
        assert_eq!(idle.moves_to(after(29), &hasty), None);
        assert_eq!(idle.moves_to(after(30), &hasty), Some("away"));

        // Nowhere to go, there already, or not in a call.
        assert_eq!(idle.moves_to(after(90), &in_call("lobby", 15, false)), None);
        assert_eq!(idle.moves_to(after(90), &in_call("away", 15, true)), None);
        assert_eq!(idle.moves_to(after(90), &Known::default()), None);
        // Whoever plays a game is not seen from this window alone.
        let blind = Idle::new(start, false);
        assert_eq!(blind.moves_to(after(90), &hasty), None);

        // A lock makes them Idle and hurries nothing. Speech begins the wait anew.
        let mut idle = Idle::new(start, true);
        idle.hear(Activity::Locked, after(1));
        assert_eq!(idle.moves_to(after(29), &hasty), None);
        idle.hear(Activity::Input, after(20));
        assert_eq!(idle.moves_to(after(49), &hasty), None);
        assert_eq!(idle.moves_to(after(50), &hasty), Some("away"));
    }
}
