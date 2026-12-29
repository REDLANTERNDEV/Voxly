//! Mentions, and the rules about their ranges in a message's text.
//!
//! Ranges count UTF-16 units, as JavaScript does, not bytes or characters.

use serde::{Deserialize, Serialize};

words! {
    pub enum RoleKind {
        Everyone = "everyone",
        Admin = "admin",
    }

    /// The fixed palette. Anything else is refused by the server.
    pub enum RoleColor {
        Red = "#d93f3f",
        Orange = "#d9661a",
        Mustard = "#a8800a",
        Green = "#2f9e5b",
        Teal = "#14958a",
        Blue = "#2b7fd4",
        Indigo = "#5865e0",
        Purple = "#8e52c9",
        Pink = "#c9408f",
        Grey = "#7a8591",
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum MentionTarget {
    Person { user_id: String },
    Everyone,
    Here,
    Role { role_id: String },
}

/// A Mention as its author sends it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct MessageMentionInput {
    #[serde(flatten)]
    pub target: MentionTarget,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub start: u32,
    pub end: u32,
}

/// A Mention as everyone receives it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MessageMention {
    #[serde(flatten)]
    pub target: MentionTarget,
    pub id: String,
    pub start: u32,
    pub end: u32,
    pub nickname: String,
    pub mention_code: String,
    pub author_deleted: bool,
    pub recipient_ids: Vec<String>,
    /// `None` while the Role keeps its seeded name, and once it is deleted.
    pub role_name: Option<String>,
    pub role_color: Option<RoleColor>,
    pub role_kind: Option<RoleKind>,
    pub role_deleted: Option<bool>,
}

/// Whether the ranges are in order, apart, inside `body`, and each on an `@`.
pub fn valid_mention_ranges(body: &str, mentions: &[MessageMentionInput]) -> bool {
    let body: Vec<u16> = body.encode_utf16().collect();
    let mut previous_end = 0;
    mentions.iter().all(|mention| {
        let (start, end) = (mention.start as usize, mention.end as usize);
        if start < previous_end || end <= start || end > body.len() {
            return false;
        }
        previous_end = end;
        let label = &body[start..end];
        label[0] == u16::from(b'@')
            && match mention.target {
                MentionTarget::Person { .. } => true,
                MentionTarget::Everyone => label.iter().copied().eq("@everyone".encode_utf16()),
                MentionTarget::Here => label.iter().copied().eq("@here".encode_utf16()),
                // The server also holds a Role's label to that Role's name.
                MentionTarget::Role { .. } => label.len() > 1,
            }
    })
}

/// `body` with every Mention under its current name, and the ranges that fit it.
pub fn rewrite_mention_labels(
    body: &str,
    mentions: &[MessageMention],
) -> (String, Vec<MessageMention>) {
    let body: Vec<u16> = body.encode_utf16().collect();
    // Ranges from a server need not fit, and must not stop the app.
    let part = |start: usize, end: usize| {
        let end = end.min(body.len());
        &body[start.min(end)..end]
    };
    let mut result = Vec::with_capacity(body.len());
    let mut offset = 0;
    let rewritten = mentions
        .iter()
        .map(|mention| {
            let (from, to) = (mention.start as usize, mention.end as usize);
            result.extend_from_slice(part(offset, from));
            let start = result.len() as u32;
            let label = match &mention.target {
                MentionTarget::Person { .. } if mention.author_deleted => {
                    Some(format!("@#{}", mention.mention_code))
                }
                MentionTarget::Person { .. } => Some(format!("@{}", mention.nickname)),
                MentionTarget::Everyone => Some("@everyone".into()),
                MentionTarget::Here => Some("@here".into()),
                // A Role keeps the label it was written with until it has a name of its own.
                MentionTarget::Role { .. } => mention
                    .role_name
                    .as_ref()
                    .filter(|name| !name.is_empty() && mention.role_deleted != Some(true))
                    .map(|name| format!("@{name}")),
            };
            match label {
                Some(label) => result.extend(label.encode_utf16()),
                None => result.extend_from_slice(part(from, to)),
            }
            offset = to;
            MessageMention {
                start,
                end: result.len() as u32,
                ..mention.clone()
            }
        })
        .collect();
    result.extend_from_slice(part(offset, body.len()));
    (String::from_utf16_lossy(&result), rewritten)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_that_do_not_fit_the_text_are_no_reason_to_stop() {
        let mention = MessageMention {
            target: MentionTarget::Role {
                role_id: "r".into(),
            },
            id: "m".into(),
            start: 9,
            end: 4,
            nickname: String::new(),
            mention_code: String::new(),
            author_deleted: false,
            recipient_ids: Vec::new(),
            role_name: None,
            role_color: None,
            role_kind: None,
            role_deleted: None,
        };
        let (body, _) = rewrite_mention_labels("@Role", &[mention]);
        // What `slice` makes of it in JavaScript.
        assert_eq!(body, "@Rolee");
    }
}
