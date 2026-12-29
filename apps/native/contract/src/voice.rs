//! Who is in a voice channel, and what the server says to joining and watching.

use serde::{Deserialize, Serialize};

use crate::{Answer, Refusal, Unsaid, people::PresenceUser};

words! {
    pub enum VoiceForceLeaveReason {
        JoinedAnotherRoom = "joined_another_room",
        JoinedAnotherDevice = "joined_another_device",
        OwnerDisconnect = "owner_disconnect",
        ServerAccessRevoked = "server_access_revoked",
        RoomDeleted = "room_deleted",
        RoomAccessRevoked = "room_access_revoked",
        SocketDisconnect = "socket_disconnect",
        ServerDeleted = "server_deleted",
    }

    pub enum VoiceJoinError {
        RoomNotFound = "room_not_found",
        Forbidden = "forbidden",
        VisualLimitReached = "visual_limit_reached",
    }

    pub enum VoiceSetMediaError {
        NotInVoiceRoom = "not_in_voice_room",
        VisualLimitReached = "visual_limit_reached",
        RoomNotFound = "room_not_found",
    }

    pub enum VisualSubscriptionError {
        InvalidPayload = "invalid_payload",
        RoomNotFound = "room_not_found",
        NotInVoiceRoom = "not_in_voice_room",
        TargetNotInVoiceRoom = "target_not_in_voice_room",
        TargetVisualUnavailable = "target_visual_unavailable",
    }

    pub enum RtcSignalError {
        RoomNotFound = "room_not_found",
        NotInVoiceRoom = "not_in_voice_room",
        TargetNotInVoiceRoom = "target_not_in_voice_room",
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct VoiceMediaState {
    pub mic: bool,
    pub camera: bool,
    pub screen: bool,
    pub deafened: bool,
    pub speaking: bool,
}

/// What of the member's own media changed. The rest stays as it was.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct VoiceMediaChange {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deafened: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speaking: Option<bool>,
}

impl From<VoiceMediaState> for VoiceMediaChange {
    fn from(media: VoiceMediaState) -> Self {
        Self {
            mic: Some(media.mic),
            camera: Some(media.camera),
            screen: Some(media.screen),
            deafened: Some(media.deafened),
            speaking: Some(media.speaking),
        }
    }
}

/// An owner's mute and deafen, apart from the member's own.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct VoiceModerationState {
    pub muted: bool,
    pub deafened: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VoiceMemberState {
    pub media_instance_id: Option<String>,
    pub user: PresenceUser,
    pub media: VoiceMediaState,
    pub moderation: VoiceModerationState,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VoiceSnapshot {
    pub room_id: String,
    pub viewer_in_voice_room: bool,
    pub members: Vec<VoiceMemberState>,
    /// How long the Call had run. Absent when none is running.
    pub call_length_ms: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VoiceJoinRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_instance_id: Option<String>,
    pub room_id: String,
    pub media: VoiceMediaState,
}

/// What a yes to joining or to changing media carries.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct OwnVoiceState {
    pub state: VoiceMemberState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum VisualMediaKind {
    Camera,
    Screen,
}

/// One member's camera or share.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VisualTarget {
    pub publisher_user_id: String,
    pub kind: VisualMediaKind,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct VisualTargets {
    pub targets: Vec<VisualTarget>,
}

pub type VoiceJoinAck = Answer<OwnVoiceState, Refusal<VoiceJoinError>>;
pub type VoiceSetMediaAck = Answer<OwnVoiceState, Refusal<VoiceSetMediaError>>;
pub type VoiceSetVisualSubscriptionsAck = Answer<VisualTargets, Refusal<VisualSubscriptionError>>;
pub type RtcSignalAck = Answer<Unsaid, Refusal<RtcSignalError>>;
