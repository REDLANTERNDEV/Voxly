//! What the cards about people are made of.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, FontWeight, Role, SharedString, Task, Window,
    div, prelude::*, px,
};

use super::{
    Control, Focus,
    people::{Avatar, Presence, Whose, presence_mark},
    place::Place,
};
use crate::look::{Colour, Icon, Look, banner_colour};

/// How long it says that something was copied.
const COPIED: std::time::Duration = std::time::Duration::from_millis(1800);

/// Whether something has just been copied.
#[derive(Default)]
pub struct Copied(Option<Task<()>>);

impl Copied {
    pub fn is_new(&self) -> bool {
        self.0.is_some()
    }

    /// `of` finds it again when the time is over.
    pub fn now<T: 'static>(cx: &mut Context<T>, of: fn(&mut T) -> &mut Self) -> Self {
        cx.notify();
        Self(Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = this.update(cx, |this, cx| {
                of(this).0 = None;
                cx.notify();
            });
        })))
    }
}

/// What stands before the words of a row.
#[derive(Clone, Copy)]
pub enum Lead {
    Icon(Icon),
    Presence(Presence),
}

type Press = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Something to do in the card of the member themselves.
#[derive(IntoElement)]
pub struct CardRow {
    look: &'static Look,
    id: ElementId,
    lead: Lead,
    label: SharedString,
    note: Option<SharedString>,
    detail: Option<SharedString>,
    danger: bool,
    disabled: bool,
    opens: Option<(bool, Place)>,
    /// Whether it is the first in its section, and the last.
    ends: (bool, bool),
    press: Press,
}

impl CardRow {
    pub fn new(
        look: &'static Look,
        id: impl Into<ElementId>,
        lead: Lead,
        label: impl Into<SharedString>,
        press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            look,
            id: id.into(),
            lead,
            label: label.into(),
            note: None,
            detail: None,
            danger: false,
            disabled: false,
            opens: None,
            ends: (false, false),
            press: Rc::new(press),
        }
    }

    /// At its end.
    pub fn note(mut self, note: Option<impl Into<SharedString>>) -> Self {
        self.note = note.map(Into::into);
        self
    }

    /// Below the label.
    pub fn detail(mut self, detail: Option<SharedString>) -> Self {
        self.detail = detail;
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// It opens a menu at that place, and whether that is open now.
    pub fn opens(mut self, open: bool, place: &Place) -> Self {
        self.opens = Some((open, place.clone()));
        self
    }
}

impl RenderOnce for CardRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = self.look;
        let faint = |colour: Colour| {
            if self.disabled {
                colour.over(look.surface_2, 0.55)
            } else {
                colour
            }
        };
        let (text, icon) = match self.danger {
            true => (look.danger, look.danger),
            false => (look.fg, look.muted),
        };
        let (text, icon) = (faint(text), faint(icon));
        let mut more = self.detail.iter().chain(&self.note);
        let more = more.next().cloned();
        let press = self.press;
        Control {
            look,
            id: self.id,
            role: Role::Button,
            name: self.label.clone(),
            radius: 0.,
            border: 0.,
            disabled: self.disabled,
            focus: Focus::Inside,
            handle: None,
        }
        .build(window, cx)
        .when_some(more, |row, more| row.aria_description(more))
        .when_some(self.opens.clone(), |row, (open, place)| {
            row.aria_expanded(open)
                .child(place.mark())
                .when(open, |row| row.bg(look.account_row_hover))
        })
        // The section does not cut a row to its corners.
        .when(self.ends.0, |row| row.rounded_t(px(10.)))
        .when(self.ends.1, |row| row.rounded_b(px(10.)))
        .min_h(px(42.))
        .px(px(12.))
        .py(px(8.))
        .flex()
        .items_center()
        .gap(px(10.))
        .text_size(px(14.))
        .line_height(px(21.))
        .text_color(text)
        .child(match self.lead {
            Lead::Icon(glyph) => glyph.draw(15., icon).into_any_element(),
            Lead::Presence(presence) => {
                presence_mark(look, presence, 11., 0., look.surface).into_any_element()
            }
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(self.label)
                .children(self.detail.map(|detail| {
                    div()
                        .text_size(px(11.))
                        .line_height(px(16.5))
                        .text_color(look.muted)
                        .child(detail)
                })),
        )
        .children(self.note.map(|note| {
            div()
                .flex_none()
                .text_size(px(12.))
                .text_color(look.muted)
                .child(note)
        }))
        .when(self.opens.is_some(), |row| {
            row.child(div().text_size(px(15.)).text_color(look.muted).child("›"))
        })
        .when(!self.disabled, |row| {
            row.hover(|style| style.bg(look.account_row_hover))
                .on_click(move |event, window, cx| press(event, window, cx))
        })
    }
}

/// Rows that belong together.
pub fn section(look: &Look, rows: impl IntoIterator<Item = CardRow>) -> AnyElement {
    let mut rows: Vec<_> = rows.into_iter().collect();
    let last = rows.len().saturating_sub(1);
    for (index, row) in rows.iter_mut().enumerate() {
        row.ends = (index == 0, index == last);
    }
    div()
        .rounded(px(10.))
        .overflow_hidden()
        .bg(look.surface_2)
        .flex()
        .flex_col()
        .children(rows)
        .into_any_element()
}

/// The top of a card: a banner in the colour of the Account, and the avatar half over it.
pub fn face(
    look: &Look,
    (id, name): (&str, &str),
    presence: Option<Presence>,
    size: f32,
    behind: Colour,
    cx: &App,
) -> AnyElement {
    let avatar = Avatar {
        whose: Whose::Account { id, name },
        size,
        speaking: false,
        presence,
        behind,
    };
    // Each as high as the web's, and as far to the side.
    let (height, up, aside) = if size > 90. {
        (96., 46., 18.)
    } else {
        (76., 44., 14.)
    };
    div()
        .child(
            div()
                .h(px(height))
                .rounded_t(px(11.))
                .bg(banner_colour(look, id)),
        )
        .child(
            div()
                .mt(px(-up))
                .pl(px(aside))
                .flex()
                .child(avatar.draw(look, cx)),
        )
        .into_any_element()
}

/// One thing a card knows of somebody.
pub fn fact(
    look: &Look,
    id: &'static str,
    title: impl Into<SharedString>,
    value: impl IntoElement,
) -> impl IntoElement {
    let title = title.into();
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(title.clone())
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(FontWeight(650.))
                .text_color(look.muted)
                .child(title),
        )
        .child(value)
}
