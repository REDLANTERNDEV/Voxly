//! The pieces every screen is made of. Each looks and behaves like the web client's piece
//! of the same name. The caller hands over the `Look`, because a call keeps one palette in
//! both themes, and words already in the member's language.

pub mod buttons;
pub mod cards;
pub mod dialogs;
pub mod field;
pub mod layers;
pub mod loading;
pub mod marks;
pub mod menu;
pub mod notices;
pub mod pages;
pub mod people;
pub mod picker;
pub mod place;
pub mod scrollbar;
pub mod scrolled;
pub mod slider;
pub mod switches;
pub mod tip;
pub mod unsaved;

use std::rc::Rc;

use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, Role, SharedString, Stateful, Window, canvas,
    div, prelude::*, px,
};

use crate::look::{Colour, Look};

type Press = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// How a control is named, and where its focus mark goes.
pub struct Control {
    pub look: &'static Look,
    pub id: ElementId,
    pub role: Role,
    pub name: SharedString,
    /// Of the control's own corners and border. The mark follows them from outside.
    pub radius: f32,
    pub border: f32,
    pub disabled: bool,
    pub focus: Focus,
    /// Whoever wants to give it the focus has its handle. Otherwise it has its own.
    pub handle: Option<FocusHandle>,
}

/// The web marks the focused one of these in different ways.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// A soft band, and a thin line inside it.
    Button,
    /// The same band inside the outline.
    Checkbox,
    Outline,
    /// An outline inside it, where what is around would cut one off.
    Inside,
}

impl Control {
    /// Reached by Tab, pressed by a click, Enter, Space or a screen reader, and marked
    /// while the keyboard is in use. A disabled one is only shown and read out.
    pub fn build(self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let focus = self.handle.unwrap_or_else(|| {
            let own = window.use_keyed_state(self.id.clone(), cx, |_, cx| cx.focus_handle());
            own.read(cx).clone()
        });
        let marked = !self.disabled && focus.is_focused(window) && window.last_input_was_keyboard();
        let base = div()
            .id(self.id)
            .role(self.role)
            .aria_label(self.name)
            .relative()
            .flex_none()
            .rounded(px(self.radius))
            .border(px(self.border));
        if self.disabled {
            return base.a11y_synthetic_children(|builder| builder.parent_node().set_disabled());
        }
        base.track_focus(&focus.tab_stop(true).tab_index(0))
            .cursor_pointer()
            .when(marked, |control| {
                control.children(focus_mark(self.look, self.focus, self.radius, self.border))
            })
    }
}

/// How a disabled control shows its colours. It is taken to stand on `surface`.
fn dimmed<const N: usize>(look: &Look, disabled: bool, colours: [Colour; N]) -> [Colour; N] {
    if !disabled {
        return colours;
    }
    colours.map(|colour| colour.over(look.surface, 0.55))
}

/// It stands outside the control, so the control's fill and size stay the same.
fn focus_mark(look: &Look, focus: Focus, radius: f32, border: f32) -> Vec<Div> {
    let band = |out: f32, thick: f32, colour: Colour| {
        // A child is placed from inside its parent's border.
        div()
            .absolute()
            .inset(px(-out - border))
            .rounded(px(if radius > 0. { radius + out } else { 0. }))
            .border(px(thick))
            .border_color(colour)
    };
    let soft = band(3., 3., look.focus_ring);
    let mut mark = match focus {
        Focus::Button => vec![soft, band(2., 1., look.focus_line)],
        Focus::Checkbox => vec![soft, band(4., 2., look.accent)],
        Focus::Outline => vec![band(4., 2., look.focus_outline)],
        Focus::Inside => vec![band(0., 2., look.accent)],
    };
    if let Some(outer) = mark.pop() {
        // So that a page or a dialog scrolls to it.
        let place = canvas(
            |bounds, window, _| window.request_autoscroll(bounds),
            |_, (), _, _| (),
        );
        let outer = outer.child(place.absolute().inset_0());
        mark.push(outer.debug_selector(|| "focus".into()));
    }
    mark
}

// GPUI records what these look at only in builds with debug assertions.
#[cfg(all(test, debug_assertions))]
mod tests;
