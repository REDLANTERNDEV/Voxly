use std::rc::Rc;

use gpui::{
    AccessibleAction, App, Bounds, Div, ElementId, FontWeight, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Orientation, Pixels, Role, SharedString,
    Stateful, Window, canvas, div, prelude::*, px,
};

use super::{Control, Focus, dimmed};
use crate::{look::Look, settings::fonts};

const KNOB: f32 = 16.;

pub(super) type Change = Rc<dyn Fn(u32, &mut Window, &mut App)>;

/// What the value is shown in. One step of the slider may be more than one of it.
#[derive(Clone, Copy)]
pub(super) enum Unit {
    Percent,
    /// This many milliseconds in each step.
    Milliseconds(u32),
}

impl Unit {
    pub fn shown(self, value: u32) -> String {
        match self {
            Self::Percent => format!("{value}%"),
            Self::Milliseconds(each) => format!("{} ms", value * each),
        }
    }
}

/// A level with its name and value above it.
#[derive(IntoElement)]
pub struct Slider {
    look: &'static Look,
    id: ElementId,
    label: SharedString,
    value: u32,
    most: u32,
    unit: Unit,
    disabled: bool,
    change: Change,
}

impl Slider {
    pub fn new(
        look: &'static Look,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: u32,
        most: u32,
        change: impl Fn(u32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            look,
            id: id.into(),
            label: label.into(),
            value: value.min(most),
            most,
            unit: Unit::Percent,
            disabled: false,
            change: Rc::new(change),
        }
    }

    /// Each step is so many milliseconds, and not a percent.
    pub fn milliseconds(mut self, each: u32) -> Self {
        self.unit = Unit::Milliseconds(each);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Where a key takes the value, as in a browser: one step, a tenth, or to an end.
pub(super) fn stepped(key: &str, value: u32, most: u32) -> Option<u32> {
    let page = (most / 10).max(1);
    Some(match key {
        "left" | "down" => value.saturating_sub(1),
        "right" | "up" => (value + 1).min(most),
        "pagedown" => value.saturating_sub(page),
        "pageup" => (value + page).min(most),
        "home" => 0,
        "end" => most,
        _ => return None,
    })
}

/// The value under the pointer. The knob's centre stops half a knob before each end.
fn pointed(x: Pixels, track: Bounds<Pixels>, most: u32) -> u32 {
    let along = (x - track.left() - px(KNOB / 2.)) / (track.size.width - px(KNOB));
    (along.clamp(0., 1.) * most as f32).round() as u32
}

/// The track with its knob, as wide as there is room. It follows the pointer.
pub(super) fn track(
    look: &'static Look,
    id: &ElementId,
    (value, most): (u32, u32),
    change: Option<Change>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let disabled = change.is_none();
    let part = value as f32 / most.max(1) as f32;
    let [line, empty, full] = dimmed(
        look,
        disabled,
        [look.border_strong, look.control_fill, look.slider],
    );
    let track = div()
        .absolute()
        .top(px(4.))
        .left(px(2.))
        .right(px(2.))
        .h(px(8.))
        .rounded(px(4.))
        .border_1()
        .border_color(line)
        .bg(empty);
    // Up to the middle of the knob, which covers its end.
    let filled = div()
        .absolute()
        .top(px(4.))
        .left(px(2.))
        .right(px(KNOB / 2.))
        .h(px(8.))
        .child(
            div()
                .h_full()
                .w(gpui::relative(part))
                .rounded(px(4.))
                .bg(full),
        );
    // The knob moves over the track less its own width.
    let knob = div()
        .absolute()
        .left_0()
        .right(px(KNOB))
        .top_0()
        .h(px(KNOB))
        .child(
            div()
                .absolute()
                .left(gpui::relative(part))
                .size(px(KNOB))
                .rounded_full()
                .bg(full),
        );
    let id = ElementId::from((id.clone(), "dragging"));
    let dragging = window.use_keyed_state(id, cx, |_, _| false);
    div()
        .relative()
        .w_full()
        .h(px(KNOB))
        .children([track, filled, knob])
        .children(change.map(|change| drag(dragging, value, most, change)))
}

/// What a screen reader reads and changes.
pub(super) fn spoken(
    control: Stateful<Div>,
    (value, most): (u32, u32),
    unit: Unit,
    change: Option<Change>,
) -> Stateful<Div> {
    let control = control
        .aria_numeric_value(value.into())
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(most.into())
        .aria_numeric_value_step(1.)
        .aria_orientation(Orientation::Horizontal)
        .aria_value(unit.shown(value));
    let Some(change) = change else {
        return control;
    };
    let to = |change: &Change, next: u32| {
        let change = change.clone();
        move |window: &mut Window, cx: &mut App| {
            if next != value {
                change(next, window, cx);
            }
        }
    };
    let (more, less) = (
        to(&change, (value + 1).min(most)),
        to(&change, value.saturating_sub(1)),
    );
    control
        .on_a11y_action(AccessibleAction::Increment, move |_, window, cx| {
            more(window, cx)
        })
        .on_a11y_action(AccessibleAction::Decrement, move |_, window, cx| {
            less(window, cx)
        })
        .on_a11y_action(AccessibleAction::SetValue, move |data, window, cx| {
            if let Some(gpui::accesskit::ActionData::NumericValue(next)) = data {
                change(next.clamp(0., most.into()).round() as u32, window, cx);
            }
        })
}

/// The name, and the value at the other end.
fn heading(look: &Look, label: SharedString, value: String, cx: &App) -> Div {
    div()
        .flex()
        .justify_between()
        .items_center()
        .gap(px(8.))
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(look.slider_label)
        .child(div().min_w_0().truncate().child(label))
        .child(
            div()
                .flex_none()
                .font_family(fonts(cx).code.clone())
                .font_weight(FontWeight::BOLD)
                .text_size(px(11.))
                .text_color(look.slider_value)
                .child(value),
        )
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (look, value, most) = (self.look, self.value, self.most);
        let change = (!self.disabled).then_some(self.change);
        let track = track(look, &self.id, (value, most), change.clone(), window, cx);
        let control = Control {
            look,
            id: self.id,
            role: Role::Slider,
            name: self.label.clone(),
            radius: 0.,
            border: 0.,
            disabled: self.disabled,
            focus: Focus::Outline,
            handle: None,
        };
        let control = control.build(window, cx).w_full().h(px(KNOB)).child(track);
        let control = spoken(control, (value, most), self.unit, change.clone());
        let control = control.when_some(change, |control, change| {
            control.on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                if let Some(next) = stepped(&event.keystroke.key, value, most) {
                    cx.stop_propagation();
                    if next != value {
                        change(next, window, cx);
                    }
                }
            })
        });
        div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(heading(look, self.label, self.unit.shown(value), cx))
            .child(div().py(px(2.)).child(control))
    }
}

