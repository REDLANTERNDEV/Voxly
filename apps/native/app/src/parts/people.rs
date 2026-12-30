//! How a person, their Roles and Voxly itself are shown.

use gpui::{AnyElement, App, Div, FontWeight, Role, SharedString, div, img, prelude::*, px};
pub use voxly_client::roster::Presence;

use crate::{
    look::{Colour, Icon, Look, avatar_colour, initial, role_colour},
    parts::{marks, tip::Tip},
    settings::{fonts, language, say},
    web::{icons, look::ROLE_COLOURS, words},
    words::Word,
};

pub fn presence_word(presence: Presence) -> Word {
    match presence {
        Presence::Online => words::PRESENCE_ONLINE,
        Presence::Idle => words::PRESENCE_IDLE,
        Presence::DoNotDisturb => words::PRESENCE_DND,
        Presence::Offline => words::PRESENCE_OFFLINE,
        Presence::Invisible => words::PRESENCE_INVISIBLE,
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

/// A round letter avatar. `behind` is the surface it stands on, which rings the mark, and
/// also an avatar so large that it lies half over a banner. The mark is only seen: what a
/// row or a card says of somebody has the word.
pub struct Avatar<'a> {
    pub whose: Whose<'a>,
    pub size: f32,
    pub speaking: bool,
    pub presence: Option<Presence>,
    pub behind: Colour,
}

/// What is left of the colours of somebody who is not there, and of the rest of their row.
pub const AWAY: (f32, f32) = (0.35, 0.52);

impl Avatar<'_> {
    pub fn draw(self, look: &Look, cx: &App) -> Div {
        self.draw_with(look, 1., cx)
    }

    /// Among the members, of somebody who is not there.
    pub fn draw_away(self, look: &Look, cx: &App) -> Div {
        self.draw_with(look, AWAY.0, cx).opacity(AWAY.1)
    }

    fn draw_with(self, look: &Look, saturation: f32, cx: &App) -> Div {
        let (fill, colour, letter) = match self.whose {
            Whose::Account { id, name } => {
                let fill = avatar_colour(id).saturated(saturation);
                (fill, look.avatar_tinted_text, initial(name))
            }
            Whose::Deleted => (look.avatar, look.avatar_text, "—".into()),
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
            .when(self.size > 80., |avatar| {
                avatar.rounded_full().bg(self.behind).p(px(6.))
            })
            .child(circle)
            .children(self.presence.map(|presence| {
                // The last is how far inside the corner it is.
                let (size, ring, inside) = match self.size {
                    size if size > 90. => (24., 4., 8.),
                    size if size > 80. => (22., 4., 6.),
                    size if size > 50. => (16., 3., 0.),
                    _ => (11., 2., 0.),
                };
                presence_mark(look, presence, size, ring, self.behind)
                    .absolute()
                    .right(px(inside))
                    .bottom(px(inside))
            }))
    }
}

/// A colour and a shape of its own for each. `size` counts the ring of `behind` around it.
pub fn presence_mark(look: &Look, presence: Presence, size: f32, ring: f32, behind: Colour) -> Div {
    let fill = match presence {
        Presence::Online => look.presence_online,
        Presence::Idle => look.presence_idle,
        Presence::DoNotDisturb => look.presence_dnd,
        Presence::Offline => look.presence_offline,
        Presence::Invisible => look.presence_invisible,
    };
    let mark = div()
        .size(px(size - 2. * ring))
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
        .flex_none()
        .size(px(size))
        .rounded_full()
        .bg(behind)
        .flex()
        .items_center()
        .justify_center()
        .when(presence == Presence::Offline, |mark| mark.opacity(0.55))
        .child(mark)
}

pub fn tint(look: &Look, colour: Option<&str>) -> Colour {
    role_colour(colour).map_or(look.fg, |index| look.role_names[index])
}

/// A name in the colour of a Role, moved toward the text so that it can be read. The
/// colour is as the server names it; without one it is an ordinary name.
pub fn tinted(look: &Look, name: impl Into<SharedString>, colour: Option<&str>) -> Div {
    div().text_color(tint(look, colour)).child(name.into())
}

/// After a name: the crown of a Server's owner, and what marks a Bot.
pub fn standing(look: &'static Look, owner: bool, bot: bool, cx: &App) -> Vec<AnyElement> {
    let mark = |id: &'static str, word: Word, child: AnyElement| {
        let word = say(word, cx);
        let mark = div().id(id).flex_none().tooltip(Tip::on_hover(look, word));
        mark.child(child).into_any_element()
    };
    let crown = || icons::CROWN.draw(13., look.warn).into_any_element();
    let bot_tag = || {
        let text = language(cx).capitals(say(words::COMMON_BOT, cx));
        marks::bot(look, text).into_any_element()
    };
    let crown = owner.then(|| mark("crown", words::MEMBER_SERVER_OWNER, crown()));
    let bot = bot.then(|| mark("bot", words::MEMBER_BOT_ROLE, bot_tag()));
    crown.into_iter().chain(bot).collect()
}

/// A Role as the server describes it.
pub struct Label {
    pub name: SharedString,
    pub colour: Option<SharedString>,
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
            .child(match role_colour(role.colour.as_deref()) {
                Some(index) => dot.bg(ROLE_COLOURS[index].1),
                None => dot.border(px(1.5)).border_color(look.role_dot_plain),
            })
            .child(tinted(look, role.name, role.colour.as_deref()))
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
