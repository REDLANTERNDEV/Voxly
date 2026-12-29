//! Voxly's dark palette, copied from `apps/web/src/visual-refresh.css`, and the
//! few shapes the window needs.

use gpui::{
    App, ClickEvent, Div, ElementId, Role, SharedString, Stateful, Window, div, prelude::*, px, rgb,
};

pub const BG: u32 = 0x0b0d10;
pub const SURFACE: u32 = 0x12161b;
pub const RAISED: u32 = 0x171c22;
pub const CONTROL: u32 = 0x202730;
pub const CONTROL_HOVER: u32 = 0x2c3540;
pub const BORDER: u32 = 0x2f3944;
pub const BORDER_SOFT: u32 = 0x242e38;
pub const FG: u32 = 0xf2f4f7;
pub const MUTED: u32 = 0x98a6b5;
pub const ACCENT: u32 = 0xe1e8ef;
pub const ACCENT_ON: u32 = 0x0b0d10;
pub const DANGER: u32 = 0xf0525b;
pub const SPEAKING: u32 = 0x35c98a;
pub const SCENE: u32 = 0x080d12;

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    Accent,
    Danger,
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tone: Tone,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    let (fill, hover, text) = match tone {
        Tone::Plain => (CONTROL, CONTROL_HOVER, FG),
        Tone::Accent => (ACCENT, 0xffffff, ACCENT_ON),
        Tone::Danger => (DANGER, 0xf4757c, ACCENT_ON),
    };
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .tab_index(0)
        .h(px(40.))
        .px_4()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(10.))
        .bg(rgb(fill))
        .text_color(rgb(text))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover)))
        .focus_visible(|style| style.border_2().border_color(rgb(ACCENT)))
        .on_click(on_click)
        .child(label)
}

pub fn initial(name: &str) -> String {
    name.chars()
        .next()
        .map(|first| first.to_uppercase().collect())
        .unwrap_or_default()
}
