//! Where each row of a field's text is, and how the text is drawn.

use std::{ops::Range, rc::Rc};

use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, ElementInputHandler, Entity, GlobalElementId,
    InspectorElementId, LayoutId, MouseMoveEvent, Pixels, Point, SharedString, Style, TextAlign,
    TextStyle, UnderlineStyle, Window, WrappedLine, fill, point, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use super::{Field, Kind, reading::Shown};
use crate::settings::look;

/// Its line, and the room for it after the last character.
const CARET: Pixels = px(1.);

/// A row as it is seen. A line that is too long has more than one.
struct Row {
    line: usize,
    /// Its part of the drawn text.
    range: Range<usize>,
    /// Where it begins in its line.
    x: Pixels,
}

/// A place in the text, and which end of the row it is drawn at where a line wraps: the
/// end of one row and the start of the next are the same place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    pub at: usize,
    pub row_end: bool,
}

pub struct Rows {
    pub text: SharedString,
    lines: Vec<(usize, WrappedLine)>,
    rows: Vec<Row>,
    pub row_height: Pixels,
}

impl Rows {
    /// `composed` is underlined, as the text of an input method is until it is chosen.
    pub fn new(
        text: SharedString,
        composed: Option<Range<usize>>,
        style: &TextStyle,
        width: Option<Pixels>,
        window: &Window,
    ) -> Self {
        let composed = composed.unwrap_or_default();
        let mut runs = [
            style.to_run(composed.start),
            style.to_run(composed.len()),
            style.to_run(text.len() - composed.end),
        ];
        runs[1].underline = Some(UnderlineStyle {
            thickness: px(1.),
            ..Default::default()
        });
        let size = style.font_size.to_pixels(window.rem_size());
        let shaped = window
            .text_system()
            .shape_text(text.clone(), size, &runs, width, None);
        let (mut lines, mut rows, mut start) = (Vec::new(), Vec::new(), 0);
        for line in shaped.unwrap_or_default() {
            let end = start + line.len();
            let mut row = Row {
                line: lines.len(),
                range: start..end,
                x: px(0.),
            };
            for boundary in line.wrap_boundaries() {
                let glyph = &line.runs()[boundary.run_ix].glyphs[boundary.glyph_ix];
                let next = Row {
                    line: lines.len(),
                    range: start + glyph.index..end,
                    x: glyph.position.x,
                };
                row.range.end = next.range.start;
                rows.push(std::mem::replace(&mut row, next));
            }
            rows.push(row);
            lines.push((start, line));
            // The line break.
            start = end + 1;
        }
        Self {
            text,
            lines,
            rows,
            row_height: style.line_height_in_pixels(window.rem_size()),
        }
    }

    fn size(&self) -> gpui::Size<Pixels> {
        let widest = self.lines.iter().map(|(_, line)| line.width());
        size(
            (widest.fold(px(0.), Pixels::max) + CARET).ceil(),
            self.row_height * self.rows.len() as f32,
        )
    }

    fn row_of(&self, spot: Spot) -> usize {
        let after = self.rows.partition_point(|row| row.range.start <= spot.at);
        let row = after.saturating_sub(1);
        let before = row.saturating_sub(1);
        if spot.row_end && self.rows[before].range.end == spot.at {
            before
        } else {
            row
        }
    }

    /// From the left of its row.
    fn x(&self, row: &Row, at: usize) -> Pixels {
        let (start, line) = &self.lines[row.line];
        line.unwrapped_layout.x_for_index(at - start) - row.x
    }

    /// The part of the text in each row, and whether a line break follows it.
    pub fn ranges(&self) -> impl Iterator<Item = (Range<usize>, bool)> {
        self.rows.iter().enumerate().map(|(index, row)| {
            let next = self.rows.get(index + 1);
            (
                row.range.clone(),
                next.is_some_and(|next| next.line != row.line),
            )
        })
    }

    /// How far from the left a place is, in a row.
    pub fn left(&self, row: usize, at: usize) -> Pixels {
        self.x(&self.rows[row], at)
    }

    /// The nearest place in a row.
    fn nearest(&self, index: usize, x: Pixels) -> Spot {
        let row = &self.rows[index];
        let mut nearest = row.range.start;
        let mut distance = x.abs();
        for (offset, part) in self.text[row.range.clone()].grapheme_indices(true) {
            let at = row.range.start + offset + part.len();
            let away = (self.x(row, at) - x).abs();
            if away <= distance {
                (nearest, distance) = (at, away);
            }
        }
        Spot {
            at: nearest,
            row_end: nearest == row.range.end,
        }
    }

    /// The place at a point, counted from the top left of the text.
    pub fn spot(&self, point: Point<Pixels>) -> Spot {
        let row = (point.y / self.row_height).max(0.) as usize;
        self.nearest(row.min(self.rows.len() - 1), point.x)
    }

    /// The start and end of its row.
    pub fn row_ends(&self, spot: Spot) -> [Spot; 2] {
        let row = &self.rows[self.row_of(spot)].range;
        let end = |at, row_end| Spot { at, row_end };
        [end(row.start, false), end(row.end, true)]
    }

