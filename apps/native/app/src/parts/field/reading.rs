//! The text as a screen reader follows it: runs of characters, and the caret among them.

use gpui::{
    A11ySubtreeBuilder, Pixels, Point,
    accesskit::{Node, NodeId, Rect, Role, TextDirection, TextPosition, TextSelection},
};
use unicode_segmentation::UnicodeSegmentation;

use super::drawing::Rows;

/// A run's places are counted in a byte.
const LONGEST: usize = 200;

/// Its characters. One that is too long for a byte, under very many accents, is told in
/// parts.
fn characters(text: &str) -> Vec<(usize, &str)> {
    let mut parts = Vec::new();
    for (mut at, mut character) in text.grapheme_indices(true) {
        while character.len() > usize::from(u8::MAX) {
            let (part, rest) = character.split_at(character.floor_char_boundary(u8::MAX.into()));
            parts.push((at, part));
            (at, character) = (at + part.len(), rest);
        }
        parts.push((at, character));
    }
    parts
}

/// What the last frame showed.
pub struct Shown {
    pub rows: std::rc::Rc<Rows>,
    pub origin: Point<Pixels>,
    pub scale: f32,
    /// Where the selection was begun, and the caret.
    pub anchor: usize,
    pub caret: usize,
}

impl Shown {
    pub fn tell(&self, builder: &mut A11ySubtreeBuilder) {
        let mut runs: Vec<(NodeId, Node, usize)> = Vec::new();
        let place = |runs: &[(NodeId, Node, usize)], at: usize| {
            let index = runs.partition_point(|run| run.2 <= at).saturating_sub(1);
            let (node, run, start) = runs.get(index)?;
            let mut end = *start;
            let characters = run.character_lengths().iter();
            let before = characters.take_while(|length| {
                end += usize::from(**length);
                end <= at
            });
            Some(TextPosition {
                node: *node,
                character_index: before.count(),
            })
        };
        for (row, (range, ends_line)) in self.rows.ranges().enumerate() {
            let text = &self.rows.text[range.start..range.end + usize::from(ends_line)];
            let characters = characters(text);
            let mut on_line = None;
            // An empty text is a run too: the caret is in it.
            let empty = characters.is_empty().then_some(&characters[..]);
            for part in characters.chunks(LONGEST).chain(empty) {
                let id = builder.synthetic_node_id(runs.len());
                let start = range.start + part.first().map_or(0, |(at, _)| *at);
                let value: String = part.iter().map(|(_, text)| *text).collect();
                let lefts = part
                    .iter()
                    .map(|(at, _)| self.rows.left(row, range.start + at));
                let lefts: Vec<f32> = lefts.map(|x| f32::from(x) * self.scale).collect();
                let end = self.rows.left(row, (start + value.len()).min(range.end));
                let end = f32::from(end) * self.scale;
                let first = lefts.first().copied().unwrap_or(end);
                let rights = lefts.iter().skip(1).copied().chain([end]);
                let widths: Vec<f32> = lefts.iter().zip(rights).map(|(l, r)| r - l).collect();
                let height = f32::from(self.rows.row_height) * self.scale;
                let left = f32::from(self.origin.x) * self.scale;
                let top = f32::from(self.origin.y) * self.scale + height * row as f32;
                let words = value.split_word_bound_indices();
                let words = words.filter(|(_, word)| !word.trim().is_empty());
                let words: Vec<u8> = words
                    .filter_map(|(at, _)| part.iter().position(|(from, _)| from - part[0].0 == at))
                    .map(|index| index as u8)
                    .collect();

                let mut node = Node::new(Role::TextRun);
                node.set_text_direction(TextDirection::LeftToRight);
                node.set_character_lengths(
                    part.iter()
                        .map(|(_, text)| text.len() as u8)
                        .collect::<Vec<_>>(),
                );
                node.set_character_positions(lefts.iter().map(|x| x - first).collect::<Vec<_>>());
                node.set_character_widths(widths);
                node.set_word_starts(words);
                node.set_bounds(Rect {
                    x0: f64::from(left + first),
                    y0: f64::from(top),
                    x1: f64::from(left + end),
                    y1: f64::from(top + height),
                });
                node.set_value(value);
                if let Some(before) = on_line.replace(id) {
                    node.set_previous_on_line(before);
                    if let Some((_, run, _)) = runs.last_mut() {
                        run.set_next_on_line(id);
                    }
                }
                runs.push((id, node, start));
            }
        }
        if let (Some(anchor), Some(focus)) = (place(&runs, self.anchor), place(&runs, self.caret)) {
            builder
                .parent_node()
                .set_text_selection(TextSelection { anchor, focus });
        }
        for (id, node, _) in runs {
            builder.push_child(id, node);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_character_is_longer_than_a_byte_can_say() {
        // One letter under 130 accents of two bytes each.
        let tall = format!("a{}b", "\u{301}".repeat(130));
        let characters = characters(&tall);
        assert!(characters.iter().all(|(_, text)| text.len() <= 255));
        let whole: String = characters.iter().map(|(_, text)| *text).collect();
        assert_eq!(whole, tall);
        assert_eq!(characters.last(), Some(&(261, "b")));
    }
}
