//! What the other mouse button and the menu key offer in a field.

use gpui::{App, Context, Window};

use super::Field;
use crate::{
    parts::{
        menu::{Item, Menu, Row},
        place::Place,
    },
    settings::say,
    web::words,
    words::{self as own, Word},
};

impl Field {
    /// What a browser offers in a field.
    pub(super) fn open_menu(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let (this, name) = (cx.entity(), self.label.clone());
        let items = move |cx: &App| {
            let field = this.read(cx);
            let nothing = field.text.selected().is_empty();
            let row = |id: &'static str, word: Word, act: fn(&mut Self, &mut Context<Self>)| {
                let this = this.clone();
                Row::act(id, say(word, cx), move |_, cx| {
                    this.update(cx, |this, cx| {
                        act(this, cx);
                        this.row_end = false;
                        this.moved(cx);
                    });
                })
            };
            let covered = nothing || field.covered();
            vec![
                row("undo", own::UNDO, |this, _| this.text.undo())
                    .disabled(!field.text.can_undo())
                    .into(),
                row("redo", own::REDO, |this, _| this.text.redo())
                    .disabled(!field.text.can_redo())
                    .into(),
                Item::Separator,
                row("cut", own::CUT, |this, cx| this.cut(cx))
                    .disabled(covered)
                    .into(),
                row("copy", words::COMMON_COPY, |this, cx| this.copy(cx))
                    .disabled(covered)
                    .into(),
                row("paste", own::PASTE, |this, cx| {
                    this.paste_from(cx.read_from_clipboard())
                })
                .into(),
                Item::Separator,
                row("all", own::SELECT_ALL, |this, _| this.select_all())
                    .disabled(field.text().is_empty())
                    .into(),
            ]
        };
        // The field is still busy with the key or the press.
        window.defer(cx, move |window, cx| {
            Menu::open("field-menu", name, place, items, window, cx);
        });
    }
}
