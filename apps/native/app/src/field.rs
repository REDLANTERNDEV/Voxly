//! One line of typed or pasted text. Enough to sign in for now; it has no
//! cursor movement, selection or input method. The product needs a real one.

use gpui::{
    App, Context, EventEmitter, FocusHandle, KeyDownEvent, Role, SharedString, Window, div,
    prelude::*, px,
};

use crate::{
    settings::{look, say},
    words::Word,
};

pub struct Submitted;

pub struct Field {
    pub text: String,
    label: Word,
    hint: fn(&App) -> String,
    focus: FocusHandle,
}

impl EventEmitter<Submitted> for Field {}

impl Field {
    pub fn new(
        label: Word,
        hint: fn(&App) -> String,
        text: String,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            text,
            label,
            hint,
            focus: cx.focus_handle(),
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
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
        let look = look(cx);
        let label = say(self.label, cx);
        let focused = self.focus.is_focused(window);
        let shown = if self.text.is_empty() {
            div().text_color(look.muted).child((self.hint)(cx))
        } else {
            div().child(SharedString::from(self.text.clone()))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().text_size(px(12.)).text_color(look.muted).child(label))
            .child(
                div()
                    .id("field")
                    .role(Role::TextInput)
                    .aria_label(label)
                    .track_focus(&self.focus)
                    .tab_index(0)
                    .on_key_down(cx.listener(Self::key))
                    .on_click(cx.listener(|this, _, window, cx| this.focus(window, cx)))
                    .h(px(43.))
                    .px(px(11.))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .rounded(px(6.))
                    .bg(look.surface_warm)
                    .border_1()
                    .border_color(if focused { look.accent } else { look.border })
                    .child(shown),
            )
    }
}
