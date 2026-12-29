//! A switch changes something at once. A checkbox is one of several.

use std::rc::Rc;

use gpui::{
    AnimationExt, App, ElementId, PathBuilder, Role, SharedString, SpringAnimation, SpringConfig,
    Toggled, Window, canvas, div, point, prelude::*, px,
};

use super::{Control, Focus, dimmed};
use crate::look::{Colour, Look};

type Turn = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// Settles in about the web's 120 ms, without going past its end.
const SLIDE: SpringConfig = SpringConfig::new(2500., 100., 1.);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Switch,
    Checkbox,
}

/// Without its label, which the caller puts beside it.
#[derive(IntoElement)]
pub struct Toggle {
    look: &'static Look,
    id: ElementId,
    kind: Kind,
    label: SharedString,
    on: bool,
    disabled: bool,
    turn: Turn,
}

impl Toggle {
    fn new(
        look: &'static Look,
        id: impl Into<ElementId>,
        kind: Kind,
        label: impl Into<SharedString>,
        on: bool,
        turn: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            look,
            id: id.into(),
            kind,
            label: label.into(),
            on,
            disabled: false,
            turn: Rc::new(turn),
        }
    }

    pub fn switch(
        look: &'static Look,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on: bool,
        turn: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::new(look, id, Kind::Switch, label, on, turn)
    }

    pub fn checkbox(
        look: &'static Look,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on: bool,
        turn: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::new(look, id, Kind::Checkbox, label, on, turn)
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (look, on, turn) = (self.look, self.on, self.turn);
        let (role, radius, border, focus) = match self.kind {
            Kind::Switch => (Role::Switch, 10., 1., Focus::Outline),
            Kind::Checkbox => (Role::CheckBox, 6., 1.5, Focus::Checkbox),
        };
        let control = Control {
            look,
            id: self.id,
            role,
            name: self.label,
            radius,
            border,
            disabled: self.disabled,
            focus,
            handle: None,
        }
        .build(window, cx)
        .aria_toggled(Toggled::from(on))
        .h(px(20.));
        let control = match self.kind {
            Kind::Switch => {
                let (fill, border, knob) = if on {
                    (look.switch_on, look.switch_on, look.switch_on_knob)
                } else {
                    (look.switch, look.switch_border, look.switch_knob)
                };
                let [fill, border, knob] = dimmed(look, self.disabled, [fill, border, knob]);
                let slide = SpringAnimation::new(SLIDE)
                    .to(if on { px(18.) } else { px(2.) })
                    .with_epsilon(0.1);
                control.w(px(36.)).border_color(border).bg(fill).child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .size(px(14.))
                        .rounded_full()
                        .bg(knob)
                        .with_spring("knob", slide, |knob, left| knob.left(left)),
                )
            }
            Kind::Checkbox => {
                let (fill, border) = if on {
                    (look.checkbox_on, look.checkbox_on)
                } else {
                    (look.checkbox, look.checkbox_border)
                };
                let [fill, border, mark] =
                    dimmed(look, self.disabled, [fill, border, look.checkbox_tick]);
                control
                    .w(px(20.))
                    .border_color(border)
                    .bg(fill)
                    .when(on, |control| control.child(tick(mark, 1.)))
            }
        };
        if self.disabled {
            return control;
        }
        control.on_click(move |_, window, cx| turn(&!on, window, cx))
    }
}

/// The web turns the corner of a box by 45 degrees. Inside its lines, which are 2 thick, it
/// is 10 wide and 5 high.
pub(super) fn tick(colour: Colour, scale: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            // Along the middle of the lines, from the centre of the control.
            let half = std::f32::consts::FRAC_1_SQRT_2;
            let turned = |x: f32, y: f32| {
                let centre = bounds.center();
                point(
                    centre.x + px((x + y) * half * scale),
                    centre.y + px(((y - x) * half - 1.) * scale),
                )
            };
            let mut path = PathBuilder::stroke(px(2.));
            path.move_to(turned(-5., -3.5));
            path.line_to(turned(-5., 2.5));
            path.line_to(turned(6., 2.5));
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::SpringState;

    use super::*;

    #[test]
    fn the_knob_takes_about_as_long_as_on_the_web() {
        let start = SpringState {
            position: 2.,
            velocity: 0.,
        };
        let time = SLIDE.settle_time(start, 18., 0.5);
        assert!(
            time.abs_diff(Duration::from_millis(120)) < Duration::from_millis(20),
            "{time:?}"
        );
    }
}