    /// The place some rows further down, or up, and as near to `x` as it can be. Beyond the
    /// first and last row it is the start and end of the text.
    pub fn beside(&self, spot: Spot, down: isize, x: Pixels) -> Spot {
        let row = self.row_of(spot) as isize + down;
        let end = |at| Spot { at, row_end: false };
        match usize::try_from(row) {
            Err(_) => end(0),
            Ok(row) if row >= self.rows.len() => end(self.text.len()),
            Ok(row) => self.nearest(row, x),
        }
    }

    pub fn caret(&self, spot: Spot) -> Bounds<Pixels> {
        let index = self.row_of(spot);
        let x = self.x(&self.rows[index], spot.at);
        let top = self.row_height * index as f32;
        Bounds::new(point(x, top), size(CARET, self.row_height))
    }

    /// The parts of the rows that some text covers. A line break in it is a little wide.
    pub fn covered(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        let mut covered = Vec::new();
        for (index, row) in self.rows.iter().enumerate() {
            let start = range.start.max(row.range.start);
            let end = range.end.min(row.range.end);
            let last_of_line = self
                .rows
                .get(index + 1)
                .is_none_or(|next| next.line != row.line);
            let breaks = last_of_line && range.end > row.range.end;
            if start > end || (start == end && !breaks) {
                continue;
            }
            let left = self.x(row, start);
            let right = self.x(row, end) + if breaks { px(4.) } else { px(0.) };
            let top = self.row_height * index as f32;
            covered.push(Bounds::new(
                point(left, top),
                size(right - left, self.row_height),
            ));
        }
        covered
    }

    fn paint(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let mut top = origin;
        for (_, line) in &self.lines {
            let painted = line.paint(top, self.row_height, TextAlign::Left, None, window, cx);
            if let Err(error) = painted {
                log::warn!("text could not be drawn: {error:#}");
            }
            top.y += self.row_height * (line.wrap_boundaries().len() + 1) as f32;
        }
    }
}

/// The text of a field, as large as it is. The field scrolls it.
pub struct Drawing(pub Entity<Field>);

pub struct Drawn {
    rows: Rc<Rows>,
    /// In place of an empty text.
    hint: Option<Rows>,
    origin: Point<Pixels>,
}

impl Element for Drawing {
    type RequestLayoutState = TextStyle;
    type PrepaintState = Drawn;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, TextStyle) {
        let text_style = window.text_style();
        let field = self.0.read(cx);
        let wraps = field.kind == Kind::Lines;
        let text = if field.text().is_empty() {
            field.hint(cx)
        } else {
            field.drawn_text()
        };
        let mut style = Style::default();
        style.min_size.width = relative(1.).into();
        style.flex_shrink = 0.;
        let drawn = text_style.clone();
        let id = window.request_measured_layout(style, move |known, space, window, _| {
            let width = known.width.or(match space.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let wrapped = width.filter(|_| wraps);
            let measured = Rows::new(text.clone(), None, &text_style, wrapped, window).size();
            size(wrapped.unwrap_or(measured.width), measured.height)
        });
        (id, drawn)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        style: &mut TextStyle,
        window: &mut Window,
        cx: &mut App,
    ) -> Drawn {
        let hint = self.0.read(cx).hint(cx);
        let faint = look(cx).field_hint;
        self.0.update(cx, |field, _| {
            let width = (field.kind == Kind::Lines).then_some(bounds.size.width);
            field.drawn_as = Some((style.clone(), width));
            let rows = field.rows(window);
            let hint = field.text().is_empty().then(|| {
                style.color = faint.into();
                Rows::new(hint, None, style, width, window)
            });
            field.origin = bounds.origin + field.scroll_to_caret(&rows, bounds.origin);
            *field.shown.borrow_mut() = Some(Shown {
                rows: rows.clone(),
                origin: field.origin,
                scale: window.scale_factor(),
                anchor: field.drawn_place(field.text.anchor()),
                caret: field.drawn_place(field.text.caret()),
            });
            Drawn {
                rows,
                hint,
                origin: field.origin,
            }
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut TextStyle,
        drawn: &mut Drawn,
        window: &mut Window,
        cx: &mut App,
    ) {
        let look = look(cx);
        let field = self.0.read(cx);
        let focus = field.focus.clone();
        let held = field.held.is_some();
        let (spot, selected) = (field.spot(), field.drawn_range(field.text.selected()));
        let lit = focus.is_focused(window) && !field.dark;
        let Drawn { rows, hint, origin } = drawn;
        for part in rows.covered(selected) {
            window.paint_quad(fill(part + *origin, look.accent.faded(0.3)));
        }
        hint.as_ref().unwrap_or(rows).paint(*origin, window, cx);
        if lit {
            window.paint_quad(fill(rows.caret(spot) + *origin, look.fg));
        }
        if held {
            // Also outside the field.
            let this = self.0.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.bubble() {
                    this.update(cx, |field, cx| field.drag(event, window, cx));
                }
            });
        }
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.0.clone()), cx);
    }
}
