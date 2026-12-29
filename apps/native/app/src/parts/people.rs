//! How a person, their Roles and Voxly itself are shown.

use gpui::{App, Div, FontWeight, Role, SharedString, div, img, prelude::*, px};

use crate::{
    look::{Colour, Icon, Look, avatar_colour, initial, role_colour},
    settings::{fonts, say},
    web::{icons, look::ROLE_COLOURS, words},
    words::Word,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Online,
    Idle,
    DoNotDisturb,
    Offline,
    /// Seen only by the member who picked it.
    Invisible,
}

impl Presence {
    pub fn word(self) -> Word {
        match self {
            Self::Online => words::PRESENCE_ONLINE,
            Self::Idle => words::PRESENCE_IDLE,
            Self::DoNotDisturb => words::PRESENCE_DND,
            Self::Offline => words::PRESENCE_OFFLINE,
            Self::Invisible => words::PRESENCE_INVISIBLE,
        }
    }
}

/// Whose avatar it is.
pub enum Whose<'a> {
    Account {
        id: &'a str,
        name: &'a str,
    },
    /// It has neither a colour nor a letter left.
    Deleted,
}

/// A round letter avatar. `behind` is the surface it stands on, which rings the mark.
pub struct Avatar<'a> {
    pub whose: Whose<'a>,
    pub size: f32,
    pub speaking: bool,
    pub presence: Option<Presence>,
    pub behind: Colour,
}

impl Avatar<'_> {
    pub fn draw(self, look: &Look, cx: &App) -> Div {
        let (account, fill, colour, letter) = match self.whose {
            Whose::Account { id, name } => (
                id,
                avatar_colour(id),
                look.avatar_tinted_text,
                initial(name),
            ),
            Whose::Deleted => ("", look.avatar, look.avatar_text, "—".into()),
        };
        let circle = div()
            .size_full()
            .rounded_full()
            .border_1()
            .border_color(if self.speaking {
                look.speaking
            } else {
                look.avatar_border
            })
            .bg(fill)
            .flex()
            .items_center()
            .justify_center()
            .font_family(fonts(cx).heading.clone())
            .font_weight(FontWeight(610.))
            // Within a pixel or so of each size the web has: 12 up to 30, 19 at 52, 28 at 84.
            .text_size(px(12. + (self.size - 30.).max(0.) * 0.3))
            .line_height(gpui::relative(1.))
            .text_color(colour)
            .child(letter);
        // A border is drawn over what is inside it, so the mark stands beside the circle.
        div()
            .relative()
            .flex_none()
            .size(px(self.size))
            .when(self.speaking, |avatar| {
                avatar.child(
                    div()
                        .absolute()
                        .inset(px(-3.))
                        .rounded_full()
                        .border(px(3.))
                        .border_color(look.speaking_ring),
                )
            })
            .child(circle)
            .children(
                self.presence
                    .map(|presence| presence_mark(look, account, presence, self.behind, cx)),
            )
    }
}

/// A colour and a shape of its own for each, and its name for a screen reader.
fn presence_mark(
    look: &Look,
    account: &str,
    presence: Presence,
    behind: Colour,
    cx: &App,
) -> impl IntoElement + use<> {
    let fill = match presence {
        Presence::Online => look.presence_online,
        Presence::Idle => look.presence_idle,
        Presence::DoNotDisturb => look.presence_dnd,
        Presence::Offline => look.presence_offline,
        Presence::Invisible => look.presence_invisible,
    };
    let mark = div()
        .size(px(7.))
        .rounded_full()
        .bg(fill)
        .flex()
        .items_center()
        .justify_center();
    let mark = match presence {
        Presence::DoNotDisturb => mark.child(
            div()
                .w(px(5.))
                .h(px(2.))
                .rounded(px(1.))
                .bg(look.presence_dnd_bar),
        ),
        Presence::Invisible => mark
            .border(px(2.5))
            .border_color(look.presence_invisible_ring),
        _ => mark,
    };
    div()
        .id(SharedString::from(format!("presence-{account}")))
        .role(Role::Image)
        .aria_label(say(presence.word(), cx))
        .absolute()
        .right_0()
        .bottom_0()
        .size(px(11.))
        .rounded_full()
        .bg(behind)
        .flex()
        .items_center()
        .justify_center()
        .when(presence == Presence::Offline, |mark| mark.opacity(0.55))
        .child(mark)
}

/// A name in the colour of a Role, moved toward the text so that it can be read. The
/// colour is as the server names it; without one it is an ordinary name.
pub fn tinted(look: &Look, name: impl Into<SharedString>, colour: Option<&str>) -> Div {
    let text = role_colour(colour).map_or(look.fg, |index| look.role_names[index]);
    div().text_color(text).child(name.into())
}

/// A Role as the server describes it.
pub struct Label {
    pub name: SharedString,
    pub colour: Option<&'static str>,
}

/// A member's Roles, highest first. The dot repeats the colour; the name says the rest.
pub fn role_labels(look: &Look, roles: Vec<Label>, cx: &App) -> impl IntoElement {
    let labels = roles.into_iter().enumerate().map(|(index, role)| {
        let dot = div().flex_none().size(px(10.)).rounded_full();
        div()
            .id(("role", index))
            .role(Role::ListItem)
            .aria_label(role.name.clone())
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(8.))
            .py(px(1.))
            .rounded_full()
            .border_1()
            .border_color(look.role_label_border)
            .text_size(px(12.))
            .line_height(px(18.))
            .child(match role_colour(role.colour) {
                Some(index) => dot.bg(ROLE_COLOURS[index].1),
                None => dot.border(px(1.5)).border_color(look.role_dot_plain),
            })
            .child(tinted(look, role.name, role.colour))
    });
    div()
        .id("roles")
        .role(Role::List)
        .aria_label(say(words::MEMBER_ROLES, cx))
        .flex()
        .flex_wrap()
        .gap(px(4.))
        .children(labels)
}

/// Who made an Invite. `None` once their Account is deleted.
pub fn inviter(person: Option<(SharedString, Option<SharedString>)>, cx: &App) -> Div {
    let (name, code) = match person {
        Some((name, code)) => (name, code),
        None => (say(words::COMMON_DELETED_MEMBER, cx).into(), None),
    };
    div()
        .flex()
        .child(div().font_weight(FontWeight::BOLD).child(name))
        .children(code.map(|code| {
            div()
                .font_family(fonts(cx).code.clone())
                // The web puts a space of this font before it.
                .child(format!(" #{code}"))
        }))
}

/// Voxly's mark, in the one of its two colours that can be seen.
pub fn mark(look: &Look) -> Icon {
    if look.bg == crate::web::look::LIGHT.bg {
        icons::BRAND_ON_LIGHT
    } else {
        icons::BRAND_ON_DARK
    }
}

/// The mark and the name of Voxly, or of an Installation.
pub fn brand(look: &Look, name: SharedString, below: Option<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .flex_none()
                .size(px(28.))
                .rounded(px(6.))
                .border_1()
                .border_color(look.rail_border)
                .bg(look.rail_bg)
                .child(img(mark(look).path()).size_full()),
        )
        .child(
            div()
                .child(
                    div()
                        .font_family(fonts(cx).heading.clone())
                        .font_weight(FontWeight(610.))
                        .text_size(px(14.))
                        .line_height(px(16.1))
                        .child(name),
                )
                .children(below.map(|below| {
                    div()
                        .text_size(px(12.))
                        .line_height(px(13.8))
                        .text_color(look.muted)
                        .child(below)
                })),
        )
}
