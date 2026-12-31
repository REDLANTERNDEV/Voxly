//! What the pages of a dialog are made of.

use gpui::{App, Div, ElementId, FontWeight, Role, SharedString, Stateful, div, prelude::*, px};

use crate::{look::Look, settings::fonts};

/// The next one below the dialog's own, which is a 2.
pub const SECTION: usize = 3;

pub fn heading(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    level: usize,
    size: f32,
    cx: &App,
) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(level)
        .aria_label(text.clone())
        .font_family(fonts(cx).heading.clone())
        .font_weight(FontWeight(610.))
        .text_size(px(size))
        .line_height(px(size * 1.5))
        .child(text)
}

/// A line that explains something.
pub fn quiet(look: &Look, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(look.muted)
        .child(text.into())
}

/// Holds what belongs together.
pub fn card(look: &Look) -> Div {
    div().p(px(14.)).rounded(px(10.)).bg(look.bg)
}
