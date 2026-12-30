use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, FontWeight, Role, SharedString, Toggled, Window, div,
    prelude::*, px,
};

use super::{Control, Focus, Press, dimmed, tip::Tip};
use crate::{
    look::{Colour, Icon, Look},
    settings::fonts,
    words::Language,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Primary,
    Ghost,
    Danger,
}

/// A button that says what it does.
#[derive(IntoElement)]
pub struct Button {
    look: &'static Look,
    id: ElementId,
    label: SharedString,
    spoken: Option<SharedString>,
    tone: Tone,
    icon: Option<Icon>,
    disabled: bool,
    focus: Option<FocusHandle>,
    opens: Option<bool>,
    press: Press,
}

impl Button {
    pub fn new(
        look: &'static Look,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        tone: Tone,
        press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            look,
            id: id.into(),
            label: label.into(),
            spoken: None,
            tone,
            icon: None,
            disabled: false,
            focus: None,
            opens: None,
            press: Rc::new(press),
        }
    }

    /// Read out instead of the label, where only what is around the button says what it is
    /// for. It has to contain the label.
    pub fn spoken(mut self, name: impl Into<SharedString>) -> Self {
        self.spoken = Some(name.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// For whoever wants to give it the focus.
    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// It opens a menu, a popover or a dialog, and whether that is open now.
    pub fn opens(mut self, open: bool) -> Self {
        self.opens = Some(open);
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = self.look;
        // Fill, border and text, then the fill and border under the pointer.
        let (fill, border, text, over, over_border) = match self.tone {
            Tone::Primary => (
                look.primary,
                look.primary,
                look.primary_text,
                look.primary_hover,
                look.primary_hover,
            ),
            Tone::Ghost => (
                Colour::NONE,
                look.ghost_border,
                look.fg,
                look.ghost_hover,
                look.ghost_hover_border,
            ),
            Tone::Danger => (
                look.danger_button,
                look.danger_button,
                look.danger_button_text,
                look.danger_button_hover,
                look.danger_button_hover,
            ),
        };
        let (press, disabled) = (self.press, self.disabled);
        let [fill, border, text] = dimmed(look, disabled, [fill, border, text]);
        Control {
            look,
            id: self.id,
            role: Role::Button,
            name: self.spoken.unwrap_or_else(|| self.label.clone()),
            radius: 6.,
            border: 1.,
            disabled,
            focus: Focus::Button,
            handle: self.focus,
        }
        .build(window, cx)
        .when_some(self.opens, |button, open| button.aria_expanded(open))
        .h(px(37.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .border_color(border)
        .bg(fill)
        .text_size(px(14.))
        .line_height(px(21.))
        .font_weight(FontWeight(590.))
        .text_color(text)
        .whitespace_nowrap()
        .max_w_full()
        .children(self.icon.map(|icon| icon.draw(15., text)))
        .child(div().min_w_0().truncate().child(self.label))
        .map(|button| {
            if disabled {
                return button;
            }
            button
                .hover(move |style| style.bg(over).border_color(over_border))
                .on_click(move |event, window, cx| press(event, window, cx))
        })
    }
}

/// What an icon button says about itself besides its name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// It only does something. It is neither on nor off.
    Plain,
    On,
    Off,
    /// On or off, and either way the member silenced themselves with it.
    Silenced {
        pressed: bool,
    },
    /// Someone else did this, and the member cannot undo it.
    Enforced {
        pressed: bool,
    },
    Leave,
}

impl State {
    fn pressed(self) -> Option<bool> {
        match self {
            Self::Plain | Self::Leave => None,
            Self::On => Some(true),
            Self::Off => Some(false),
            Self::Silenced { pressed } | Self::Enforced { pressed } => Some(pressed),
        }
    }
}

/// How much room an icon button takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Size {
    Small,
    /// As the microphone and the headset.
    Large,
    /// An equal share of the row.
    Wide,
    /// As Leave beside the connection.
    Flat,
}

/// A button with an icon only. Its name is read out, and shown under the pointer.
#[derive(IntoElement)]
pub struct IconButton {
    look: &'static Look,
    id: ElementId,
    label: SharedString,
    icon: Icon,
    state: State,
    size: Size,
    disabled: bool,
    focus: Option<FocusHandle>,
    opens: Option<bool>,
    press: Press,
}

impl IconButton {
    pub fn new(
        look: &'static Look,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        icon: Icon,
        press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            look,
            id: id.into(),
            label: label.into(),
            icon,
            state: State::Plain,
            size: Size::Small,
            disabled: false,
            focus: None,
            opens: None,
            press: Rc::new(press),
        }
    }

    pub fn state(mut self, state: State) -> Self {
        self.state = state;
        self
    }

    /// As in the dock and the call bar.
    pub fn large(mut self) -> Self {
        self.size = Size::Large;
        self
    }

    /// As the call's other buttons in the dock.
    pub fn wide(mut self) -> Self {
        self.size = Size::Wide;
        self
    }

    /// As Leave in the dock.
    pub fn flat(mut self) -> Self {
        self.size = Size::Flat;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// For whoever wants to give it the focus.
    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// It opens a menu, a popover or a dialog, and whether that is open now.
    pub fn opens(mut self, open: bool) -> Self {
        self.opens = Some(open);
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = self.look;
        let plain_over = (look.icon_button_hover, look.icon_button_hover_border);
        // Fill, border and icon, then the fill and border under the pointer.
        let (fill, border, icon, (over, over_border)) = match self.state {
            State::Plain => (
                look.icon_button,
                look.icon_button_border,
                look.fg,
                plain_over,
            ),
            State::On => (
                look.icon_button_on,
                look.icon_button_on_border,
                look.fg,
                plain_over,
            ),
            State::Off => (
                look.icon_button_off,
                look.icon_button_border,
                look.icon_button_off_text,
                plain_over,
            ),
            State::Silenced { .. } => (
                look.icon_button_silenced,
                look.icon_button_silenced,
                look.icon_button_silenced_text,
                (
                    look.icon_button_silenced_hover,
                    look.icon_button_silenced_hover,
                ),
            ),
            State::Enforced { .. } => (
                look.icon_button_enforced,
                look.icon_button_enforced_border,
                look.icon_button_enforced_text,
                plain_over,
            ),
            State::Leave => (
                look.leave,
                look.leave,
                look.leave_text,
                (look.leave_hover, look.leave_hover),
            ),
        };
        let (width, height, glyph) = match self.size {
            Size::Small => (Some(38.), 38., 15.),
            Size::Large => (Some(44.), 44., 24.),
            Size::Wide => (None, 44., 24.),
            Size::Flat => (Some(44.), 36., 24.),
        };
        let radius = match (self.state, self.size) {
            (State::Leave, Size::Large) => height / 2.,
            _ => 10.,
        };
        let (press, disabled, state) = (self.press, self.disabled, self.state);
        let [fill, border, icon, line, ring] = dimmed(
            look,
            disabled,
            [
                fill,
                border,
                icon,
                look.icon_button_on_line,
                look.icon_button_enforced_ring,
            ],
        );
        Control {
            look,
            id: self.id,
            role: Role::Button,
            name: self.label.clone(),
            radius,
            border: 1.,
            disabled,
            focus: Focus::Button,
            handle: self.focus,
        }
        .build(window, cx)
        .when_some(state.pressed(), |button, pressed| {
            button.aria_toggled(Toggled::from(pressed))
        })
        .when_some(self.opens, |button, open| button.aria_expanded(open))
        .tooltip(Tip::on_hover(look, self.label))
        .h(px(height))
        .map(|button| match width {
            Some(width) => button.w(px(width)),
            None => button.flex_1(),
        })
        .flex()
        .items_center()
        .justify_center()
        .border_color(border)
        .bg(fill)
        .when(state == State::On, |button| {
            button.child(under_line(line, 9.))
        })
        .when(matches!(state, State::Enforced { .. }), |button| {
            button.child(
                div()
                    .absolute()
                    .inset(px(-3.))
                    .rounded(px(12.))
                    .border_2()
                    .border_color(ring),
            )
        })
        .child(self.icon.draw(glyph, icon))
        .map(|button| {
            if disabled {
                return button;
            }
            button
                .hover(move |style| style.bg(over).border_color(over_border))
                .on_click(move |event, window, cx| press(event, window, cx))
        })
    }
}

/// The two-pixel line inside the bottom edge of something that is on. It bends up into the
/// corners, as an inset shadow does.
fn under_line(colour: Colour, radius: f32) -> impl IntoElement {
    div().absolute().inset_0().rounded(px(radius)).shadow(vec![
        gpui::BoxShadow::new(px(0.), px(-2.), colour.into()).inset(),
    ])
}

type Choose<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// A few choices side by side, one of them made.
#[derive(IntoElement)]
pub struct Segments<T: Copy + PartialEq + 'static> {
    look: &'static Look,
    id: ElementId,
    label: SharedString,
    /// Each with its label, and the language that is in, which decides its capitals.
    options: Vec<(T, SharedString, Language)>,
    chosen: T,
    choose: Choose<T>,
}