/// Follows the pointer from the press until the release, also outside the slider.
fn drag(dragging: gpui::Entity<bool>, value: u32, most: u32, change: Change) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |track, hitbox, window, _| {
            window.on_mouse_event({
                let (dragging, change) = (dragging.clone(), change.clone());
                move |event: &MouseDownEvent, phase, window, cx| {
                    if phase.bubble()
                        && event.button == MouseButton::Left
                        && hitbox.is_hovered(window)
                    {
                        dragging.update(cx, |dragging, _| *dragging = true);
                        let next = pointed(event.position.x, track, most);
                        if next != value {
                            change(next, window, cx);
                        }
                    }
                }
            });
            window.on_mouse_event({
                let dragging = dragging.clone();
                move |event: &MouseMoveEvent, phase, window, cx| {
                    if !phase.bubble() || !*dragging.read(cx) {
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left) {
                        return dragging.update(cx, |dragging, _| *dragging = false);
                    }
                    let next = pointed(event.position.x, track, most);
                    if next != value {
                        change(next, window, cx);
                    }
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                if *dragging.read(cx) {
                    dragging.update(cx, |dragging, _| *dragging = false);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use gpui::{point, size};

    use super::*;

    #[test]
    fn keys_move_it_as_in_a_browser_and_never_past_an_end() {
        for (key, from, to) in [
            ("right", 80, 81),
            ("up", 200, 200),
            ("left", 80, 79),
            ("down", 0, 0),
            ("pageup", 190, 200),
            ("pagedown", 80, 60),
            ("home", 80, 0),
            ("end", 80, 200),
        ] {
            assert_eq!(stepped(key, from, 200), Some(to), "{key} from {from}");
        }
        assert_eq!(stepped("tab", 80, 200), None);
    }

    #[test]
    fn the_ends_can_be_reached_by_pointer() {
        let track = Bounds::new(point(px(100.), px(0.)), size(px(216.), px(16.)));
        for (x, value) in [(0., 0), (108., 0), (208., 100), (308., 200), (900., 200)] {
            assert_eq!(pointed(px(x), track, 200), value, "at {x}");
        }
    }
}
