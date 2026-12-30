//! Where a member types: one line, many, or a secret.
//!
//! The system types into it through `EntityInputHandler`, which is also how an input method
//! composes. The keys here only move, delete and command.

mod drawing;
mod menu;
mod reading;
mod text;

use std::{cell::RefCell, ops::Range, rc::Rc, time::Duration};

use gpui::{
    App, Bounds, ClipboardItem, Context, EntityInputHandler, EventEmitter, FocusHandle, Global,
    KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, Role, ScrollHandle, SharedString, Task, TextStyle, UTF16Selection, Window,
    accesskit::{Action, ActionData},
    div, point,
    prelude::*,
    px,
};
use unicode_segmentation::UnicodeSegmentation;

use self::{
    drawing::{Drawing, Rows, Spot},
    reading::Shown,
    text::{Edit, Text},
};
use super::{
    Focus,
    buttons::IconButton,
    focus_mark,
    layers::{self, is_menu_key},
    place::Place,
    scrollbar::Scrollbar,
};
use crate::{
    Dismiss, NextControl, PreviousControl,
    settings::{Said, look, say},
    web::icons,
    words::{self as own, fill},
};

/// Enter was pressed in a field of one line.
pub struct Submitted;

impl EventEmitter<Submitted> for Field {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Line,
    Lines,
    Secret,
}

/// In place of each character of a secret.
const COVER: &str = "•";

/// As long as Windows shows a caret, and hides it.
const BLINK: Duration = Duration::from_millis(530);

/// Above and below the text.
const PADDING: Pixels = px(10.);

/// What one press of the mouse takes hold of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Grain {
    Character,
    Word,
    Line,
}

pub struct Field {
    kind: Kind,
    label: Said,
    hint: Option<Said>,
    /// The label is only read out, since what is beside the field says it already.
    bare: bool,
    /// Lower, over a list that it searches.
    small: bool,
    /// Left free at its end for something that lies over it.
    kept: f32,
    text: Text,
    /// What the text is elsewhere. Until someone edits it, the field shows this.
    saved: String,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The caret is at the end of a row that wraps, and not at the start of the next.
    row_end: bool,
    /// How it was last drawn: the letters, and the width it wrapped to.
    drawn_as: Option<(TextStyle, Option<Pixels>)>,
    /// Where the text was drawn.
    origin: Point<Pixels>,
    shown: Rc<RefCell<Option<Shown>>>,
    /// The caret went somewhere, and has to be seen there.
    follow: bool,
    /// Where Up and Down would like to go, from the left.
    column: Option<Pixels>,
    /// What the mouse took hold of, until the button is let go.
    held: Option<(Grain, Range<usize>)>,
    revealed: bool,
    /// The whole window lost the focus, and not this field in it.
    window_left: bool,
    /// The half of its blinking in which the caret is not seen.
    dark: bool,
    blinking: Option<Task<()>>,
}

