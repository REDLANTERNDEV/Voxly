use gpui::{
    App, Bounds, ElementId, HitboxBehavior, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, ScrollHandle, Window, canvas, div, fill, point, prelude::*, px, size,
};

use crate::look::Look;

const WIDTH: f32 = 10.;
const THUMB: f32 = 6.;
const SHORTEST: f32 = 28.;

/// Lies over the right edge of a scrolled area, as its later sibling in a `relative`
/// parent. The wheel and the keyboard scroll without it, so it has no name or focus.
#[derive(IntoElement)]
pub struct Scrollbar {
    look: &'static Look,
    id: ElementId,
    area: ScrollHandle,
}

impl Scrollbar {
    pub fn new(look: &'static Look, id: impl Into<ElementId>, area: &ScrollHandle) -> Self {
        Self {
            look,
            id: id.into(),
            area: area.clone(),
        }
    }
}

/// The thumb inside its track, or `None` when everything fits.
fn thumb(track: Bounds<Pixels>, scrolled: Pixels, hidden: Pixels) -> Option<Bounds<Pixels>> {
    let height = track.size.height;
    if hidden < px(1.) || height <= px(SHORTEST) {
        return None;
    }
    let long = (height * (height / (height + hidden))).max(px(SHORTEST));
    let along = (scrolled / hidden).clamp(0., 1.);
    Some(Bounds::new(
        point(
            track.right() - px((WIDTH + THUMB) / 2.),
            track.top() + (height - long) * along,
        ),
        size(px(THUMB), long),
    ))
}

impl RenderOnce for Scrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (look, area) = (self.look, self.area);
        // How far down the thumb it was taken hold of.
        let held = window.use_keyed_state(self.id, cx, |_, _| None::<Pixels>);
        div()
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .w(px(WIDTH))
            .child(
                canvas(
                    |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                    move |track, hitbox, window, cx| {
                        let place = {
                            let area = area.clone();
                            move || thumb(track, -area.offset().y, area.max_offset().y)
                        };
                        let Some(shown) = place() else { return };
                        let lit = held.read(cx).is_some() || hitbox.is_hovered(window);
                        let colour = if lit { look.muted } else { look.border_strong };
                        window.paint_quad(fill(shown, colour).corner_radii(px(THUMB / 2.)));

                        // Moves the top of the thumb there.
                        let move_to = move |top: Pixels, window: &mut Window| {
                            let room = track.size.height - shown.size.height;
                            let along = ((top - track.top()) / room).clamp(0., 1.);
                            let x = area.offset().x;
                            area.set_offset(point(x, -area.max_offset().y * along));
                            window.refresh();
                        };
                        window.on_mouse_event({
                            let (held, move_to) = (held.clone(), move_to.clone());
                            move |event: &MouseDownEvent, phase, window, cx| {
                                if !phase.bubble()
                                    || event.button != MouseButton::Left
                                    || !hitbox.is_hovered(window)
                                {
                                    return;
                                }
                                cx.stop_propagation();
                                let y = event.position.y;
                                let grip = if (shown.top()..=shown.bottom()).contains(&y) {
                                    y - shown.top()
                                } else {
                                    shown.size.height / 2.
                                };
                                held.update(cx, |held, _| *held = Some(grip));
                                move_to(y - grip, window);
                            }
                        });
                        window.on_mouse_event({
                            let held = held.clone();
                            let was_lit = lit;
                            move |event: &MouseMoveEvent, phase, window, cx| {
                                if !phase.bubble() {
                                    return;
                                }
                                match *held.read(cx) {
                                    Some(grip)
                                        if event.pressed_button == Some(MouseButton::Left) =>
                                    {
                                        move_to(event.position.y - grip, window)
                                    }
                                    Some(_) => held.update(cx, |held, _| *held = None),
                                    None if was_lit != track.contains(&event.position) => {
                                        window.refresh()
                                    }
                                    None => {}
                                }
                            }
                        });
                        window.on_mouse_event(move |_: &MouseUpEvent, _, window, cx| {
                            if held.read(cx).is_some() {
                                held.update(cx, |held, _| *held = None);
                                window.refresh();
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_says_how_much_is_seen_and_where() {
        let track = Bounds::new(point(px(0.), px(10.)), size(px(WIDTH), px(200.)));
        let at = |scrolled, hidden| {
            thumb(track, px(scrolled), px(hidden)).map(|thumb| (thumb.top(), thumb.bottom()))
        };
        assert_eq!(at(0., 0.), None);
        assert_eq!(at(0., 200.), Some((px(10.), px(110.))));
        assert_eq!(at(200., 200.), Some((px(110.), px(210.))));
        // In a very long list it can still be taken hold of.
        assert_eq!(at(1e6, 1e6), Some((px(210. - SHORTEST), px(210.))));
    }
}
