//! Small words and numbers beside something else.

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};

use crate::look::{Colour, Look};

pub fn mark(text: impl Into<SharedString>, colour: Colour) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
        .text_color(colour)
        .child(text.into())
}

/// How many of something there are.
pub fn count(look: &Look, text: impl Into<SharedString>) -> Div {
    mark(text, look.count_text)
        .px(px(2.))
        .text_size(px(11.))
        .line_height(px(16.5))
        .font_weight(FontWeight::NORMAL)
}

/// Messages not read yet. Those that mention the member stand out.
pub fn unread(look: &Look, text: impl Into<SharedString>, mentions: bool) -> Div {
    let (fill, colour) = if mentions {
        (look.mentions, look.mentions_text)
    } else {
        (look.unread, look.unread_text)
    };
    mark(text, colour)
        .min_w(px(18.))
        .px(px(5.))
        .py(px(2.))
        .rounded_full()
        .bg(fill)
        .text_size(px(11.))
        .line_height(px(16.5))
        .font_weight(FontWeight::BOLD)
}

/// What an Account is, such as the owner or a Bot.
pub fn tag(look: &Look, text: impl Into<SharedString>) -> Div {
    mark(text, look.tag_text)
        .px(px(7.))
        .py(px(1.))
        .rounded_full()
        .border_1()
        .border_color(look.tag_border)
        .text_size(px(11.))
        .line_height(px(16.5))
        .font_weight(FontWeight::SEMIBOLD)
}

/// Beside the name of a Bot.
pub fn bot(look: &Look, text: impl Into<SharedString>) -> Div {
    mark(text, look.bot_tag_text)
        .px(px(6.))
        .py(px(3.))
        .rounded_full()
        .border_1()
        .border_color(look.bot_tag_border)
        .bg(look.bot_tag)
        .text_size(px(10.))
        .line_height(px(10.))
        .font_weight(FontWeight::BOLD)
}

/// On a picture that is being shared.
pub fn live(look: &Look, text: impl Into<SharedString>) -> Div {
    mark(text, look.live_badge_text)
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(look.live_badge)
        .text_size(px(11.))
        .line_height(px(16.))
        .font_weight(FontWeight::BOLD)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pill {
    Live,
    Online,
    Warn,
    Danger,
}

/// How something is doing.
pub fn pill(look: &Look, text: impl Into<SharedString>, pill: Pill) -> Div {
    let (fill, border, colour) = match pill {
        Pill::Live => (look.pill_live, look.pill_live_border, look.fg),
        Pill::Online => (Colour::NONE, look.pill_online_border, look.fg),
        Pill::Warn => (Colour::NONE, look.pill_warn_border, look.pill_warn_text),
        Pill::Danger => (
            look.pill_danger,
            look.pill_danger_border,
            look.pill_danger_text,
        ),
    };
    mark(text, colour)
        .px(px(9.))
        .py(px(5.))
        .rounded_full()
        .border_1()
        .border_color(border)
        .bg(fill)
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(FontWeight(590.))
}
