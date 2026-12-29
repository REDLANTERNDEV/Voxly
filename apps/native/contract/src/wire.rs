//! What the server says about channels and the people in them.
//!
//! In `packages/shared`, `Media` is `VoiceMediaState`, `Moderation` is
//! `VoiceModerationState`, `Person` is `PresenceUser`, `Member` is
//! `VoiceMemberState` and `Snapshot` is `VoiceSnapshot`.

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct User {
    pub id: String,
    pub nickname: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    pub id: String,
    pub server_id: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub is_afk: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Media {
    pub mic: bool,
    pub camera: bool,
    pub screen: bool,
    pub deafened: bool,
    pub speaking: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Moderation {
    pub muted: bool,
    pub deafened: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub user_id: String,
    pub nickname: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    #[serde(default)]
    pub media_instance_id: Option<String>,
    pub user: Person,
    pub media: Media,
    #[serde(default)]
    pub moderation: Moderation,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub room_id: String,
    pub viewer_in_voice_room: bool,
    pub members: Vec<Member>,
}
