//! Grey lines where text will be.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Div, Role, SharedString, div, prelude::*, px,
    relative,
};

use crate::look::Look;

/// Between these the web lets a line breathe.
const DIM: f32 = 0.48;
const BRIGHT: f32 = 0.88;
/// With less motion it stays here.
const STILL: f32 = 0.72;

/// A channel's messages before they arrive.
pub fn messages(look: &Look, label: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    let lines = [(20., 0.38), (14., 1.), (14., 0.64), (20., 0.38), (14., 1.)];
    div()
        .id("loading")
        .role(Role::Status)
        .aria_label(label.into())
        .flex()
        .flex_col()
        .gap(px(14.))
        .p(px(24.))
        .children(lines.into_iter().enumerate().map(|(index, (high, wide))| {
            let line = div()
                .h(px(high))
                .w(relative(wide))
                .rounded(px(6.))
                .bg(look.loading_line);
            breathing(line, index, cx)
        }))
}

fn breathing(line: Div, index: usize, cx: &App) -> AnyElement {
    if cx.reduce_motion() {
        return line.opacity(STILL).into_any_element();
    }
    // Slow enough that twenty pictures a second look smooth.
    let breath = Animation::new(Duration::from_millis(1600))
        .repeat_synced()
        .with_max_fps(20.);
    line.with_animation(("line", index), breath, |line, time| {
        let rise = (1. - (time * std::f32::consts::TAU).cos()) / 2.;
        line.opacity(DIM + (BRIGHT - DIM) * rise)
    })
    .into_any_element()
}
