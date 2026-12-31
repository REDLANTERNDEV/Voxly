//! Which short sound the member hears, and when. The web client's rules, from
//! `notificationSounds.ts` and `useNotificationSounds.ts`: a difference is a mistake here.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    time::{Duration, Instant},
};

use voxly_contract::{
    chat::{ChatMessage, ChatMessageKind},
    voice::VoiceSnapshot,
};

use crate::sound::CueSettings;

/// The same cue again this soon is not played: many who come at once are one sound.
const AGAIN: Duration = Duration::from_millis(600);
/// The same for an alert.
const ALERT_AGAIN: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    /// The member came into a voice channel, or went from one to another.
    VoiceJoin,
    VoiceLeave,
    /// Somebody else came into theirs.
    PeerJoin,
    PeerLeave,
    Mute,
    Unmute,
    Deafen,
    Undeafen,
    ShareStart,
    ShareStop,
    Message,
    ConnectionLost,
    ConnectionRestored,
}

impl Cue {
    pub const ALL: [Self; 13] = [
        Self::VoiceJoin,
        Self::VoiceLeave,
        Self::PeerJoin,
        Self::PeerLeave,
        Self::Mute,
        Self::Unmute,
        Self::Deafen,
        Self::Undeafen,
        Self::ShareStart,
        Self::ShareStop,
        Self::Message,
        Self::ConnectionLost,
        Self::ConnectionRestored,
    ];

    /// Its name in the web client.
    pub fn name(self) -> &'static str {
        match self {
            Self::VoiceJoin => "voiceJoin",
            Self::VoiceLeave => "voiceLeave",
            Self::PeerJoin => "voicePeerJoin",
            Self::PeerLeave => "voicePeerLeave",
            Self::Mute => "mute",
            Self::Unmute => "unmute",
            Self::Deafen => "deafen",
            Self::Undeafen => "undeafen",
            Self::ShareStart => "screenShareStart",
            Self::ShareStop => "screenShareStop",
            Self::Message => "message",
            Self::ConnectionLost => "connectionLost",
            Self::ConnectionRestored => "connectionRestored",
        }
    }

    /// `is_deafened` by themselves or by an owner. Only what says so is heard then.
    pub fn is_allowed(self, settings: &CueSettings, is_deafened: bool) -> bool {
        let is_wanted = match self {
            Self::Message => settings.messages,
            Self::ConnectionLost | Self::ConnectionRestored => settings.connection,
            _ => settings.voice,
        };
        settings.on && is_wanted && (!is_deafened || matches!(self, Self::Deafen | Self::Undeafen))
    }

    /// Whether Windows may show an alert with it. What the member did themselves needs none.
    pub fn may_alert(self) -> bool {
        !matches!(
            self,
            Self::VoiceJoin
                | Self::VoiceLeave
                | Self::Mute
                | Self::Unmute
                | Self::Deafen
                | Self::Undeafen
        )
    }
}

/// Where the member is while a message arrives.
#[derive(Clone, Copy, Debug)]
pub struct Reading<'a> {
    pub own: &'a str,
    /// The text channel on the screen.
    pub room: Option<&'a str>,
    /// The window is in front.
    pub is_focused: bool,
    /// Do Not Disturb. It silences messages and nothing of a call.
    pub is_silenced: bool,
}

/// Whether a message plays its cue and shows its alert, before the levels and mutes of its
/// channel, and before the switches.
pub fn message_is_heard(message: &ChatMessage, reading: &Reading) -> bool {
    message.kind == ChatMessageKind::Message
        && !reading.is_silenced
        && message.user_id != reading.own
        && (reading.room != Some(&message.room_id) || !reading.is_focused)
}

/// How often the same thing may happen. Each has a time of its own.
#[derive(Default)]
struct Pace(HashMap<Cue, Instant>);

impl Pace {
    fn may(&mut self, cue: Cue, after: Duration, now: Instant) -> bool {
        let last = self.0.get(&cue);
        let may = last.is_none_or(|at| now.saturating_duration_since(*at) >= after);
        if may {
            self.0.insert(cue, now);
        }
        may
    }
}

