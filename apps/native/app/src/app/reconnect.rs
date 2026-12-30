//! What covers everything while the server is out of reach. It goes once the server has
//! answered, and the one way past it leads Home.

use std::{f32::consts::TAU, time::Duration};

use gpui::{
    Animation, AnimationExt, AnyElement, Context, FocusHandle, FontWeight, PathBuilder, Role,
    WeakEntity, Window, canvas, div, img, point, prelude::*, px,
};
use voxly_client::health::Waiting;

use super::Voxly;
use crate::{
    look::{Colour, Look},
    parts::{
        buttons::{Button, Tone},
        layers::{self, Layer, Weight},
        people,
    },
    settings::{look, say},
    web::{icons, words},
    words::Word,
};

const KEY: &str = "reconnecting";

/// How often the ring turns, as on the web.
const TURN: Duration = Duration::from_millis(900);

struct Reconnecting {
    voxly: WeakEntity<Voxly>,
    home: FocusHandle,
}

impl Voxly {
    /// Home and other Installations stay in reach: this one is all that is lost.
    pub(super) fn show_connection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let blocked = self.open.is_some() && self.workspace.connection().blocked;
        let key = KEY.into();
        if !blocked || self.looking_around {
            // A question that was asked over it still waits for its answer.
            layers::close_beneath(&key, window, cx);
        } else if !layers::is_open(&key, window, cx) {
            let voxly = cx.weak_entity();
            let view = cx.new(|cx| {
                if let Some(voxly) = voxly.upgrade() {
                    cx.observe(&voxly, |_, _, cx| cx.notify()).detach();
                }
                Reconnecting {
                    voxly,
                    home: cx.focus_handle(),
                }
            });
            let first = view.read(cx).home.clone();
            let title = words::CONNECTION_RECONNECTING;
            Layer::dialog(KEY, title, Weight::Blocking, view, cx)
                .first(&first)
                .otherwise(&self.home)
                .guarded(|_, _| false)
                .open(window, cx);
        }
    }
}

fn copy(waiting: Waiting) -> Word {
    match waiting {
        Waiting::ForNetwork => words::CONNECTION_BROWSER_OFFLINE,
        Waiting::Trying => words::CONNECTION_RECONNECTING_COPY,
        Waiting::ForServer => words::CONNECTION_SERVER_UNREACHABLE,
    }
}

/// Part of a circle, from the top. GPUI turns pictures and not elements, so it is drawn anew.
fn arc(from: f32, to: f32, colour: Colour) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            const WIDE: f32 = 6.;
            let (centre, radius) = (bounds.center(), bounds.size.width / 2. - px(WIDE / 2.));
            let at = |turn: f32| {
                let (x, y) = (turn * TAU).sin_cos();
                point(centre.x + radius * x, centre.y - radius * y)
            };
            let mut path = PathBuilder::stroke(px(WIDE));
            path.move_to(at(from));
            const STEPS: u8 = 24;
            for step in 1..=STEPS {
                path.line_to(at(from + (to - from) * f32::from(step) / f32::from(STEPS)));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .absolute()
    .inset_0()
}

fn ring(look: &Look) -> AnyElement {
    let accent = look.accent;
    let track = div()
        .absolute()
        .inset_0()
        .rounded_full()
        .border(px(6.))
        .border_color(look.border);
    // The top and the right of the ring, as the web colours them.
    let part = move |turn: f32| arc(turn - 0.125, turn + 0.375, accent);
    let moving = div().absolute().inset_0();
    let moving = moving.with_animation(
        "turning",
        Animation::new(TURN).repeat(),
        move |ring, time| ring.child(part(time)),
    );
    div()
        .relative()
        .size(px(76.))
        .flex()
        .items_center()
        .justify_center()
        .child(track)
        .child(moving)
        .child(img(people::mark(look).path()).size(px(48.)))
        .into_any_element()
}

impl Render for Reconnecting {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let waiting = self.voxly.upgrade();
        let waiting = waiting.map(|voxly| voxly.read(cx).workspace.connection().waiting);
        let copy = say(copy(waiting.unwrap_or_default()), cx);
        let title = say(words::CONNECTION_RECONNECTING, cx);
        let voxly = self.voxly.clone();
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .text_center()
            .child(ring(look))
            .child(
                div()
                    .text_size(px(18.))
                    .line_height(px(27.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .child(
                div()
                    .id("why")
                    .role(Role::Status)
                    .aria_label(copy)
                    .text_size(px(13.))
                    .line_height(px(19.5))
                    .text_color(look.muted)
                    .child(copy),
            )
            .child(
                Button::new(
                    look,
                    "reconnecting-home",
                    say(words::DESKTOP_SETTINGS_HOME, cx),
                    Tone::Ghost,
                    move |_, window, cx| {
                        let _ = voxly.update(cx, |voxly, cx| voxly.go_home(window, cx));
                    },
                )
                .icon(icons::HOME)
                .focus(&self.home),
            )
    }
}
