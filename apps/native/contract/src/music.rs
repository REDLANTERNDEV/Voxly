//! What a member asks of the Music bot, and the Queue everyone in the channel sees.

use serde::{Deserialize, Serialize};

use crate::{Answer, Refusal};

words! {
    /// What happened to the Queue. The last three are the bot's own, and name no member.
    pub enum MusicSetLogAction {
        Added = "added",
        Skipped = "skipped",
        Removed = "removed",
        Paused = "paused",
        Resumed = "resumed",
        FailedUnavailable = "failedUnavailable",
        FailedSource = "failedSource",
        FailedBot = "failedBot",
    }

    pub enum MusicControlError {
        RoomNotFound = "room_not_found",
        NotInVoiceRoom = "not_in_voice_room",
        AfkRoom = "afk_room",
        NoMusicBot = "no_music_bot",
        BotOffline = "bot_offline",
        UnsupportedLink = "unsupported_link",
        TrackUnavailable = "track_unavailable",
        LiveStream = "live_stream",
        TrackTooLong = "track_too_long",
        ExtractorFailed = "extractor_failed",
        BotTimeout = "bot_timeout",
        QueueFull = "queue_full",
        BotFailed = "bot_failed",
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum MusicCommand {
    /// A link or a name. Only the bot decides which (ADR-0007).
    Add {
        input: String,
    },
    Play,
    Stop,
    Skip {
        entry_id: String,
    },
    Remove {
        entry_id: String,
    },
    Leave,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MusicTrackSummary {
    pub id: String,
    pub title: String,
    pub duration_seconds: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct MusicSearchResult {
    pub track: MusicTrackSummary,
    pub channel: String,
    /// Handed back unread to play this one.
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MusicQueueEntry {
    pub entry_id: String,
    pub track: MusicTrackSummary,
    pub requested_by_user_id: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MusicSetLogLine {
    pub line_id: String,
    pub action: MusicSetLogAction,
    pub requested_by_user_id: Option<String>,
    pub track_title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct MusicQueueState {
    /// The first is playing or paused.
    pub entries: Vec<MusicQueueEntry>,
    pub playing: bool,
    pub log: Vec<MusicSetLogLine>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum MusicAnswer {
    Track { track: Option<MusicTrackSummary> },
    Results { results: Vec<MusicSearchResult> },
}

pub type MusicControlAck = Answer<MusicAnswer, Refusal<MusicControlError>>;