/// Alerts beside the cues. They follow the same switches, and none appears while the window
/// is in front.
#[derive(Default)]
pub struct Alerts(Pace);

impl Alerts {
    pub fn shows(
        &mut self,
        cue: Cue,
        are_on: bool,
        is_focused: bool,
        settings: &CueSettings,
        is_deafened: bool,
        now: Instant,
    ) -> bool {
        are_on
            && !is_focused
            && cue.may_alert()
            && cue.is_allowed(settings, is_deafened)
            && self.0.may(cue, ALERT_AGAIN, now)
    }
}

/// The member's own microphone and headset in the channel they are in.
#[derive(Clone, PartialEq)]
struct Own {
    room: Option<String>,
    is_heard: bool,
    is_deafened: bool,
}

/// Hears of everything that may have a cue, and says which one it is.
#[derive(Default)]
pub(crate) struct Cues {
    own: Option<Own>,
    /// The others in the member's channel, once the server has said who they are.
    others: Option<BTreeSet<String>>,
    /// Who shares there, the member too.
    sharing: Option<BTreeMap<String, bool>>,
    is_interrupted: bool,
    pace: Pace,
}

impl Cues {
    /// How it is now, whether or not that is new.
    pub fn own(&mut self, room: Option<&str>, is_heard: bool, is_deafened: bool) -> Option<Cue> {
        let now = Own {
            room: room.map(Into::into),
            is_heard,
            is_deafened,
        };
        let before = self.own.replace(now.clone());
        if before.as_ref().and_then(|it| it.room.as_ref()) != now.room.as_ref() {
            // Whoever is there already did not come just now.
            self.others = None;
            self.sharing = None;
            return Some(match now.room {
                Some(_) => Cue::VoiceJoin,
                None => Cue::VoiceLeave,
            });
        }
        let before = before.filter(|_| now.room.is_some())?;
        // Deafening turns the microphone off as well. That is one thing, and one sound.
        if before.is_deafened != is_deafened {
            Some(if is_deafened {
                Cue::Deafen
            } else {
                Cue::Undeafen
            })
        } else if before.is_heard != is_heard {
            Some(if is_heard { Cue::Unmute } else { Cue::Mute })
        } else {
            None
        }
    }

    /// Everybody who may see a channel hears who is in it, so only a snapshot that has the
    /// member in their own channel counts.
    pub fn snapshot(&mut self, snapshot: &VoiceSnapshot, own: &str) -> Vec<Cue> {
        let room = self.own.as_ref().and_then(|it| it.room.as_ref());
        if room != Some(&snapshot.room_id) {
            return Vec::new();
        }
        let members = &snapshot.members;
        if !snapshot.viewer_in_voice_room || !members.iter().any(|it| it.user.user_id == own) {
            self.others = None;
            self.sharing = None;
            return Vec::new();
        }
        let ids = members.iter().map(|it| it.user.user_id.clone());
        let others: BTreeSet<_> = ids.filter(|id| id != own).collect();
        let shares = members.iter();
        let shares = shares.map(|it| (it.user.user_id.clone(), it.media.screen));
        let sharing: BTreeMap<_, _> = shares.collect();
        let mut cues = Vec::new();
        if let Some(before) = self.others.replace(others.clone()) {
            if others.difference(&before).next().is_some() {
                cues.push(Cue::PeerJoin);
            }
            if before.difference(&others).next().is_some() {
                cues.push(Cue::PeerLeave);
            }
        }
        if let Some(before) = self.sharing.replace(sharing.clone()) {
            // Whoever came or left while sharing has a cue for that already.
            let changed = |to: bool| {
                let mut now = sharing.iter();
                now.any(|(id, shares)| *shares == to && before.get(id) == Some(&!to))
            };
            if changed(true) {
                cues.push(Cue::ShareStart);
            }
            if changed(false) {
                cues.push(Cue::ShareStop);
            }
        }
        cues
    }

