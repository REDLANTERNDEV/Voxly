//! A list of things to do, opened by the other mouse button, the menu key or a button.
//!
//! Its rows are asked for again at every frame, so they say what is true now. Which row is
//! chosen is remembered by its name, so news neither closes the menu nor moves the choice.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gpui::{
    AnyElement, App, Bounds, Context, ElementId, FocusHandle, FontWeight, KeyDownEvent,
    MouseMoveEvent, Pixels, Point, Role, ScrollHandle, SharedString, Size, Task, Toggled, Window,
    div, prelude::*, px,
};

use super::{
    layers::{self, Layer, surface},
    people::{Presence, presence_mark},
    place::{ASIDE, Beside, Place, Side, room},
    slider,
    switches::tick,
    tip::Tip,
};
use crate::{
    Dismiss,
    look::{Colour, Icon},
    settings::{Said, look},
};

type Act = Rc<dyn Fn(&mut Window, &mut App)>;
type Turn = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type Items = Rc<dyn Fn(&App) -> Vec<Item>>;

#[derive(Clone)]
pub enum Item {
    Row(Row),
    /// Drawn only between two rows, because groups come and go.
    Separator,
}

#[derive(Clone)]
enum What {
    Do(Act),
    /// The menu stays open, for the next one.
    Check {
        on: bool,
        turn: Turn,
    },
    More(Vec<Item>),
    /// Moved to the left and the right. The menu stays open.
    Level {
        value: u32,
        most: u32,
        change: slider::Change,
    },
}

#[derive(Clone, PartialEq, Eq)]
enum Can {
    Yes,
    No,
    /// And why.
    Locked(SharedString),
}

#[derive(Clone)]
pub struct Row {
    /// Its own among the rows beside it, and the same in every frame.
    id: SharedString,
    label: SharedString,
    detail: Option<SharedString>,
    icon: Option<Icon>,
    /// A dot before the label. Without a colour it is hollow.
    dot: Option<Option<Colour>>,
    /// The mark that Status would give, in the same place.
    presence: Option<Presence>,
    /// Whether it is the one of several that is so now.
    picked: Option<bool>,
    danger: bool,
    can: Can,
    what: What,
}