impl<T: Copy + PartialEq + 'static> Segments<T> {
    pub fn new(
        look: &'static Look,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: impl IntoIterator<Item = (T, SharedString, Language)>,
        chosen: T,
        choose: impl Fn(T, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            look,
            id: id.into(),
            label: label.into(),
            options: options.into_iter().collect(),
            chosen,
            choose: Rc::new(choose),
        }
    }
}

impl<T: Copy + PartialEq + 'static> RenderOnce for Segments<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = self.look;
        let segments = self.options.into_iter().enumerate().map(|(index, option)| {
            let (value, label, language) = option;
            let on = value == self.chosen;
            let choose = self.choose.clone();
            Control {
                look,
                id: ElementId::NamedInteger(self.id.to_string().into(), index as u64),
                role: Role::Button,
                name: label.clone(),
                radius: 5.,
                border: 1.,
                disabled: false,
                focus: Focus::Outline,
                handle: None,
            }
            .build(window, cx)
            .aria_toggled(Toggled::from(on))
            // Its label and an equal share of what is left. Equal widths cut a long label.
            .flex_auto()
            .min_h(px(36.))
            .px(px(6.))
            .py(px(5.))
            .flex()
            .items_center()
            .justify_center()
            .text_center()
            .border_color(if on {
                look.choice_on_border
            } else {
                Colour::NONE
            })
            .bg(if on { look.choice_on } else { Colour::NONE })
            .font_family(fonts(cx).code.clone())
            .text_size(px(11.))
            .line_height(px(12.1))
            .font_weight(FontWeight(650.))
            .text_color(if on {
                look.choice_on_text
            } else {
                look.choice_text
            })
            .when(on, |segment| {
                segment.child(under_line(look.choice_on_line, 4.))
            })
            .child(language.capitals(&label))
            .on_click(move |_, window, cx| choose(value, window, cx))
        });
        let segments: Vec<_> = segments.collect();
        div()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.label)
            .flex()
            .gap(px(4.))
            .p(px(4.))
            .rounded(px(7.))
            .border_1()
            .border_color(look.choices_border)
            .bg(look.choices)
            .children(segments)
    }
}
