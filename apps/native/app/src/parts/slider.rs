use std::rc::Rc;

use gpui::{
    AccessibleAction, App, Bounds, ElementId, FontWeight, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Orientation, Pixels, Role, SharedString, Window,
    canvas, div, prelude::*, px,
};

use super::{Control, Focus, dimmed};
use crate::{look::Look, settings::fonts};

const KNOB: f32 = 16.;

type Change = Rc<dyn Fn(u32, &mut Window, &mut App)>;

/// A level with its name and value above it, in percent.
#[derive(IntoElement)]
pub struct Slider {
    look: &'static Look,
    id: ElementId,
    label: SharedString,
    value: u32,
    most: u32,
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
            disabled: false,
            change: Rc::new(change),
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Where a key takes the value, as in a browser: one step, a tenth, or to an end.
fn stepped(key: &str, value: u32, most: u32) -> Option<u32> {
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

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (look, value, most, disabled) = (self.look, self.value, self.most, self.disabled);
        let dragging = window.use_keyed_state(
            ElementId::from((self.id.clone(), "dragging")),
            cx,
            |_, _| false,
        );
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
        let control = Control {
            look,
            id: self.id,
            role: Role::Slider,
            name: self.label.clone(),
            radius: 0.,
            border: 0.,
            disabled,
            focus: Focus::Outline,
            handle: None,
        }
        .build(window, cx)
        .aria_numeric_value(value.into())
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(most.into())
        .aria_numeric_value_step(1.)
        .aria_orientation(Orientation::Horizontal)
        .aria_value(format!("{value}%"))
        .w_full()
        .h(px(KNOB))
        .children([track, filled, knob]);
        let control = if disabled {
            control
        } else {
            let change = self.change;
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
                .on_a11y_action(AccessibleAction::SetValue, {
                    let change = change.clone();
                    move |data, window, cx| {
                        if let Some(gpui::accesskit::ActionData::NumericValue(next)) = data {
                            change(next.clamp(0., most.into()).round() as u32, window, cx);
                        }
                    }
                })
                .on_key_down({
                    let change = change.clone();
                    move |event: &KeyDownEvent, window, cx| {
                        if event.keystroke.modifiers.modified() {
                            return;
                        }
                        if let Some(next) = stepped(&event.keystroke.key, value, most) {
                            cx.stop_propagation();
                            if next != value {
                                change(next, window, cx);
                            }
                        }
                    }
                })
                .child(drag(dragging, value, most, change))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(look.slider_label)
                    .child(self.label)
                    .child(
                        div()
                            .font_family(fonts(cx).code.clone())
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(11.))
                            .text_color(look.slider_value)
                            .child(format!("{value}%")),
                    ),
            )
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