impl Row {
    fn new(id: impl Into<SharedString>, label: impl Into<SharedString>, what: What) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: None,
            icon: None,
            dot: None,
            presence: None,
            picked: None,
            danger: false,
            can: Can::Yes,
            what,
        }
    }

    /// Closes the menu, and then does it.
    pub fn act(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        act: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self::new(id, label, What::Do(Rc::new(act)))
    }

    pub fn check(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        on: bool,
        turn: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        let turn = Rc::new(turn);
        Self::new(id, label, What::Check { on, turn })
    }

    /// Opens another menu beside it.
    pub fn more(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        items: Vec<Item>,
    ) -> Self {
        Self::new(id, label, What::More(items))
    }

    /// A level in percent, moved where it is.
    pub fn level(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        (value, most): (u32, u32),
        change: impl Fn(u32, &mut Window, &mut App) + 'static,
    ) -> Self {
        let (value, change) = (value.min(most), Rc::new(change));
        let what = What::Level {
            value,
            most,
            change,
        };
        Self::new(id, label, what)
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn dot(mut self, colour: Option<Colour>) -> Self {
        self.dot = Some(colour);
        self
    }

    pub fn presence(mut self, presence: Presence) -> Self {
        self.presence = Some(presence);
        self
    }

    pub fn picked(mut self, picked: bool) -> Self {
        self.picked = Some(picked);
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// There is nothing to do it to.
    pub fn disabled(mut self, disabled: bool) -> Self {
        if disabled {
            self.can = Can::No;
        }
        self
    }

    /// The member may not do it, and is told why.
    pub fn locked(mut self, why: Option<impl Into<SharedString>>) -> Self {
        if let Some(why) = why {
            self.can = Can::Locked(why.into());
        }
        self
    }
}

impl From<Row> for Item {
    fn from(row: Row) -> Self {
        Self::Row(row)
    }
}

/// One list of rows: the menu itself, or one opened from a row.
#[derive(Default)]
struct Level {
    /// The chosen row, and where in the list it was.
    chosen: Option<(SharedString, usize)>,
    scroll: ScrollHandle,
    /// Where the chosen row is, for what opens beside it.
    place: Place,
    went: Rc<Cell<Side>>,
}

/// How a menu lies at its place.
#[derive(Clone, Copy, PartialEq)]
enum Lies {
    Below,
    /// And as wide, as a list of choices is.
    Fitted,
    /// To its side, as a list does from a row.
    Aside,
}

pub struct Menu {
    key: ElementId,
    name: Said,
    place: Place,
    lies: Lies,
    items: Items,
    levels: Vec<Level>,
    focus: FocusHandle,
    covers: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    /// Where the pointer was last on the row that opened a list, and what it chooses if it
    /// stops on its way there.
    left_at: Point<Pixels>,
    stops: Option<Task<()>>,
}

/// How long the pointer may rest on its way to a list.
const REST: Duration = Duration::from_millis(300);

/// Whether the pointer goes towards a list, and not to a row beside it.
fn heads_for(list: Bounds<Pixels>, from: Point<Pixels>, now: Point<Pixels>) -> bool {
    let edge = if list.left() >= from.x {
        list.left()
    } else {
        list.right()
    };
    let along = f32::from(now.x - from.x) / f32::from(edge - from.x);
    if along <= 0. || !along.is_finite() {
        return false;
    }
    let there = from.y + (now.y - from.y) * (1. / along);
    (list.top()..=list.bottom()).contains(&there)
}

enum To {
    Next,
    Previous,
    First,
    Last,
}

/// Without a separator at an end or after another.
fn tidy(items: Vec<Item>) -> Vec<Item> {
    let mut tidied: Vec<Item> = Vec::new();
    for item in items {
        let after_row = matches!(tidied.last(), Some(Item::Row(_)));
        if after_row || matches!(item, Item::Row(_)) {
            tidied.push(item);
        }
    }
    if matches!(tidied.last(), Some(Item::Separator)) {
        tidied.pop();
    }
    tidied
}

fn row_of<'a>(items: &'a [Item], id: &SharedString) -> Option<(usize, &'a Row)> {
    let mut rows = items.iter().enumerate();
    rows.find_map(|(index, item)| match item {
        Item::Row(row) if row.id == *id => Some((index, row)),
        _ => None,
    })
}

impl Menu {
    /// `place` is where the pointer is, or what the menu belongs to.
    pub fn open(
        key: impl Into<ElementId>,
        name: impl Into<Said>,
        place: Place,
        items: impl Fn(&App) -> Vec<Item> + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let at = (place, Lies::Below);
        Self::open_at(key.into(), name.into(), at, items, window, cx);
    }

    /// From a row, to its side.
    pub fn open_aside(
        key: impl Into<ElementId>,
        name: impl Into<Said>,
        place: Place,
        items: impl Fn(&App) -> Vec<Item> + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let at = (place, Lies::Aside);
        Self::open_at(key.into(), name.into(), at, items, window, cx);
    }

    /// The choices of a control, below it and as wide.
    pub fn open_choices(
        key: impl Into<ElementId>,
        name: impl Into<Said>,
        place: Place,
        items: impl Fn(&App) -> Vec<Item> + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let at = (place, Lies::Fitted);
        Self::open_at(key.into(), name.into(), at, items, window, cx);
    }

    fn open_at(
        key: ElementId,
        name: Said,
        (place, lies): (Place, Lies),
        items: impl Fn(&App) -> Vec<Item> + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = cx.focus_handle();
        let covers = Rc::<RefCell<Vec<_>>>::default();
        // At the pointer it only ever opens. Beside a button, the button closes it too.
        let toggles = place.bounds().size != Size::default();
        let menu = cx.new(|cx| {
            let mut menu = Self {
                key: key.clone(),
                name,
                place,
                lies,
                items: Rc::new(items),
                levels: vec![Level::default()],
                focus: focus.clone(),
                covers: covers.clone(),
                left_at: Point::default(),
                stops: None,
            };
            if window.last_input_was_keyboard() {
                menu.go(0, To::First, cx);
            }
            menu
        });
        Layer::menu(key, menu.into(), focus, toggles, covers, cx).open(window, cx);
    }

