//! One line of typed or pasted text. Enough to sign in for the proof; it has no
//! cursor movement, selection or input method. The product needs a real one.

use gpui::{
    Context, EventEmitter, FocusHandle, KeyDownEvent, Role, SharedString, Window, div, prelude::*,
    px, rgb,
};

use crate::look;

pub struct Submitted;

pub struct Field {
    pub text: String,
    label: SharedString,
    placeholder: SharedString,
    focus: FocusHandle,
}

impl EventEmitter<Submitted> for Field {}

impl Field {
    pub fn new(
        label: &'static str,
        placeholder: &'static str,
        text: String,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            text,
            label: label.into(),
            placeholder: placeholder.into(),
            focus: cx.focus_handle(),
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        // Control with Alt is AltGr, which types characters on many keyboards.
        if stroke.modifiers.secondary(cx) && !stroke.modifiers.alt {
            if stroke.key == "v"
                && let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
            {
                self.text.extend(
                    text.trim()
                        .chars()
                        .filter(|character| !character.is_control()),
                );
            }
        } else {
            match stroke.key.as_str() {
                "backspace" => drop(self.text.pop()),
                "enter" => cx.emit(Submitted),
                "tab" => return window.focus_next(cx),
                _ => match &stroke.key_char {
                    Some(typed) => self.text.push_str(typed),
                    None => return,
                },
            }
        }
        cx.notify();
    }
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let shown = if self.text.is_empty() {
            div()
                .text_color(rgb(look::MUTED))
                .child(self.placeholder.clone())
        } else {
            div().child(SharedString::from(self.text.clone()))
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(look::MUTED))
                    .child(self.label.clone()),
            )
            .child(
                div()
                    .id("field")
                    .role(Role::TextInput)
                    .aria_label(self.label.clone())
                    .track_focus(&self.focus)
                    .tab_index(0)
                    .on_key_down(cx.listener(Self::key))
                    .on_click(cx.listener(|this, _, window, cx| this.focus(window, cx)))
                    .h(px(44.))
                    .px_3()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .rounded(px(10.))
                    .bg(rgb(look::BG))
                    .border_1()
                    .border_color(rgb(if focused { look::ACCENT } else { look::BORDER }))
                    .child(shown),
            )
    }
}
