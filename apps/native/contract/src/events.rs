//! Every Socket.IO event a member's app receives or sends.
//!
//! The two lists at the end are what the program uses and what the example check goes
//! through, so an event cannot be in one and not in the other.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{
    Answer, Unreadable, Unsaid,
    chat::{ChatMessage, MessageReactionsEvent},
    music::{MusicCommand, MusicControlAck, MusicQueueState},
    people::{
        AccountDeletedReason, PresenceChoiceRequest, PresenceChoiceState, PresenceStatus,
        PresenceUser,
    },
    signal::PeerSignal,
    voice::{
        RtcSignalAck, VisualMediaKind, VisualTarget, VoiceForceLeaveReason, VoiceJoinAck,
        VoiceJoinRequest, VoiceMediaChange, VoiceSetMediaAck, VoiceSetVisualSubscriptionsAck,
        VoiceSnapshot,
    },
};

words! {
    pub enum AccessRevokedReason {
        Banned = "banned",
        Kicked = "kicked",
    }
}

/// Gives each payload the derives that all of them need. `Debug` is not among them: many
/// carry people or what they wrote.
macro_rules! payloads {
    ($($(#[$note:meta])* [$($derive:ident),+] $Name:ident { $($(#[$about:meta])* $field:ident: $Type:ty,)+ })+) => {$(
        $(#[$note])*
        #[derive(Clone, PartialEq, $($derive),+)]
        #[cfg_attr(test, derive(schemars::JsonSchema))]
        #[serde(rename_all = "camelCase")]
        pub struct $Name {
            $($(#[$about])* pub $field: $Type,)+
        }
    )+};
}

payloads! {
    [Deserialize] AccountDeleted { reason: AccountDeletedReason, }
    [Deserialize] AccountDeletionRequestCreated { request_id: String, }
    [Deserialize] ServerPresenceSnapshot { server_id: String, users: Vec<PresenceUser>, }
    [Deserialize] PresenceServerStatus { server_id: String, user_id: String, status: PresenceStatus, }
    /// The Server is all there is to say.
    [Deserialize] InServer { server_id: String, }
    [Deserialize] UserInServer { server_id: String, user: PresenceUser, }
    [Deserialize] UserIdInServer { server_id: String, user_id: String, }
    [Deserialize] MessagePinsChanged { server_id: String, room_id: String, }
    [Deserialize] MessageDeleted { room_id: String, message_id: String, }
    [Deserialize] VoiceJoined { room_id: String, user: PresenceUser, }
    [Deserialize] VoiceLeft { room_id: String, user_id: String, }
    [Deserialize] VoiceVisualSubscriberState {
        room_id: String,
        viewer_user_id: String,
        subscribed_kinds: Vec<VisualMediaKind>,
    }
    [Deserialize] VoiceForceLeave { room_id: String, reason: VoiceForceLeaveReason, }
    [Deserialize] VoiceMoveTo { room_id: String, }
    [Deserialize] ServerAccessRevoked { server_id: String, reason: AccessRevokedReason, }
    [Deserialize] ServerUpdated { server_id: String, name: String, }
    [Deserialize] ServerAfkUpdated { server_id: String, afk_timeout_minutes: u32, }
    [Deserialize] ServerWelcomeUpdated {
        server_id: String,
        welcome_notices: bool,
        /// `None` for the top text channel.
        welcome_room_id: Option<String>,
    }
    [Deserialize] ServerRoomsChanged {
        server_id: String,
        /// Only when a channel was deleted.
        deleted_room_id: Option<String>,
    }
    [Deserialize] RtcSignalReceived {
        room_id: String,
        from_user_id: String,
        media_instance_id: Option<String>,
        signal: PeerSignal,
    }
    [Deserialize] MusicQueueChanged { room_id: String, state: MusicQueueState, }

    [Serialize, Deserialize] VoiceSetMedia { room_id: String, media: VoiceMediaChange, }
    [Serialize, Deserialize] VoiceSetVisualSubscriptions { room_id: String, targets: Vec<VisualTarget>, }
    [Serialize, Deserialize] RtcSignalSent { room_id: String, to_user_id: String, signal: PeerSignal, }
    [Serialize, Deserialize] MusicControl { room_id: String, command: MusicCommand, }
}

/// An event this app sends.
pub trait ClientEvent {
    const NAME: &'static str;
    /// `()` for an event that carries nothing.
    type Sent: Serialize;
}

/// An event the server acknowledges. Without this there is nothing to wait for.
pub trait Acknowledged: ClientEvent {
    /// `()` for an acknowledgement that only says the event arrived.
    type Answer: DeserializeOwned;
}

macro_rules! server_events {
    ($($name:literal => $Event:ident($Payload:ty),)+) => {
        #[derive(Clone, PartialEq)]
        pub enum ServerEvent {
            $($Event($Payload),)+
        }

        impl ServerEvent {
            /// `None` for an event this version does not have.
            pub fn read(name: &str, payload: Value) -> Option<Result<Self, Unreadable>> {
                match name {
                    $($name => Some(
                        serde_json::from_value(payload).map(Self::$Event).map_err(|_| Unreadable($name)),
                    ),)+
                    _ => None,
                }
            }
        }

        #[cfg(test)]
        pub(crate) fn each_server_event(mut visit: impl FnMut(&'static str, crate::examples::Shape)) {
            $(visit($name, crate::examples::Shape::read::<$Payload>());)+
        }
    };
}

macro_rules! client_events {
    ($($name:literal => $Event:ident($Sent:ty) $(-> $Answer:ty)?,)+) => {
        $(
            pub struct $Event;

            impl ClientEvent for $Event {
                const NAME: &'static str = $name;
                type Sent = $Sent;
            }

            $(impl Acknowledged for $Event {
                type Answer = $Answer;
            })?
        )+

        #[cfg(test)]
        pub(crate) fn each_client_event(
            mut visit: impl FnMut(&'static str, crate::examples::Shape, Option<crate::examples::Shape>),
        ) {
            $(visit(
                $name,
                crate::examples::Shape::written::<$Sent>(),
                None$(.or(Some(crate::examples::Shape::read::<$Answer>())))?,
            );)+
        }
    };
}

server_events! {
    "account:deleted" => AccountDeleted(AccountDeleted),
    "account:deletionRequestCreated" => AccountDeletionRequestCreated(AccountDeletionRequestCreated),
    "presence:choice" => PresenceChoice(PresenceChoiceState),
    "presence:serverSnapshot" => PresenceServerSnapshot(ServerPresenceSnapshot),
    "presence:serverOnline" => PresenceServerOnline(UserInServer),
    "presence:serverOffline" => PresenceServerOffline(UserIdInServer),
    "presence:serverStatus" => PresenceServerStatus(PresenceServerStatus),
    "notifications:changed" => NotificationsChanged(InServer),
    "message:new" => MessageNew(ChatMessage),
    "message:updated" => MessageUpdated(ChatMessage),
    "message:reactions" => MessageReactions(MessageReactionsEvent),
    "message:pinsChanged" => MessagePinsChanged(MessagePinsChanged),
    "message:deleted" => MessageDeleted(MessageDeleted),
    "voice:joined" => VoiceJoined(VoiceJoined),
    "voice:left" => VoiceLeft(VoiceLeft),
    "voice:snapshot" => VoiceSnapshot(VoiceSnapshot),
    "voice:visualSubscriberState" => VoiceVisualSubscriberState(VoiceVisualSubscriberState),
    "voice:forceLeave" => VoiceForceLeave(VoiceForceLeave),
    "voice:moveTo" => VoiceMoveTo(VoiceMoveTo),
    "server:accessRevoked" => ServerAccessRevoked(ServerAccessRevoked),
    "server:directoryChanged" => ServerDirectoryChanged(InServer),
    "server:memberUpdated" => ServerMemberUpdated(UserInServer),
    "server:memberDeleted" => ServerMemberDeleted(UserIdInServer),
    "server:rolesChanged" => ServerRolesChanged(InServer),
    "server:updated" => ServerUpdated(ServerUpdated),
    "server:afkUpdated" => ServerAfkUpdated(ServerAfkUpdated),
    "server:welcomeUpdated" => ServerWelcomeUpdated(ServerWelcomeUpdated),
    "server:roomsChanged" => ServerRoomsChanged(ServerRoomsChanged),
    "server:deleted" => ServerDeleted(InServer),
    "rtc:signal" => RtcSignal(RtcSignalReceived),
    "music:queue" => MusicQueue(MusicQueueChanged),
}

client_events! {
    "connection:probe" => ProbeConnection(()) -> (),
    "presence:setStatus" => SetPresenceStatus(PresenceStatus),
    "presence:setChoice" => SetPresenceChoice(PresenceChoiceRequest) -> Answer<PresenceChoiceKept, Unsaid>,
    "room:join" => JoinRoom(String),
    "room:leave" => LeaveRoom(String),
    "voice:join" => JoinVoice(VoiceJoinRequest) -> VoiceJoinAck,
    "voice:leave" => LeaveVoice(String),
    "voice:snapshot" => AskVoiceSnapshot(String) -> VoiceSnapshot,
    "voice:setMediaState" => SetMediaState(VoiceSetMedia) -> VoiceSetMediaAck,
    "voice:setVisualSubscriptions" => SetVisualSubscriptions(VoiceSetVisualSubscriptions) -> VoiceSetVisualSubscriptionsAck,
    "rtc:signal" => SendRtcSignal(RtcSignalSent) -> RtcSignalAck,
    "music:control" => ControlMusic(MusicControl) -> MusicControlAck,
}

/// A yes to a picked Status, with what the server now holds.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PresenceChoiceKept {
    pub state: PresenceChoiceState,
}
