//! Messages, and what hangs on them.

use serde::Deserialize;

use crate::mention::MessageMention;

words! {
    /// A row without words of its own is worded by each client in its language.
    pub enum ChatMessageKind {
        Message = "message",
        MemberJoined = "memberJoined",
        MessagePinned = "messagePinned",
    }
}

/// The message a reply answers, as it reads now.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChatMessageReply {
    pub kind: ChatMessageKind,
    pub message_id: String,
    pub user_id: String,
    pub nickname: String,
    pub author_deleted: bool,
    pub body: String,
    pub mentions: Vec<MessageMention>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub kind: ChatMessageKind,
    pub mentions: Vec<MessageMention>,
    pub reaction_state: MessageReactionState,
    pub pinned_at: Option<String>,
    pub server_id: String,
    pub sequence: u64,
    pub id: String,
    pub room_id: String,
    pub user_id: String,
    pub nickname: String,
    pub author_deleted: bool,
    pub body: String,
    pub created_at: String,
    pub edited_at: Option<String>,
    pub suppressed_embed_keys: Vec<String>,
    /// Set for every reply. Without `reply_to`, the message it answers is gone.
    pub reply_to_message_id: Option<String>,
    pub reply_to: Option<ChatMessageReply>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MessageReaction {
    pub emoji: String,
    pub user_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct MessageReactionState {
    pub version: u64,
    pub reactions: Vec<MessageReaction>,
}

/// All of a message's reactions, never only what changed.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MessageReactionsEvent {
    pub version: u64,
    pub reactions: Vec<MessageReaction>,
    pub server_id: String,
    pub room_id: String,
    pub message_id: String,
}
