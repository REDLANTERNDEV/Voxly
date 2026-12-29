//! Text while someone edits it. Places are bytes, and always between two characters as a
//! reader sees them: an emoji of many parts is one.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// How many steps back are kept.
const STEPS: usize = 200;

#[derive(Clone, Default, PartialEq, Eq)]
struct State {
    text: String,
    /// Where the selection was begun. The caret is its other end.
    anchor: usize,
    caret: usize,
}

/// What an edit is, because edits of a kind that follow each other are undone together.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    /// Word by word.
    Typing,
    Backspace,
    Delete,
    /// Always a step of its own.
    Once,
}

#[derive(Default)]
pub struct Text {
    now: State,
    undo: Vec<State>,
    redo: Vec<State>,
    /// The step that the next edit can still belong to.
    step: Option<Edit>,
    /// What an input method is composing. It can still change into something else.
    composed: Option<Range<usize>>,
}

impl Text {
    pub fn as_str(&self) -> &str {
        &self.now.text
    }

    pub fn caret(&self) -> usize {
        self.now.caret
    }

    pub fn anchor(&self) -> usize {
        self.now.anchor
    }

    pub fn selected(&self) -> Range<usize> {
        self.now.anchor.min(self.now.caret)..self.now.anchor.max(self.now.caret)
    }

    pub fn backwards(&self) -> bool {
        self.now.caret < self.now.anchor
    }

    /// The nearest place at or before this one.
    fn place(&self, at: usize) -> usize {
        let whole = |(start, part): (usize, &str)| (start + part.len() > at).then_some(start);
        let mut parts = self.now.text.grapheme_indices(true);
        parts.find_map(whole).unwrap_or(self.now.text.len())
    }

    pub fn before(&self, at: usize) -> usize {
        let part = self.now.text[..at].graphemes(true).next_back();
        at - part.map_or(0, str::len)
    }

    pub fn after(&self, at: usize) -> usize {
        let part = self.now.text[at..].graphemes(true).next();
        at + part.map_or(0, str::len)
    }

    /// Where a word begins, or a run of dots and the like, and where a line ends.
    fn stops(&self) -> impl DoubleEndedIterator<Item = usize> {
        let mut dots = false;
        let mut stops = Vec::new();
        for (at, part) in self.now.text.split_word_bound_indices() {
            let after_dots = dots;
            dots = part.chars().all(|it| it.is_ascii_punctuation());
            let empty = part.trim().is_empty() && !part.contains('\n');
            if !empty && !(dots && after_dots) {
                stops.push(at);
            }
        }
        stops.into_iter()
    }

    pub fn word_before(&self, at: usize) -> usize {
        self.stops().rfind(|stop| *stop < at).unwrap_or(0)
    }

    pub fn word_after(&self, at: usize) -> usize {
        let end = self.now.text.len();
        self.stops().find(|stop| *stop > at).unwrap_or(end)
    }

    /// The word that a character belongs to, or the last.
    pub fn word_at(&self, at: usize) -> Range<usize> {
        let words = self.now.text.split_word_bound_indices();
        let mut words = words.map(|(start, word)| start..start + word.len());
        let end = self.now.text.len();
        words
            .find(|word| word.end > at || word.end == end)
            .unwrap_or_default()
    }

    pub fn line_at(&self, at: usize) -> Range<usize> {
        let (before, after) = self.now.text.split_at(at);
        let start = before.rfind('\n').map_or(0, |at| at + 1);
        start
            ..after
                .find('\n')
                .map_or(self.now.text.len(), |more| at + more)
    }

    pub fn select(&mut self, anchor: usize, caret: usize) {
        self.move_to(anchor, false);
        self.move_to(caret, true);
    }

    pub fn move_to(&mut self, at: usize, select: bool) {
        self.step = None;
        self.now.caret = self.place(at);
        if !select {
            self.now.anchor = self.now.caret;
        }
    }

    pub fn composed(&self) -> Option<Range<usize>> {
        self.composed.clone()
    }

    fn begin_step(&mut self) {
        self.undo.push(self.now.clone());
        if self.undo.len() > STEPS {
            self.undo.remove(0);
        }
    }

    /// Puts what is composed by now in place of what was, or of what is selected. `caret`
    /// is counted from its start. The whole composition is one step.
    pub fn compose(&mut self, range: Option<Range<usize>>, new: &str, caret: Range<usize>) {
        let range = range.or(self.composed()).unwrap_or(self.selected());
        if self.composed.is_none() {
            if range.is_empty() && new.is_empty() {
                return;
            }
            self.begin_step();
            self.redo.clear();
        }
        self.now.text.replace_range(range.clone(), new);
        self.now.anchor = range.start + caret.start;
        self.now.caret = range.start + caret.end;
        self.composed = Some(range.start..range.start + new.len());
        if new.is_empty() {
            self.settle();
        }
    }

    /// What was composed is now text like any other.
    pub fn settle(&mut self) {
        if self.composed.take().is_none() {
            return;
        }
        if self.undo.last() == Some(&self.now) {
            self.undo.pop();
        }
        self.step = None;
    }

    /// Puts text in place of a part, and the caret after it.
    pub fn put(&mut self, edit: Edit, range: Range<usize>, new: &str) {
        if range.is_empty() && new.is_empty() {
            return;
        }
        let begins_word = self.now.text[..range.start].ends_with(char::is_whitespace)
            && !new.starts_with(char::is_whitespace);
        let same_step = self.step == Some(edit)
            && match edit {
                Edit::Typing => range.is_empty() && !begins_word,
                Edit::Backspace | Edit::Delete => true,
                Edit::Once => false,
            };
        if !same_step {
            self.begin_step();
        }
        self.redo.clear();
        self.now.text.replace_range(range.clone(), new);
        // It can have joined what follows it.
        let end = range.start + new.len();
        let place = self.place(end);
        let end = if place < end { self.after(place) } else { end };
        self.move_to(end, false);
        self.step = Some(edit);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(before) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.now, before));
        }
        self.step = None;
    }

    pub fn redo(&mut self) {
        if let Some(after) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.now, after));
        }
        self.step = None;
    }

    /// Another text altogether. The caret stays where it was, as far as it can.
    pub fn replace(&mut self, text: &str) {
        *self = Self {
            now: State {
                text: text.into(),
                ..self.now
            },
            ..Self::default()
        };
        self.now.anchor = self.place(self.now.anchor);
        self.now.caret = self.place(self.now.caret);
    }

    /// As Windows and the Mac count: in UTF-16.
    pub fn to_utf16(&self, range: Range<usize>) -> Range<usize> {
        let count = |at: usize| self.now.text[..at].encode_utf16().count();
        count(range.start)..count(range.end)
    }

    pub fn bytes_of(&self, range: Range<usize>) -> Range<usize> {
        from_utf16(&self.now.text, range)
    }
}

pub fn from_utf16(text: &str, range: Range<usize>) -> Range<usize> {
    let find = |count: usize| {
        let mut units = 0;
        let mut characters = text.char_indices();
        let found = characters.find(|(_, character)| {
            units += character.len_utf16();
            units > count
        });
        found.map_or(text.len(), |(at, _)| at)
    };
    let start = find(range.start);
    start..find(range.end).max(start)
}