    /// The lists that are open, as they are now. A choice that has gone passes to the row
    /// that took its place.
    fn lists(&mut self, cx: &App) -> Vec<Vec<Item>> {
        let mut lists = vec![tidy((self.items)(cx))];
        for depth in 0..self.levels.len() {
            let (level, items) = (&mut self.levels[depth], &lists[depth]);
            let mut same = true;
            if let Some((id, index)) = &mut level.chosen {
                same = row_of(items, id).is_some();
                if !same {
                    let near = items[..items.len().min(*index + 1)].iter().rev();
                    let near = near.chain(items).find_map(|item| match item {
                        Item::Row(row) => Some(row.id.clone()),
                        Item::Separator => None,
                    });
                    match near {
                        Some(near) => *id = near,
                        None => level.chosen = None,
                    }
                }
            }
            let chosen = level.chosen.as_mut().and_then(|(id, index)| {
                let (now, row) = row_of(items, id)?;
                *index = now;
                Some(row)
            });
            let more = match chosen.map(|row| &row.what) {
                Some(What::More(items)) if same => Some(tidy(items.clone())),
                _ => None,
            };
            match more {
                Some(more) if depth + 1 < self.levels.len() => lists.push(more),
                _ => {
                    self.levels.truncate(depth + 1);
                    break;
                }
            }
        }
        lists
    }

    /// The list that the keys are for: the last one with a choice.
    fn depth(&self) -> usize {
        let chosen = self.levels.iter().rposition(|level| level.chosen.is_some());
        chosen.unwrap_or(0)
    }

    fn choose(&mut self, depth: usize, id: &SharedString, index: usize) {
        self.stops = None;
        // The list can have gone since it was drawn.
        if depth >= self.levels.len() {
            return;
        }
        self.levels.truncate(depth + 1);
        self.levels[depth].chosen = Some((id.clone(), index));
    }

