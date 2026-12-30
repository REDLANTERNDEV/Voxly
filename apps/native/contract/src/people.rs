//! Accounts, and who is present as whom.

use serde::{Deserialize, Serialize};

words! {
    pub enum UserRole {
        Owner = "owner",
        Member = "member",
    }

    /// What others see. An invisible member is absent, like one who is offline.
    pub enum PresenceStatus {
        Online = "online",
        Idle = "idle",
        Dnd = "dnd",
    }

    /// The Status a member picked, which only they are told.
    pub enum PresenceChoice {
        Online = "online",
        Idle = "idle",
        Dnd = "dnd",
        Invisible = "invisible",
    }

    /// The two Roles every Server has. The others are made by members.
    pub enum RoleKind {
        Everyone = "everyone",
        Admin = "admin",
    }

    pub enum Permission {
        CreateInvites = "createInvites",
        ManageChannels = "manageChannels",
        ManageServer = "manageServer",
        ManageRoles = "manageRoles",
        ManageMembers = "manageMembers",
        VoiceModeration = "voiceModeration",
        MoveMembers = "moveMembers",
        ManageMessages = "manageMessages",
        ManageInvites = "manageInvites",
        ViewAuditLog = "viewAuditLog",
        Administrator = "administrator",
    }

    pub enum AccountDeletedReason {
        RequestApproved = "request_approved",
        OwnerInitiated = "owner_initiated",
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PublicUser {
    pub id: String,
    pub nickname: String,
    pub role: UserRole,
    pub banned_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PresenceUser {
    pub mention_code: Option<String>,
    pub user_id: String,
    pub nickname: String,
    pub role: UserRole,
    /// `@everyone` is left out; everyone holds it.
    pub role_ids: Option<Vec<String>>,
    /// Without one, the member is online.
    pub status: Option<PresenceStatus>,
    /// Without it, a person.
    pub is_bot: Option<bool>,
}

#[derive(Clone, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RoleSummary {
    pub id: String,
    pub server_id: String,
    /// Without one, each client words it by its kind.
    pub name: Option<String>,
    pub color: Option<String>,
    /// The highest is first in every list.
    pub position: i64,
    /// Those who hold it have a group of their own among the members.
    pub separate: bool,
    pub permissions: Vec<Permission>,
    pub kind: Option<RoleKind>,
    pub mentionable: bool,
}

/// What a Profile card asks for: one person, as this member may see them.
#[derive(Clone, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MemberProfile {
    pub user_id: String,
    pub account_nickname: String,
    pub joined_at: String,
    /// Only those both are in.
    pub mutual_servers: Vec<MutualServer>,
}

#[derive(Clone, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct MutualServer {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PresenceChoiceState {
    pub status: PresenceChoice,
    pub until: Option<String>,
}

/// Online never runs out; the others say for how long.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum PresenceChoiceRequest {
    Online,
    Idle { duration: PresenceDuration },
    Dnd { duration: PresenceDuration },
    Invisible { duration: PresenceDuration },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(
    tag = "mode",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum PresenceDuration {
    Timed { duration_minutes: u32 },
    Indefinite,
}
