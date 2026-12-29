//! The small explanation beside something the pointer rests on.

use gpui::{AnyView, App, Context, SharedString, Window, div, prelude::*, px};

use crate::{look::Look, settings::fonts};

pub struct Tip {
    look: &'static Look,
    text: SharedString,
}

impl Tip {
    /// For `tooltip`.
    pub fn on_hover(
        look: &'static Look,
        text: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |_, cx| {
            let text = text.clone();
            cx.new(|_| Tip { look, text }).into()
        }
    }

    pub fn draw(look: &Look, text: SharedString, cx: &App) -> impl IntoElement + use<> {
        div()
            .max_w(px(260.))
            .p(px(10.))
            .rounded(px(7.))
            .border_1()
            .border_color(look.tooltip_border)
            .bg(look.tooltip)
            .font_family(fonts(cx).text.clone())
            .text_size(px(14.))
            .line_height(px(21.))
            .text_color(look.tooltip_text)
            .child(text)
    }
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Tip::draw(self.look, self.text.clone(), cx)
    }
}
