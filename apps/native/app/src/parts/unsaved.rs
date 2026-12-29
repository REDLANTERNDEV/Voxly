//! The bar under something with unsaved changes. Until they are saved or reset, it cannot
//! be left: every attempt is refused, and the bar says so.

use std::time::{Duration, Instant};

use gpui::{
    App, BoxShadow, ClickEvent, Context, Entity, FontWeight, Role, Window, div, prelude::*, px,
};

use super::buttons::{Button, Tone};
use crate::{look::Look, settings::say, web::words, words::Word};

/// Whether someone tried to leave, and when: each time the bar blinks.
#[derive(Default)]
pub struct Unsaved {
    refused: Option<Instant>,
}

impl Unsaved {
    /// For every way out. `edited` is whether there is anything to lose.
    pub fn may_leave(this: &Entity<Self>, edited: bool, cx: &mut App) -> bool {
        this.update(cx, |this, cx| {
            if edited {
                this.refused = Some(cx.background_executor().now());
            }
            cx.notify();
            !edited
        })
    }

    /// Saved or reset.
    pub fn settle(&mut self, cx: &mut Context<Self>) {
        self.refused = None;
        cx.notify();
    }
}

#[derive(Clone, Copy)]
pub struct Saving {
    pub now: bool,
    /// What is written can be saved as it is.
    pub can: bool,
}

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Only while something is unsaved. `why` says in its own words why it cannot be left.
#[derive(IntoElement)]
pub struct UnsavedBar {
    look: &'static Look,
    refused: Option<Instant>,
    why: Word,
    saving: Saving,
    reset: Press,
    save: Press,
}

impl UnsavedBar {
    pub fn new(
        look: &'static Look,
        unsaved: &Unsaved,
        why: Word,
        saving: Saving,
        reset: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        save: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            look,
            refused: unsaved.refused,
            why,
            saving,
            reset: Box::new(reset),
            save: Box::new(save),
        }
    }
}

/// How far to the side the bar is, some time after it refused, and how much it blinks.
/// `None` once it rests. The web moves it out and back, less each time. With less motion
/// it blinks twice where it is.
fn shake(since: Duration, still: bool) -> Option<(f32, f32)> {
    const MOVING: &[(f32, f32)] = &[(0., 0.), (-8., 1.), (8., 1.), (-6., 1.), (4., 1.), (0., 0.)];
    const STILL: &[(f32, f32)] = &[(0., 0.), (0., 1.), (0., 0.), (0., 1.), (0., 0.)];
    let (stops, takes) = if still { (STILL, 900.) } else { (MOVING, 560.) };
    let along = since.as_secs_f32() * 1000. / takes;
    if along >= 1. {
        return None;
    }
    // It slows down.
    let at = (1. - (1. - along).powi(2)) * (stops.len() - 1) as f32;
    let (from, to, part) = (stops[at as usize], stops[at as usize + 1], at.fract());
    let between = |from: f32, to: f32| from + (to - from) * part;
    Some((between(from.0, to.0), between(from.1, to.1)))
}

impl RenderOnce for UnsavedBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = self.look;
        let refused = self.refused.is_some();
        let since = self.refused.map(|at| cx.background_executor().now() - at);
        let shake = since.and_then(|since| shake(since, cx.reduce_motion()));
        if shake.is_some() {
            window.request_animation_frame();
        }
        let (aside, red) = shake.unwrap_or_default();
        let message = say(
            if refused {
                self.why
            } else {
                words::UNSAVED_MESSAGE
            },
            cx,
        );
        let (fill, border, text) = if refused {
            (
                look.danger.over(look.unsaved_refused, red),
                look.danger,
                look.danger_on.over(look.danger, red),
            )
        } else {
            (look.surface_2, look.border, look.fg)
        };
        let save = if self.saving.now {
            words::UNSAVED_SAVING
        } else {
            words::UNSAVED_SAVE
        };
        div()
            .id("unsaved")
            // Read out when it appears, and at once when it refuses.
            .role(if refused { Role::Alert } else { Role::Status })
            .aria_label(message)
            .debug_selector(|| "unsaved".into())
            .relative()
            .left(px(aside))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x(px(16.))
            .gap_y(px(10.))
            .py(px(10.))
            .pl(px(16.))
            .pr(px(12.))
            .rounded(px(10.))
            .border_1()
            .border_color(border)
            .bg(fill)
            .text_color(text)
            .shadow(vec![BoxShadow::from(look.unsaved_shadow)])
            .child(
                div()
                    .debug_selector(|| "unsaved-message".into())
                    .min_w_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(message),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .ml_auto()
                    .child(
                        Button::new(
                            look,
                            "reset",
                            say(words::UNSAVED_RESET, cx),
                            Tone::Ghost,
                            self.reset,
                        )
                        .disabled(self.saving.now),
                    )
                    .child(
                        Button::new(look, "save", say(save, cx), Tone::Primary, self.save)
                            .disabled(self.saving.now || !self.saving.can),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_shakes_and_comes_to_rest_where_it_was() {
        let after = |ms, still| shake(Duration::from_millis(ms), still);
        assert_eq!(after(0, false), Some((0., 0.)));
        // Along 1 - (1 - 60/560)^2 = 0.203 of its way: just past the first stop.
        let (aside, red) = after(60, false).unwrap();
        assert!((-8. ..-7.).contains(&aside) && red == 1., "{aside} {red}");
        assert_eq!(after(560, false), None);
        // It does not move, but still blinks.
        assert!((0..90).all(|step| after(step * 10, true).unwrap().0 == 0.));
        assert!(after(120, true).unwrap().1 > 0.9);
        assert_eq!(after(900, true), None);
    }
}