impl Field {
    pub fn new(
        kind: Kind,
        label: impl Into<Said>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true).tab_index(0);
        // What was being composed stays, but the input method no longer has it.
        cx.on_blur(&focus, window, |this, window, cx| {
            if let Some(composed) = this.text.composed()
                && window.is_window_active()
            {
                Ending::begin(&this.text()[composed], window, cx);
            }
            this.text.settle();
            this.window_left = !window.is_window_active();
            this.blinking = None;
            cx.notify();
        })
        .detach();
        cx.on_focus(&focus, window, |this, window, cx| {
            let back = std::mem::take(&mut this.window_left);
            this.light(cx);
            // As a browser does it for Tab, so that typing replaces what was there.
            if !back && this.kind != Kind::Lines && layers::tabbed(window, cx) {
                this.select_all();
                this.moved(cx);
            }
        })
        .detach();
        Self {
            kind,
            label: label.into(),
            hint: None,
            bare: false,
            small: false,
            kept: 0.,
            text: Text::default(),
            saved: String::new(),
            focus,
            scroll: ScrollHandle::new(),
            row_end: false,
            drawn_as: None,
            origin: Point::default(),
            shown: Rc::default(),
            follow: false,
            column: None,
            held: None,
            revealed: false,
            window_left: false,
            dark: false,
            blinking: None,
        }
    }

    /// What it says while it is empty.
    pub fn hint_with(mut self, hint: impl Into<Said>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub fn keep_free(mut self, kept: f32) -> Self {
        self.kept = kept;
        self
    }

    pub fn text(&self) -> &str {
        self.text.as_str()
    }

    /// As it is sent: without the space around it.
    pub fn trimmed(&self) -> &str {
        self.text().trim()
    }

    /// Whether the member has written something that is not saved.
    pub fn edited(&self) -> bool {
        self.text() != self.saved
    }

    /// The text was saved, or changed elsewhere. What the member is writing stays, and so
    /// does the caret.
    pub fn set_saved(&mut self, text: &str, cx: &mut Context<Self>) {
        if !self.edited() && self.text.composed().is_none() && self.text() != text {
            self.text.replace(text);
        }
        self.saved = text.into();
        cx.notify();
    }

    /// Another text, whatever was in it.
    pub fn set(&mut self, text: &str, cx: &mut Context<Self>) {
        self.saved = text.into();
        self.reset(cx);
    }

    /// As if the member had deleted it all, which they can undo.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.fill_in("", cx);
    }

    /// Drops what the member has written.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.text.replace(&self.saved);
        self.row_end = false;
        cx.notify();
    }

    /// To give it the focus, or to give it back.
    pub fn handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    pub fn saved(&self) -> &str {
        &self.saved
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
    }

    fn hint(&self, cx: &App) -> SharedString {
        let hint = self.hint.as_ref();
        hint.map(|hint| hint.now(cx)).unwrap_or_default()
    }

    fn covered(&self) -> bool {
        self.kind == Kind::Secret && !self.revealed
    }

    fn drawn_text(&self) -> SharedString {
        if self.covered() {
            COVER.repeat(self.text().graphemes(true).count()).into()
        } else {
            self.text().to_string().into()
        }
    }

    /// Where a place in the text is in the drawn text.
    fn drawn_place(&self, at: usize) -> usize {
        if self.covered() {
            self.text()[..at].graphemes(true).count() * COVER.len()
        } else {
            at
        }
    }

    fn drawn_range(&self, range: Range<usize>) -> Range<usize> {
        self.drawn_place(range.start)..self.drawn_place(range.end)
    }

    /// The other way round.
    fn place_drawn(&self, at: usize) -> usize {
        if self.covered() {
            let mut places = self.text().grapheme_indices(true).map(|(at, _)| at);
            places.nth(at / COVER.len()).unwrap_or(self.text().len())
        } else {
            at
        }
    }

    /// Where the caret is drawn.
    fn spot(&self) -> Spot {
        Spot {
            at: self.drawn_place(self.text.caret()),
            row_end: self.row_end,
        }
    }

    /// The rows of the text as it is now. More than one key can come before it is drawn.
    fn rows(&self, window: &Window) -> Rc<Rows> {
        let text = self.drawn_text();
        let composed = self.text.composed().map(|range| self.drawn_range(range));
        let (style, width) = match &self.drawn_as {
            Some(drawn_as) => drawn_as,
            None => &(window.text_style(), None),
        };
        Rc::new(Rows::new(text, composed, style, *width, window))
    }

    /// Scrolls as far as the caret needs, and says how far that was. The text is about to
    /// be drawn at `origin`.
    fn scroll_to_caret(&mut self, rows: &Rows, origin: Point<Pixels>) -> Point<Pixels> {
        if !std::mem::take(&mut self.follow) {
            return Point::default();
        }
        let view = self.scroll.bounds();
        let caret = rows.caret(self.spot()) + origin;
        let (before, most) = (self.scroll.offset(), self.scroll.max_offset());
        let toward = |low: Pixels, high: Pixels, start: Pixels, end: Pixels| {
            (low - start).max(px(0.)) + (high - end).min(px(0.))
        };
        let x = toward(view.left(), view.right(), caret.left(), caret.right());
        let (top, bottom) = (view.top() + PADDING, view.bottom() - PADDING);
        let y = toward(top, bottom, caret.top(), caret.bottom());
        let after = point(
            (before.x + x).clamp(-most.x, px(0.)),
            (before.y + y).clamp(-most.y, px(0.)),
        );
        self.scroll.set_offset(after);
        after - before
    }

    /// The member did something: the caret is seen where it is now.
    fn moved(&mut self, cx: &mut Context<Self>) {
        self.follow = true;
        self.dark = false;
        // Only while it has the focus.
        if self.blinking.is_some() {
            self.light(cx);
        }
        cx.notify();
    }

    /// As a screen reader does it: another text in place of all.
    fn fill_in(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text.settle();
        self.select_all();
        self.insert(Edit::Once, text);
        self.moved(cx);
    }

    /// Shows the caret, and has it blink from now on.
    fn light(&mut self, cx: &mut Context<Self>) {
        self.dark = false;
        self.blinking = (!cx.reduce_motion()).then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(BLINK).await;
                    let turned = this.update(cx, |this, cx| {
                        this.dark = !this.dark;
                        cx.notify();
                    });
                    if turned.is_err() {
                        return;
                    }
                }
            })
        });
    }

    /// Takes hold of what is under the pointer.
    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // It would move away from what is being composed.
        if self.text.composed().is_some() {
            return;
        }
        let grain = match event.click_count {
            0 | 1 => Grain::Character,
            2 => Grain::Word,
            _ => Grain::Line,
        };
        let (spot, range) = self.under(event.position, grain, window);
        self.held = Some((grain, range.clone()));
        if grain == Grain::Character {
            self.text.move_to(spot.at, event.modifiers.shift);
            self.row_end = spot.row_end;
            self.held = Some((grain, self.text.anchor()..self.text.anchor()));
        } else {
            self.text.select(range.start, range.end);
            self.row_end = false;
        }
        self.column = None;
        self.moved(cx);
    }

    /// The other button opens a menu, for the selection if it is pressed there.
    fn press_other(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.text.composed().is_some() {
            return;
        }
        let (spot, _) = self.under(event.position, Grain::Character, window);
        let selected = self.text.selected();
        if selected.is_empty() || !(selected.start..=selected.end).contains(&spot.at) {
            self.text.move_to(spot.at, false);
            self.row_end = spot.row_end;
            self.moved(cx);
        }
        window.focus(&self.focus, cx);
        self.open_menu(Place::at(event.position), window, cx);
        // The press is not for whatever the field stands on.
        window.prevent_default();
        cx.stop_propagation();
    }

    /// The nearest place, and the character, word or line under the pointer.
    fn under(&self, point: Point<Pixels>, grain: Grain, window: &Window) -> (Spot, Range<usize>) {
        let rows = self.rows(window);
        let point = point - self.origin;
        let near = rows.spot(point);
        let past = rows.caret(near).left() > point.x;
        let spot = self.placed(near);
        let character = if past {
            self.text.before(spot.at)
        } else {
            spot.at
        };
        let range = match grain {
            Grain::Character => spot.at..spot.at,
            _ if self.covered() => 0..self.text().len(),
            Grain::Word => self.text.word_at(character),
            Grain::Line => self.text.line_at(spot.at),
        };
        (spot, range)
    }

    fn let_go(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.held.take().is_some() {
            cx.notify();
        }
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((grain, from)) = self.held.clone() else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.held = None;
            return cx.notify();
        }
        let (spot, to) = self.under(event.position, grain, window);
        if to.start < from.start {
            self.text.select(from.end, to.start);
        } else {
            self.text.select(from.start, to.end.max(from.end));
        }
        self.row_end = grain == Grain::Character && spot.row_end;
        self.moved(cx);
    }

    /// What can be put in this field: one line stays one, and nothing unseen gets in.
    fn cleaned(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if self.kind == Kind::Lines {
            return text
                .chars()
                .filter(|it| !it.is_control() || matches!(it, '\n' | '\t'))
                .collect();
        }
        text.trim_matches('\n')
            .replace(['\n', '\t'], " ")
            .chars()
            .filter(|it| !it.is_control())
            .collect()
    }

    fn insert(&mut self, edit: Edit, text: &str) {
        let text = self.cleaned(text);
        self.text.put(edit, self.text.selected(), &text);
        self.row_end = false;
    }

    /// Deletes what is selected, or else up to a place.
    fn delete(&mut self, edit: Edit, to: usize) {
        let selected = self.text.selected();
        let caret = self.text.caret();
        let (edit, range) = if selected.is_empty() {
            (edit, caret.min(to)..caret.max(to))
        } else {
            (Edit::Once, selected)
        };
        self.text.put(edit, range, "");
        self.row_end = false;
    }

    fn copy(&self, cx: &mut Context<Self>) {
        let selected = self.text.selected();
        if !selected.is_empty() && !self.covered() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.text()[selected].into()));
        }
    }

    fn cut(&mut self, cx: &mut Context<Self>) {
        if self.covered() {
            return;
        }
        self.copy(cx);
        self.delete(Edit::Once, self.text.caret());
    }

    fn paste_from(&mut self, item: Option<ClipboardItem>) {
        if let Some(text) = item.and_then(|item| item.text()) {
            self.insert(Edit::Once, &text);
        }
    }

    pub fn select_all(&mut self) {
        self.text.move_to(0, false);
        self.text.move_to(self.text().len(), true);
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // What types a character comes through the input handler.
        if event.prefer_character_input {
            return;
        }
        // The input method has the keys until it is done.
        if self.text.composed().is_some() {
            return cx.stop_propagation();
        }
        let stroke = &event.keystroke;
        let Modifiers { shift, alt, .. } = stroke.modifiers;
        if is_menu_key(event) {
            let caret = self.rows(window).caret(self.spot()) + self.origin;
            cx.stop_propagation();
            return self.open_menu(Place::of(caret), window, cx);
        }
        let mac = cx.platform_info().is_mac();
        // Control with Alt is AltGr, which types characters on many keyboards.
        let command = stroke.modifiers.secondary(cx) && !alt;
        let word = if mac { alt } else { command };
        let key = stroke.key.as_str();
        // As a Mac has it.
        let (key, word) = match (mac && command, key) {
            (true, "left") => ("home", false),
            (true, "right") => ("end", false),
            (true, "up") => ("home", true),
            (true, "down") => ("end", true),
            _ => (key, word),
        };
        let column = self.column.take();
        if self.command(key, command, shift, cx)
            || self.go(key, word, shift, window)
            || self.go_by_rows(key, column, shift, window)
        {
            cx.stop_propagation();
            self.moved(cx);
        }
    }

    /// The keys that change the text or the clipboard.
    fn command(&mut self, key: &str, command: bool, shift: bool, cx: &mut Context<Self>) -> bool {
        match (key, command, shift) {
            ("a", true, false) => self.select_all(),
            ("c", true, false) | ("insert", true, false) => self.copy(cx),
            ("x", true, false) | ("delete", false, true) => self.cut(cx),
            ("v", true, false) | ("insert", false, true) => {
                self.paste_from(cx.read_from_clipboard())
            }
            ("enter", false, _) if self.kind == Kind::Lines => self.insert(Edit::Typing, "\n"),
            ("enter", false, _) => cx.emit(Submitted),
            ("z", true, false) => self.text.undo(),
            ("z", true, true) | ("y", true, false) => self.text.redo(),
            _ => return false,
        }
        true
    }

    /// The keys that move the caret, and those that delete up to where it would go.
    fn go(&mut self, key: &str, word: bool, select: bool, window: &Window) -> bool {
        // Where its words are is part of a secret.
        let key = match key {
            "left" if word && self.covered() => "home",
            "right" if word && self.covered() => "end",
            _ => key,
        };
        let covered = self.covered();
        let text = &self.text;
        let caret = text.caret();
        let selected = text.selected();
        let leaves = !select && !selected.is_empty();
        let to = |at| Spot { at, row_end: false };
        let spot = match (key, word) {
            ("backspace", false) => {
                self.delete(Edit::Backspace, text.before(caret));
                return true;
            }
            ("backspace", true) => {
                let to = if covered { 0 } else { text.word_before(caret) };
                self.delete(Edit::Backspace, to);
                return true;
            }
            ("delete", false) => {
                self.delete(Edit::Delete, text.after(caret));
                return true;
            }
            ("delete", true) => {
                let end = text.as_str().len();
                let to = if covered { end } else { text.word_after(caret) };
                self.delete(Edit::Delete, to);
                return true;
            }
            ("left", false) if leaves => to(selected.start),
            ("right", false) if leaves => to(selected.end),
            ("left", false) => to(text.before(caret)),
            ("right", false) => to(text.after(caret)),
            ("left", true) => to(text.word_before(caret)),
            ("right", true) => to(text.word_after(caret)),
            ("home", true) => to(0),
            ("end", true) => to(self.text().len()),
            ("home", false) => self.placed(self.rows(window).row_ends(self.spot())[0]),
            ("end", false) => self.placed(self.rows(window).row_ends(self.spot())[1]),
            _ => return false,
        };
        self.text.move_to(spot.at, select);
        self.row_end = spot.row_end;
        true
    }

    /// Up and down. The caret stays under where it began, past shorter rows.
    fn go_by_rows(
        &mut self,
        key: &str,
        column: Option<Pixels>,
        select: bool,
        window: &Window,
    ) -> bool {
        let rows = self.rows(window);
        let page = (self.scroll.bounds().size.height / rows.row_height) as isize - 1;
        let down = match key {
            "up" => -1,
            "down" => 1,
            "pageup" => -page.max(1),
            "pagedown" => page.max(1),
            _ => return false,
        };
        let from = self.spot();
        let column = column.unwrap_or(rows.caret(from).left());
        let spot = self.placed(rows.beside(from, down, column));
        self.text.move_to(spot.at, select);
        self.row_end = spot.row_end;
        self.column = Some(column);
        true
    }

    /// A drawn place as one in the text.
    fn placed(&self, spot: Spot) -> Spot {
        Spot {
            at: self.place_drawn(spot.at),
            ..spot
        }
    }

    /// Holds back a key that the whole window listens to, while an input method has it.
    fn hold_back<A>(&mut self, _: &A, _: &mut Window, cx: &mut Context<Self>) {
        if self.text.composed().is_none() {
            cx.propagate();
        }
    }
}

