//! Channels and the categories they are in.

use serde::Deserialize;

words! {
    pub enum RoomKind {
        Text = "text",
        Voice = "voice",
    }
}

/// A channel as this member may see it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CategorySummary {
    pub id: String,
    pub server_id: String,
    pub name: String,
    pub position: i64,
}