    /// Whether the connection has been away for so long that the window says so.
    pub fn interrupted(&mut self, is_interrupted: bool) -> Option<Cue> {
        let was = std::mem::replace(&mut self.is_interrupted, is_interrupted);
        (was != is_interrupted).then_some(if is_interrupted {
            Cue::ConnectionLost
        } else {
            Cue::ConnectionRestored
        })
    }

    /// The last word on a cue. One that is not allowed takes nobody's time.
    pub fn plays(
        &mut self,
        cue: Cue,
        settings: &CueSettings,
        is_deafened: bool,
        now: Instant,
    ) -> bool {
        cue.is_allowed(settings, is_deafened) && self.pace.may(cue, AGAIN, now)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ALL_ON: CueSettings = CueSettings {
        on: true,
        level: 70,
        voice: true,
        messages: true,
        connection: true,
    };

    /// `viewer` says whether the server takes the member, who is `u`, to be in there. A name
    /// with a star shares.
    fn snapshot(room: &str, viewer: bool, members: &[&str]) -> VoiceSnapshot {
        let members = members.iter().map(|name| {
            let user = name.trim_end_matches('*');
            json!({
                "user": { "userId": user, "nickname": user, "role": "member" },
                "media": {
                    "mic": true, "camera": false, "screen": *name != user,
                    "deafened": false, "speaking": false,
                },
                "moderation": { "muted": false, "deafened": false },
            })
        });
        let all = json!({
            "roomId": room, "viewerInVoiceRoom": viewer,
            "members": members.collect::<Vec<_>>(),
        });
        serde_json::from_value(all).unwrap()
    }

    /// In the lobby, with nobody but the member there so far.
    fn in_the_lobby() -> Cues {
        let mut cues = Cues::default();
        assert_eq!(cues.own(Some("lobby"), true, false), Some(Cue::VoiceJoin));
        assert_eq!(cues.snapshot(&snapshot("lobby", true, &["u"]), "u"), []);
        cues
    }

    #[test]
    fn every_switch_silences_its_own_cues_and_the_first_one_all() {
        use Cue::*;
        let voice = [
            VoiceJoin, VoiceLeave, PeerJoin, PeerLeave, Mute, Unmute, Deafen, Undeafen, ShareStart,
            ShareStop,
        ];
        let connection = [ConnectionLost, ConnectionRestored];
        let without = |change: fn(&mut CueSettings)| {
            let mut settings = ALL_ON;
            change(&mut settings);
            let silent = Cue::ALL.into_iter();
            let silent = silent.filter(move |cue| !cue.is_allowed(&settings, false));
            silent.collect::<Vec<_>>()
        };
        assert_eq!(without(|_| {}), []);
        assert_eq!(without(|it| it.on = false), Cue::ALL);
        assert_eq!(without(|it| it.voice = false), voice);
        assert_eq!(without(|it| it.messages = false), [Message]);
        assert_eq!(without(|it| it.connection = false), connection);
    }

    #[test]
    fn whoever_is_deafened_hears_only_the_cues_about_that() {
        let heard = Cue::ALL.into_iter();
        let heard = heard.filter(|cue| cue.is_allowed(&ALL_ON, true));
        assert_eq!(heard.collect::<Vec<_>>(), [Cue::Deafen, Cue::Undeafen]);
    }

    #[test]
    fn joining_moving_and_leaving_are_heard_and_a_return_is_not() {
        let mut cues = Cues::default();
        assert_eq!(cues.own(None, false, false), None);
        assert_eq!(cues.own(Some("lobby"), true, false), Some(Cue::VoiceJoin));
        // The channel stays the same while the connection is lost and comes back.
        assert_eq!(cues.own(Some("lobby"), true, false), None);
        assert_eq!(cues.own(Some("stage"), true, false), Some(Cue::VoiceJoin));
        assert_eq!(cues.own(None, false, false), Some(Cue::VoiceLeave));
        assert_eq!(cues.own(None, false, false), None);
    }

    #[test]
    fn whoever_is_there_already_did_not_come_just_now() {
        let mut cues = Cues::default();
        cues.own(Some("lobby"), true, false);
        let mut hear = |members: &[&str]| cues.snapshot(&snapshot("lobby", true, members), "u");
        assert_eq!(hear(&["u", "ada", "lin*"]), []);
        assert_eq!(hear(&["u", "ada", "lin*"]), []);
        assert_eq!(hear(&["u", "ada", "lin*", "kai", "mo"]), [Cue::PeerJoin]);
        assert_eq!(hear(&["u", "lin*", "kai", "mo"]), [Cue::PeerLeave]);
        assert_eq!(hear(&["u", "lin*", "ada"]), [Cue::PeerJoin, Cue::PeerLeave]);

        // In another channel it begins anew.
        cues.own(Some("stage"), true, false);
        let mut hear = |members: &[&str]| cues.snapshot(&snapshot("stage", true, members), "u");
        assert_eq!(hear(&["u", "zoe*"]), []);
        assert_eq!(hear(&["u"]), [Cue::PeerLeave]);
    }

    #[test]
    fn only_a_snapshot_with_the_member_in_their_own_channel_counts() {
        let mut cues = Cues::default();
        // To whoever is in none, it is somebody else's channel.
        assert_eq!(cues.snapshot(&snapshot("lobby", false, &["ada"]), "u"), []);
        assert_eq!(cues.snapshot(&snapshot("lobby", false, &[]), "u"), []);

        let mut cues = in_the_lobby();
        for other in [
            snapshot("stage", true, &["u", "ada"]),
            snapshot("stage", false, &["ada*"]),
        ] {
            assert_eq!(cues.snapshot(&other, "u"), []);
        }
        // One of them says the member is there, and one that they are not.
        for other in [
            snapshot("lobby", false, &["u", "ada"]),
            snapshot("lobby", true, &["ada"]),
        ] {
            assert_eq!(cues.snapshot(&other, "u"), []);
            // What comes after it is a first one again.
            assert_eq!(cues.snapshot(&snapshot("lobby", true, &["u"]), "u"), []);
        }
    }

    #[test]
    fn everybody_in_the_channel_hears_a_share_begin_and_end_also_whoever_shares() {
        let mut cues = in_the_lobby();
        let mut hear = |members: &[&str]| cues.snapshot(&snapshot("lobby", true, members), "u");
        assert_eq!(hear(&["u*"]), [Cue::ShareStart]);
        assert_eq!(hear(&["u"]), [Cue::ShareStop]);
        // Whoever comes or goes while sharing is heard once.
        assert_eq!(hear(&["u", "ada*"]), [Cue::PeerJoin]);
        assert_eq!(hear(&["u"]), [Cue::PeerLeave]);
        assert_eq!(hear(&["u", "ada"]), [Cue::PeerJoin]);
        assert_eq!(hear(&["u*", "ada"]), [Cue::ShareStart]);
        assert_eq!(hear(&["u", "ada*"]), [Cue::ShareStart, Cue::ShareStop]);
    }

    #[test]
    fn deafening_is_one_sound_although_it_mutes_too() {
        let mut cues = in_the_lobby();
        let mut own = |heard, deafened| cues.own(Some("lobby"), heard, deafened);
        assert_eq!(own(false, false), Some(Cue::Mute));
        assert_eq!(own(true, false), Some(Cue::Unmute));
        assert_eq!(own(false, true), Some(Cue::Deafen));
        assert_eq!(own(true, false), Some(Cue::Undeafen));
        assert_eq!(own(true, false), None);
        // How the member arrives somewhere is nothing they did there.
        assert_eq!(cues.own(Some("stage"), false, true), Some(Cue::VoiceJoin));
        assert_eq!(cues.own(None, false, false), Some(Cue::VoiceLeave));
        assert_eq!(cues.own(None, true, true), None);
    }

    #[test]
    fn a_connection_is_lost_once_and_restored_once() {
        let mut cues = Cues::default();
        assert_eq!(cues.interrupted(false), None);
        assert_eq!(cues.interrupted(true), Some(Cue::ConnectionLost));
        assert_eq!(cues.interrupted(true), None);
        assert_eq!(cues.interrupted(false), Some(Cue::ConnectionRestored));
    }

    #[test]
    fn the_same_cue_is_not_played_again_at_once_and_another_is() {
        let mut cues = Cues::default();
        let start = Instant::now();
        let at = |milliseconds| start + Duration::from_millis(milliseconds);
        let mut plays = |cue, after| cues.plays(cue, &ALL_ON, false, at(after));
        assert!(plays(Cue::PeerJoin, 0));
        assert!(!plays(Cue::PeerJoin, 599));
        assert!(plays(Cue::PeerLeave, 599));
        assert!(plays(Cue::PeerJoin, 600));
        // One that was not heard does not silence the next.
        assert!(!cues.plays(Cue::Mute, &ALL_ON, true, at(1000)));
        assert!(cues.plays(Cue::Mute, &ALL_ON, false, at(1001)));
    }

    fn message(room: &str, user: &str, kind: &str) -> ChatMessage {
        let message = json!({
            "kind": kind, "mentions": [], "reactionState": { "version": 0, "reactions": [] },
            "pinnedAt": null, "serverId": "a", "sequence": 1, "id": "m", "roomId": room,
            "userId": user, "nickname": user, "authorDeleted": false, "body": "Hello",
            "createdAt": "2026-03-05T12:00:00.000Z", "editedAt": null, "suppressedEmbedKeys": [],
            "replyToMessageId": null, "replyTo": null,
        });
        serde_json::from_value(message).unwrap()
    }

    #[test]
    fn a_message_is_heard_unless_the_member_reads_it_or_wants_silence() {
        let there = Reading {
            own: "u",
            room: Some("general"),
            is_focused: true,
            is_silenced: false,
        };
        let is_heard =
            |room, user, kind, reading| message_is_heard(&message(room, user, kind), reading);
        assert!(is_heard("random", "ada", "message", &there));
        assert!(!is_heard("general", "ada", "message", &there));
        assert!(!is_heard("random", "u", "message", &there));
        let away = Reading {
            is_focused: false,
            ..there
        };
        assert!(is_heard("general", "ada", "message", &away));
        assert!(!is_heard("general", "u", "message", &away));
        let nowhere = Reading {
            room: None,
            ..there
        };
        assert!(is_heard("general", "ada", "message", &nowhere));
        // Somebody new, and something pinned, call for nobody.
        for kind in ["memberJoined", "messagePinned"] {
            assert!(!is_heard("random", "ada", kind, &away));
        }
        let silenced = Reading {
            is_silenced: true,
            ..away
        };
        assert!(!is_heard("random", "ada", "message", &silenced));
    }

    #[test]
    fn alerts_follow_the_same_switches_and_never_cover_the_window_in_front() {
        let start = Instant::now();
        let shown = |settings: &CueSettings, are_on, is_focused, is_deafened| {
            let mut alerts = Alerts::default();
            let all = Cue::ALL.into_iter();
            let all = all
                .filter(|cue| alerts.shows(*cue, are_on, is_focused, settings, is_deafened, start));
            all.map(Cue::name).collect::<Vec<_>>()
        };
        let all = [
            "voicePeerJoin",
            "voicePeerLeave",
            "screenShareStart",
            "screenShareStop",
            "message",
            "connectionLost",
            "connectionRestored",
        ];
        assert_eq!(shown(&ALL_ON, true, false, false), all);
        assert!(shown(&ALL_ON, false, false, false).is_empty());
        assert!(shown(&ALL_ON, true, true, false).is_empty());
        assert!(shown(&ALL_ON, true, false, true).is_empty());
        let without_voice = CueSettings {
            voice: false,
            ..ALL_ON
        };
        assert_eq!(shown(&without_voice, true, false, false), all[4..]);

        let mut alerts = Alerts::default();
        let mut shows = |cue, after| {
            let now = start + Duration::from_millis(after);
            alerts.shows(cue, true, false, &ALL_ON, false, now)
        };
        assert!(shows(Cue::Message, 0) && !shows(Cue::Message, 999));
        assert!(shows(Cue::PeerJoin, 999) && shows(Cue::Message, 1000));
    }
}