/// A composition whose field has lost the focus. Windows ends one only when the next place
/// takes no text, and then says what was composed once more. So the next field takes none
/// until that is over, and not what has stayed in the first.
#[derive(Default)]
struct Ending(Option<String>);

impl Global for Ending {}

impl Ending {
    fn begin(composed: &str, window: &mut Window, cx: &mut App) {
        cx.set_global(Self(Some(composed.into())));
        // Windows asks after it has drawn a frame, and a callback comes before one.
        window.on_next_frame(|window, _| {
            window.refresh();
            window.on_next_frame(|window, cx| {
                cx.set_global(Self(None));
                window.refresh();
            });
        });
        window.refresh();
    }

    fn of(cx: &mut App) -> Option<&str> {
        cx.default_global::<Self>().0.as_deref()
    }
}

impl EntityInputHandler for Field {
    fn accepts_text_input(&self, _: &mut Window, cx: &mut Context<Self>) -> bool {
        Ending::of(cx).is_none()
    }

    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        if self.covered() {
            return None;
        }
        let range = self.text.bytes_of(range);
        *adjusted = Some(self.text.to_utf16(range.clone()));
        Some(self.text()[range].into())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.text.to_utf16(self.text.selected()),
            reversed: self.text.backwards(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.text.composed().map(|range| self.text.to_utf16(range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.text.settle();
        cx.notify();
    }

    fn paste(&mut self, item: ClipboardItem, _: &mut Window, cx: &mut Context<Self>) {
        self.paste_from(Some(item));
        self.moved(cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if Ending::of(cx).is_some_and(|ending| new.is_empty() || ending == new) {
            return;
        }
        let range = range.map(|range| self.text.bytes_of(range));
        let new = self.cleaned(new);
        if self.text.composed().is_some() {
            self.text.compose(range, &new, new.len()..new.len());
            self.text.settle();
        } else if !new.is_empty() || range.is_some() {
            let range = range.unwrap_or(self.text.selected());
            self.text.put(Edit::Typing, range, &new);
        }
        self.row_end = false;
        self.column = None;
        self.moved(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if Ending::of(cx).is_some() {
            return;
        }
        let range = range.map(|range| self.text.bytes_of(range));
        let end = new.len()..new.len();
        let caret = selected.map_or(end, |range| text::from_utf16(new, range));
        self.text.compose(range, new, caret);
        self.row_end = false;
        self.moved(cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.drawn_range(self.text.bytes_of(range));
        let rows = self.rows(window);
        let at = |at| rows.caret(Spot { at, row_end: false });
        let covered = rows.covered(range.clone()).into_iter().next();
        Some(covered.unwrap_or(at(range.start)) + self.origin)
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let spot = self.placed(self.rows(window).spot(point - self.origin));
        Some(self.text.to_utf16(spot.at..spot.at).start)
    }
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let label = self.label.now(cx);
        let focused = self.focus.is_focused(window);
        let lines = self.kind == Kind::Lines;
        let role = match self.kind {
            Kind::Lines => Role::MultilineTextInput,
            Kind::Secret if self.covered() => Role::PasswordInput,
            Kind::Line | Kind::Secret => Role::TextInput,
        };
        let shown = self.shown.clone();
        let this = cx.weak_entity();
        let text = div()
            .id("text")
            .restrict_scroll_to_axis()
            .track_scroll(&self.scroll)
            .py(if self.small { px(7.) } else { PADDING })
            .line_height(px(21.))
            .when(self.small, |text| text.text_size(px(12.)))
            .map(|text| {
                if lines {
                    text.max_h(px(138.)).overflow_y_scroll()
                } else {
                    text.flex().overflow_x_scroll()
                }
            })
            .child(Drawing(cx.entity()));
        let input = div()
            .id("field")
            .role(role)
            .aria_label(label.clone())
            .aria_value(self.drawn_text())
            .aria_placeholder(self.hint(cx))
            .on_a11y_action(Action::SetValue, move |data, _, cx| {
                if let Some(ActionData::Value(text)) = data {
                    let _ = this.update(cx, |this, cx| this.fill_in(text, cx));
                }
            })
            .a11y_synthetic_children(move |builder| {
                if let Some(shown) = &*shown.borrow() {
                    shown.tell(builder);
                }
            })
            .track_focus(&self.focus)
            .cursor_text()
            .on_action(cx.listener(Self::hold_back::<NextControl>))
            .on_action(cx.listener(Self::hold_back::<PreviousControl>))
            .on_action(cx.listener(Self::hold_back::<Dismiss>))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::press_other))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::let_go))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::let_go))
            .relative()
            .flex_1()
            .min_w_0()
            .rounded(px(if self.small { 8. } else { 6. }))
            .bg(if self.small { look.bg } else { look.field })
            .border_1()
            .border_color(look.border)
            .px(px(11.))
            .pr(px(11. + self.kept))
            .when(focused, |input| {
                input.children(focus_mark(look, Focus::Button, 6., 1.))
            })
            .child(text)
            .when(lines, |input| {
                input.child(Scrollbar::new(look, "scrollbar", &self.scroll))
            });
        div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .when(!self.bare, |field| {
                let label = label.clone();
                field.child(div().text_size(px(14.)).line_height(px(21.)).child(label))
            })
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(input)
                    .when(self.kind == Kind::Secret, |row| {
                        let (word, icon) = if self.revealed {
                            (own::HIDE_TEXT, icons::EYE_OFF)
                        } else {
                            (own::SHOW_TEXT, icons::EYE)
                        };
                        let name = fill(say(word, cx), "name", &label);
                        let turn = cx.listener(|this, _, _, cx| {
                            this.revealed = !this.revealed;
                            this.moved(cx);
                        });
                        row.child(IconButton::new(look, "reveal", name, icon, turn))
                    }),
            )
    }
}

#[cfg(test)]
mod tests;
