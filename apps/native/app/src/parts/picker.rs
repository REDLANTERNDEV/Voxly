use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::{
    Control, Focus, layers,
    menu::{Item, Menu},
    place::Place,
};
use crate::{look::Look, settings::say, web::icons, words::Word};

/// A control that shows what is picked, and opens the rest below itself.
pub struct Picker {
    pub key: &'static str,
    pub name: Word,
    pub picked: SharedString,
    /// Read out instead.
    pub value: Option<SharedString>,
    pub place: Place,
}

impl Picker {
    pub fn draw(
        self,
        look: &'static Look,
        rows: impl Fn(&App) -> Vec<Item> + Clone + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let key = ElementId::from(format!("{}-choices", self.key));
        let is_open = layers::is_open(&key, window, cx);
        let control = Control {
            look,
            id: self.key.into(),
            role: Role::Button,
            name: say(self.name, cx).into(),
            radius: 6.,
            border: 1.,
            disabled: false,
            focus: Focus::Button,
            handle: None,
        };
        let (name, place) = (self.name, self.place);
        control
            .build(window, cx)
            .aria_description(self.value.unwrap_or(self.picked.clone()))
            .aria_expanded(is_open)
            .min_h(px(42.))
            .px(px(12.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .border_color(look.border)
            .bg(look.field)
            .hover(|style| style.border_color(look.border_strong))
            .text_size(px(14.))
            .line_height(px(21.))
            .child(place.mark())
            .child(div().min_w_0().truncate().child(self.picked))
            .child(icons::CHEVRON_DOWN.draw(14., look.muted))
            .on_click(move |_, window, cx| {
                let (key, place) = (key.clone(), place.clone());
                Menu::open_choices(key, name, place, rows.clone(), window, cx);
            })
            .into_any_element()
    }
}