    /// The ends meet. Without a choice yet, it comes in from the end it goes away from.
    fn go(&mut self, depth: usize, to: To, cx: &App) {
        let lists = self.lists(cx);
        let Some(items) = lists.get(depth) else {
            return;
        };
        let rows: Vec<_> = items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| match item {
                // One that does nothing is passed over. A locked one says why.
                Item::Row(row) if row.can != Can::No => Some((index, row.id.clone())),
                _ => None,
            })
            .collect();
        let now = self.levels[depth].chosen.as_ref();
        let now = now.and_then(|(id, _)| rows.iter().position(|(_, row)| row == id));
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let next = match (to, now) {
            (To::Next, Some(now)) if now < last => now + 1,
            (To::Previous, Some(now)) if now > 0 => now - 1,
            (To::Next | To::First, _) => 0,
            (To::Previous | To::Last, _) => last,
        };
        let (index, id) = &rows[next];
        self.choose(depth, id, *index);
        self.levels[depth].scroll.scroll_to_item(*index);
    }

    /// The menu beside the chosen row, with its first row chosen for the keyboard.
    fn go_in(&mut self, depth: usize, keyboard: bool, cx: &App) {
        if self.levels.len() == depth + 1 {
            self.levels.push(Level::default());
        }
        if keyboard {
            self.go(depth + 1, To::First, cx);
        }
    }

    /// The pointer moved on a row.
    fn point_at(
        &mut self,
        depth: usize,
        id: &SharedString,
        index: usize,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(level) = self.levels.get(depth) else {
            return;
        };
        let open = self.levels.len() > depth + 1;
        if level
            .chosen
            .as_ref()
            .is_some_and(|(chosen, _)| chosen == id)
        {
            self.stops = None;
            self.left_at = at;
            return;
        }
        let list = self.covers.borrow().get(depth + 1).copied();
        if open && list.is_some_and(|list| heads_for(list, self.left_at, at)) {
            let id = id.clone();
            self.stops = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(REST).await;
                let _ = this.update(cx, |this, cx| this.point_to(depth, &id, index, cx));
            }));
            return;
        }
        self.left_at = at;
        self.point_to(depth, id, index, cx);
    }

    /// Chooses a row, and opens what it opens.
    fn point_to(&mut self, depth: usize, id: &SharedString, index: usize, cx: &mut Context<Self>) {
        self.choose(depth, id, index);
        let lists = self.lists(cx);
        let row = lists.get(depth).and_then(|items| row_of(items, id));
        if row.is_some_and(|(_, row)| row.can == Can::Yes && matches!(row.what, What::More(_))) {
            self.go_in(depth, false, cx);
        }
        cx.notify();
    }

    /// Does what a row is for.
    fn press(&mut self, depth: usize, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let lists = self.lists(cx);
        let level = self.levels.get(depth);
        let Some((id, _)) = level.and_then(|level| level.chosen.as_ref()) else {
            return;
        };
        let Some((_, row)) = row_of(&lists[depth], id) else {
            return;
        };
        if row.can != Can::Yes {
            return;
        }
        match row.what.clone() {
            What::More(_) => self.go_in(depth, keyboard, cx),
            What::Check { on, turn } => window.defer(cx, move |window, cx| turn(!on, window, cx)),
            What::Level { .. } => {}
            What::Do(act) => {
                let key = self.key.clone();
                // The menu is still busy with the press.
                window.defer(cx, move |window, cx| {
                    layers::close(&key, window, cx);
                    act(window, cx);
                });
            }
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let depth = self.depth();
        let step = self.stepped(depth, &event.keystroke.key, cx);
        if let Some((next, change)) = step {
            // The menu is still busy with the key.
            window.defer(cx, move |window, cx| change(next, window, cx));
            cx.stop_propagation();
            return cx.notify();
        }
        match event.keystroke.key.as_str() {
            "down" => self.go(depth, To::Next, cx),
            "up" => self.go(depth, To::Previous, cx),
            "home" => self.go(depth, To::First, cx),
            "end" => self.go(depth, To::Last, cx),
            "right" => {
                let lists = self.lists(cx);
                let chosen = self.levels[depth].chosen.as_ref();
                let row = chosen.and_then(|(id, _)| row_of(&lists[depth], id));
                if let Some((_, row)) = row
                    && matches!(row.what, What::More(_))
                {
                    self.press(depth, true, window, cx);
                }
            }
            "left" if self.levels.len() > 1 => self.levels.truncate(self.levels.len() - 1),
            "enter" | "space" if !event.is_held => self.press(depth, true, window, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// What a key makes of the chosen level. Up and down go to another row.
    fn stepped(&mut self, depth: usize, key: &str, cx: &App) -> Option<(u32, slider::Change)> {
        if !matches!(key, "left" | "right" | "pageup" | "pagedown") {
            return None;
        }
        let lists = self.lists(cx);
        let (id, _) = self.levels.get(depth)?.chosen.as_ref()?;
        let (_, row) = row_of(lists.get(depth)?, id)?;
        let What::Level {
            value,
            most,
            change,
        } = &row.what
        else {
            return None;
        };
        if row.can != Can::Yes {
            return None;
        }
        let next = slider::stepped(key, *value, *most)?;
        Some((next, change.clone()))
    }

    /// Escape closes the last list first.
    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, cx: &mut Context<Self>) {
        if self.levels.len() > 1 {
            self.levels.pop();
            cx.notify();
        } else {
            cx.propagate();
        }
    }

    fn draw_row(
        &self,
        depth: usize,
        index: usize,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = look(cx);
        let level = &self.levels[depth];
        let chosen = level.chosen.as_ref().is_some_and(|(id, _)| *id == row.id);
        let focused = chosen && depth == self.depth();
        let marked = focused && window.last_input_was_keyboard();
        let locked = matches!(row.can, Can::Locked(_));
        let faint = |colour: Colour| {
            if row.can == Can::No {
                colour.over(look.surface, 0.45)
            } else {
                colour
            }
        };
        let text = faint(match (locked, row.danger) {
            (true, _) => look.muted,
            (_, true) => look.danger,
            _ => look.fg,
        });
        let icon = match row.danger {
            true => text,
            false if chosen && row.can == Can::Yes => look.fg,
            false => faint(look.muted),
        };
        let fill = if row.danger {
            look.danger_soft
        } else {
            look.surface_2
        };
        let open = depth + 1 < self.levels.len() && chosen;
        let why = match &row.can {
            Can::Locked(why) => Some(why.clone()),
            _ => row.detail.clone(),
        };
        let disabled = row.can != Can::Yes;
        let checks = matches!(row.what, What::Check { .. });
        let is_level = matches!(row.what, What::Level { .. });
        let level_of = match &row.what {
            What::Level {
                value,
                most,
                change,
            } => {
                let (range, change) = ((*value, *most), (!disabled).then(|| change.clone()));
                let id = ElementId::from(row.id.clone());
                let track = slider::track(look, &id, range, change.clone(), window, cx);
                let body = div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(11.))
                            .line_height(px(16.5))
                            .children(row.icon.map(|glyph| glyph.draw(15., text)))
                            .child(div().min_w_0().truncate().child(row.label.clone()))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .flex_none()
                                    .font_weight(FontWeight::BOLD)
                                    .child(slider::Unit::Percent.shown(*value)),
                            ),
                    )
                    .child(track);
                Some((range, change, body))
            }
            _ => None,
        };
        let (speaks, body) = match level_of {
            Some((range, change, body)) => (Some((range, change)), Some(body)),
            None => (None, None),
        };
        let id = row.id.clone();
        div()
            .id(SharedString::from(format!("{depth}-{}", row.id)))
            .debug_selector(|| format!("row-{}", row.id))
            .role(match row.what {
                What::Check { .. } => Role::MenuItemCheckBox,
                What::Do(_) if row.picked.is_some() => Role::MenuItemRadio,
                What::Level { .. } => Role::Slider,
                _ => Role::MenuItem,
            })
            .aria_label(row.label.clone())
            .when_some(why, |it, why| it.aria_description(why))
            .a11y_synthetic_children(move |builder| {
                if disabled {
                    builder.parent_node().set_disabled();
                }
            })
            .when(focused, |it| it.aria_active_descendant())
            .relative()
            .flex_none()
            // The web's rows with a box are a little higher.
            .min_h(px(if checks { 35. } else { 34. }))
            .px(px(8.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(6.))
            .text_size(px(14.))
            .line_height(px(21.))
            .text_color(text)
            .when(!disabled && !is_level, |it| it.cursor_pointer())
            .when(
                chosen && !disabled && !is_level || row.picked == Some(true),
                |it| it.bg(fill),
            )
            .when_some(row.picked, |it, picked| {
                it.aria_toggled(Toggled::from(picked))
            })
            .when(chosen, |it| it.child(level.place.mark()))
            .when(marked, |it| {
                it.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(6.))
                        .border_2()
                        .border_color(look.accent)
                        .debug_selector(|| "focus".into()),
                )
            })
            // Only when it moves: a list that scrolls under it does not change the choice.
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                this.point_at(depth, &id, index, event.position, cx);
            }))
            .when(!disabled, |it| {
                let id = row.id.clone();
                it.on_click(cx.listener(move |this, _, window, cx| {
                    // It can have been covered until now, without any movement.
                    if this.levels.len() == depth + 1 {
                        this.choose(depth, &id, index);
                    }
                    this.press(depth, false, window, cx);
                }))
            })
            .map(|it| match &row.what {
                What::Check { on, .. } => {
                    let box_ = div()
                        .flex_none()
                        .size(px(16.))
                        .rounded(px(4.))
                        .border(px(1.5))
                        .border_color(if *on { look.accent } else { look.muted })
                        .when(*on, |it| {
                            it.bg(look.accent).child(tick(look.accent_on, 0.8))
                        })
                        .when(locked, |it| it.opacity(0.6));
                    it.aria_toggled(Toggled::from(*on)).child(box_)
                }
                What::More(_) => it.aria_expanded(open),
                What::Do(_) | What::Level { .. } => it,
            })
            .when_some(speaks, |it, (range, change)| {
                slider::spoken(it, range, slider::Unit::Percent, change)
            })
            .when_some(row.dot, |it, colour| {
                let dot = div().flex_none().size(px(10.)).rounded_full();
                it.child(match colour {
                    Some(colour) => dot.bg(colour),
                    None => dot.border(px(1.5)).border_color(look.role_dot_plain),
                })
            })
            .children(
                row.presence
                    .map(|presence| presence_mark(look, presence, 11., 0., look.surface)),
            )
            .child(body.unwrap_or_else(|| {
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(row.label.clone()))
                    .when_some(row.detail.clone(), |it, detail| {
                        it.child(
                            div()
                                .text_size(px(11.))
                                .mt(px(1.))
                                .line_height(px(16.5))
                                .text_color(look.muted)
                                .child(detail),
                        )
                    })
            }))
            .when_some(row.icon.filter(|_| !is_level), |it, glyph| {
                it.child(glyph.draw(17., icon))
            })
            .when(matches!(row.what, What::More(_)), |it| {
                let left = open && self.levels[depth + 1].went.get() == Side::Left;
                let caret = if left { "‹" } else { "›" };
                it.child(div().text_size(px(15.)).text_color(look.muted).child(caret))
            })
            .into_any_element()
    }

    /// One list, beside the pointer or the row that opened it.
    fn draw_list(
        &self,
        depth: usize,
        items: &[Item],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Beside {
        let look = look(cx);
        let room = room(window);
        let rich = items
            .iter()
            .any(|item| matches!(item, Item::Row(row) if !matches!(row.what, What::Do(_))));
        let width = match (depth, rich) {
            (0, _) if self.lies == Lies::Fitted => {
                f32::from(self.place.bounds().size.width).max(220.)
            }
            (0, _) if self.lies == Lies::Below => 220.,
            (_, true) => 248.,
            (_, false) => 180.,
        };
        let height = if depth == 0 {
            room.height
        } else {
            room.height.min(px(260.))
        };
        let rows: Vec<_> = items
            .iter()
            .enumerate()
            .map(|(index, item)| match item {
                Item::Row(row) => self.draw_row(depth, index, row, window, cx),
                Item::Separator => div()
                    .flex_none()
                    .h(px(1.))
                    .mx(px(2.))
                    .my(px(4.))
                    .bg(look.border_soft)
                    .into_any_element(),
            })
            .collect();
        let level = &self.levels[depth];
        let panel = surface(cx)
            .id(("list", depth))
            .debug_selector(move || format!("menu-{depth}"))
            .w(px(width).min(room.width))
            .max_h(height)
            .overflow_y_scroll()
            .track_scroll(&level.scroll)
            .p(px(6.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(rows);
        let (place, gap, sides): (_, _, &[Side]) = match depth.checked_sub(1) {
            None if self.lies == Lies::Aside => (&self.place, 8., ASIDE),
            None => (&self.place, 0., &[Side::Below, Side::Above]),
            Some(parent) => {
                let parent = &self.levels[parent];
                // On from where the last one went, and not back over it.
                let sides: &[Side] = if parent.went.get() == Side::Left {
                    &[Side::Left, Side::Right, Side::Below, Side::Above]
                } else {
                    ASIDE
                };
                (&parent.place, 8., sides)
            }
        };
        Beside {
            place: place.clone(),
            sides,
            gap,
            went: level.went.clone(),
            covers: self.covers.clone(),
            child: panel.into_any_element(),
        }
    }

    /// Why the chosen row is locked, beside it.
    fn draw_why(&self, lists: &[Vec<Item>], cx: &App) -> Option<Beside> {
        let depth = self.depth();
        let level = &self.levels[depth];
        let (_, row) = row_of(&lists[depth], &level.chosen.as_ref()?.0)?;
        let Can::Locked(why) = &row.can else {
            return None;
        };
        let tip = div()
            .debug_selector(|| "why".into())
            .child(Tip::draw(look(cx), why.clone(), cx));
        Some(Beside {
            place: level.place.clone(),
            sides: ASIDE,
            gap: 14.,
            went: Rc::default(),
            covers: self.covers.clone(),
            child: tip.into_any_element(),
        })
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lists = self.lists(cx);
        self.covers.borrow_mut().clear();
        if lists[0].is_empty() {
            // What it was about has gone.
            let key = self.key.clone();
            window.defer(cx, move |window, cx| layers::close(&key, window, cx));
        }
        let panels: Vec<_> = lists
            .iter()
            .enumerate()
            .filter(|(_, items)| !items.is_empty())
            .map(|(depth, items)| self.draw_list(depth, items, window, cx))
            .collect();
        let why = self.draw_why(&lists, cx);
        div()
            .id(self.key.clone())
            .role(Role::Menu)
            .aria_label(self.name.now(cx))
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::dismiss))
            .on_key_down(cx.listener(Self::key))
            .children(panels)
            .children(why)
    }
}
