//! Servers, their channels, and the categories those are in.
//!
//! None of these implements `Debug`: a channel's name must not reach the log, since the
//! member may lose sight of the channel.

use serde::Deserialize;

use crate::people::UserRole;

words! {
    pub enum RoomKind {
        Text = "text",
        Voice = "voice",
    }
}

/// A Server the Account is a member of.
#[derive(Clone, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JoinedServer {
    pub id: String,
    pub name: String,
    /// The member's own here.
    pub role: UserRole,
    /// What they are called here only. Without it, the account nickname shows.
    pub nickname: Option<String>,
    pub mention_code: Option<String>,
    pub afk_timeout_minutes: u32,
}

/// A channel as this member may see it.
#[derive(Clone, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RoomSummary {
    pub id: String,
    pub server_id: String,
    pub name: String,
    pub kind: RoomKind,
    pub position: i64,
    pub category_id: Option<String>,
    pub is_afk: bool,
    pub is_private: bool,
    pub listed: bool,
    pub can_enter: bool,
    /// Only for a member who can enter a private channel.
    pub access_user_ids: Option<Vec<String>>,
    pub access_role_ids: Option<Vec<String>>,
}

#[derive(Clone, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CategorySummary {
    pub id: String,
    pub server_id: String,
    pub name: String,
    pub position: i64,
}
