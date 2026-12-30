//! What lies over the page: menus, popovers and dialogs, one on top of the other.
//!
//! Every way out of them goes through here: Escape, a press outside, the page itself. A
//! layer with unsaved changes can refuse all of them. The last one to open is the first to
//! go, and the focus returns to where it was before.
//!
//! They lie over calls too, but are no part of them: they have the member's theme.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use gpui::{
    AnyElement, AnyView, App, Bounds, BoxShadow, Context, DispatchPhase, Div, ElementId, Entity,
    FocusHandle, Global, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Role, Stateful, Window,
    WindowId, canvas, div, linear_color_stop, linear_gradient, prelude::*, px,
};

use super::{
    place::{ASIDE, Beside, Place, Side, room},
    scrollbar::Scrollbar,
    scrolled::Scrolled,
};
use crate::settings::{Said, look};

/// Says whether the layer may be left now, and shows why not.
type MayLeave = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

#[derive(Clone)]
enum What {
    Menu,
    Popover(Place),
    /// In the middle, over a page that waits for it.
    Dialog(Weight),
}

/// The web has two kinds of dialog.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    /// A question, or one thing to fill in.
    Question,
    /// Something to read or work in, with a title and a close button.
    Titled,
    /// As large as the window allows, and scrolls by itself.
    Wide,
    /// Nothing else can be used, and it goes by itself.
    Blocking,
}

#[derive(Clone)]
pub struct Layer {
    key: ElementId,
    name: Said,
    what: What,
    view: AnyView,
    focus: FocusHandle,
    first: Option<FocusHandle>,
    opener: Option<FocusHandle>,
    otherwise: Option<FocusHandle>,
    may_leave: Option<MayLeave>,
    scrolled: Scrolled,
    /// Where a popover goes, the first that has room.
    sides: &'static [Side],
    /// It belongs to a button, whose next press closes it.
    toggles: bool,
    covers: Rc<RefCell<Vec<Bounds<Pixels>>>>,
}

impl Layer {
    fn new(
        key: impl Into<ElementId>,
        name: impl Into<Said>,
        what: What,
        view: AnyView,
        cx: &mut App,
    ) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            what,
            view,
            focus: cx.focus_handle(),
            first: None,
            opener: None,
            otherwise: None,
            may_leave: None,
            scrolled: Scrolled::default(),
            sides: &[Side::Below, Side::Above, Side::Right, Side::Left],
            toggles: false,
            covers: Rc::default(),
        }
    }

    /// Only `Menu::open` makes these. A menu has its own focus and its own panels.
    pub(super) fn menu(
        key: ElementId,
        view: AnyView,
        focus: FocusHandle,
        toggles: bool,
        covers: Rc<RefCell<Vec<Bounds<Pixels>>>>,
        cx: &mut App,
    ) -> Self {
        Self {
            focus,
            toggles,
            covers,
            ..Self::new(key, |_: &App| "".into(), What::Menu, view, cx)
        }
    }

    /// Hangs from what was pressed. Another press there closes it.
    pub fn popover(
        key: impl Into<ElementId>,
        name: impl Into<Said>,
        place: &Place,
        view: impl Into<AnyView>,
        cx: &mut App,
    ) -> Self {
        Self {
            toggles: true,
            ..Self::new(key, name, What::Popover(place.clone()), view.into(), cx)
        }
    }

    pub fn dialog(
        key: impl Into<ElementId>,
        name: impl Into<Said>,
        weight: Weight,
        view: impl Into<AnyView>,
        cx: &mut App,
    ) -> Self {
        Self::new(key, name, What::Dialog(weight), view.into(), cx)
    }

    /// The control that has the focus at first, instead of the whole layer.
    pub fn first(mut self, focus: &FocusHandle) -> Self {
        self.first = Some(focus.clone());
        self
    }

    /// The whole layer, for when what had the focus in it goes.
    pub fn handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// To the right or the left of its place, if there is room, and not below or above it.
    pub fn aside(mut self) -> Self {
        self.sides = ASIDE;
        self
    }

    /// Gets the focus back in place of what had it.
    pub fn back_to(mut self, focus: &FocusHandle) -> Self {
        self.opener = Some(focus.clone());
        self
    }

    /// Gets the focus back if what had it is no longer there, or goes while it has it: a
    /// member's row goes only once the server has kicked them.
    pub fn otherwise(mut self, focus: &FocusHandle) -> Self {
        self.otherwise = Some(focus.clone());
        self
    }

    /// Asked before every way out, except `close`.
    pub fn guarded(mut self, may_leave: impl Fn(&mut Window, &mut App) -> bool + 'static) -> Self {
        self.may_leave = Some(Rc::new(may_leave));
        self
    }

    pub fn open(mut self, window: &mut Window, cx: &mut App) {
        let layers = of(window, cx);
        let pressed = layers.update(cx, |layers, _| layers.pressed_away.take());
        let toggles = self.toggles && !window.last_input_was_keyboard();
        if toggles && pressed.as_ref() == Some(&self.key) || is_open(&self.key, window, cx) {
            return;
        }
        if matches!(self.what, What::Menu) {
            let open = &layers.read(cx).open;
            if let Some(menu) = open.iter().position(|it| matches!(it.what, What::Menu)) {
                close_from(menu, window, cx);
            }
        }
        self.opener = self.opener.or_else(|| window.focused(cx));
        let first = self.first.as_ref().unwrap_or(&self.focus).clone();
        layers.update(cx, |layers, cx| {
            layers.tabbed = false;
            layers.open.push(self);
            cx.notify();
        });
        window.focus(&first, cx);
        // If a press opened it, what was pressed must not take the focus after all.
        window.prevent_default();
    }
}

pub struct Layers {
    /// The page and everything over it.
    window: FocusHandle,
    open: Vec<Layer>,
    /// What the last press of the mouse closed by being outside it. The press may be on
    /// the very button that opened it, which must not open it again.
    pressed_away: Option<ElementId>,
    /// What had the focus when the last key went down.
    key_for: Option<FocusHandle>,
    /// The focus went where it is by Tab.
    tabbed: bool,
    /// What got the focus back, and what does if that goes.
    given_back: Option<(FocusHandle, FocusHandle)>,
}

#[derive(Default)]
struct Windows(HashMap<WindowId, Entity<Layers>>);

impl Global for Windows {}

fn of(window: &mut Window, cx: &mut App) -> Entity<Layers> {
    let id = window.window_handle().window_id();
    if let Some(layers) = cx.default_global::<Windows>().0.get(&id) {
        return layers.clone();
    }
    let layers = cx.new(|cx| {
        cx.on_focus_lost(window, Layers::focus_lost).detach();
        Layers {
            window: cx.focus_handle(),
            open: Vec::new(),
            pressed_away: None,
            key_for: None,
            tabbed: false,
            given_back: None,
        }
    });
    let windows = &mut cx.default_global::<Windows>().0;
    windows.insert(id, layers.clone());
    layers
}

pub fn is_open(key: &ElementId, window: &mut Window, cx: &mut App) -> bool {
    of(window, cx).read(cx).open.iter().any(|it| it.key == *key)
}

pub fn is_topmost(key: &ElementId, window: &mut Window, cx: &mut App) -> bool {
    let layers = of(window, cx).read(cx);
    layers.open.last().is_some_and(|it| it.key == *key)
}

/// Whether the focus came by Tab, and not by a press or from a layer that gave it back.
pub fn tabbed(window: &mut Window, cx: &mut App) -> bool {
    window.last_input_was_keyboard() && of(window, cx).read(cx).tabbed
}

/// The menu key, or Shift+F10 where there is none.
pub fn is_menu_key(event: &KeyDownEvent) -> bool {
    let stroke = &event.keystroke;
    stroke.key == "menu" || stroke.key == "f10" && stroke.modifiers.shift
}

/// Whether anything is open in any window.
pub fn any(cx: &mut App) -> bool {
    let windows = &cx.default_global::<Windows>().0;
    let layers: Vec<_> = windows.values().cloned().collect();
    layers.iter().any(|layers| !layers.read(cx).open.is_empty())
}

/// Closes a layer and all that lies over it, whatever they say. For whoever opened it.
pub fn close(key: &ElementId, window: &mut Window, cx: &mut App) {
    let layers = of(window, cx);
    let open = &layers.read(cx).open;
    if let Some(index) = open.iter().position(|it| it.key == *key) {
        close_from(index, window, cx);
    }
}

/// Closes a layer and leaves open what lies over it, for one that goes by itself.
pub fn close_beneath(key: &ElementId, window: &mut Window, cx: &mut App) {
    if is_topmost(key, window, cx) {
        return close(key, window, cx);
    }
    of(window, cx).update(cx, |layers, cx| {
        layers.open.retain(|it| it.key != *key);
        cx.notify();
    });
}

fn close_from(index: usize, window: &mut Window, cx: &mut App) {
    let layers = of(window, cx);
    let gone = layers.update(cx, |layers, cx| {
        cx.notify();
        layers.open.split_off(index)
    });
    let Some(lowest) = gone.into_iter().next() else {
        return;
    };
    let page = layers.read(cx).window.clone();
    let there = |focus: &FocusHandle| page.contains(focus, window);
    let back = lowest.opener.filter(there).or(lowest.otherwise.clone());
    layers.update(cx, |layers, _| {
        layers.tabbed = false;
        layers.given_back = back.clone().zip(lowest.otherwise);
    });
    match back {
        Some(back) => window.focus(&back, cx),
        None => window.blur(cx),
    }
}

/// Leaves the topmost layer, if there is one and it lets go. Says whether there was one.
pub fn leave(window: &mut Window, cx: &mut App) -> bool {
    let layers = of(window, cx);
    let open = &layers.read(cx).open;
    let (count, top) = (open.len(), open.last().cloned());
    let Some(top) = top else { return false };
    if top.may_leave.is_none_or(|may_leave| may_leave(window, cx)) {
        close_from(count - 1, window, cx);
    }
    true
}

/// Tab and Shift+Tab. They stay inside a dialog or a popover, and leave a menu.
pub fn tab(back: bool, window: &mut Window, cx: &mut App) {
    let step = if back {
        Window::focus_prev
    } else {
        Window::focus_next
    };
    let layers = of(window, cx);
    layers.update(cx, |layers, _| layers.tabbed = true);
    let top = layers.read(cx).open.last().cloned();
    let Some(top) = top else {
        return step(window, cx);
    };
    if matches!(top.what, What::Menu) {
        leave(window, cx);
        return;
    }
    // Round the whole window at most once.
    let mut first = None;
    loop {
        step(window, cx);
        let now = window.focused(cx);
        if now.is_none() || now == first {
            return window.focus(&top.focus, cx);
        }
        if now
            .as_ref()
            .is_some_and(|now| *now != top.focus && top.focus.contains(now, window))
        {
            return;
        }
        first = first.or(now);
    }
}

/// A press of the mouse, before anything else hears of it.
fn pressed(event: &MouseDownEvent, window: &mut Window, cx: &mut App) {
    let layers = of(window, cx);
    layers.update(cx, |layers, _| layers.pressed_away = None);
    while let Some(top) = layers.read(cx).open.last().cloned() {
        let covered = |part: &Bounds<Pixels>| part.contains(&event.position);
        // A dialog covers the window, and hears itself of a press beside it.
        if matches!(top.what, What::Dialog(_)) || top.covers.borrow().iter().any(covered) {
            return;
        }
        leave(window, cx);
        if is_open(&top.key, window, cx) {
            // It refused, so the press does nothing else either.
            window.prevent_default();
            return cx.stop_propagation();
        }
        layers.update(cx, |layers, _| layers.pressed_away = Some(top.key));
    }
}

/// A key, before anything else hears of it. One that is still held after it moved the focus,
/// as by opening a dialog, is not for what has the focus now.
fn key_down(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    let now = window.focused(cx);
    of(window, cx).update(cx, |layers, cx| {
        if !event.is_held {
            layers.key_for = now;
        } else if layers.key_for != now {
            cx.stop_propagation();
        }
    });
}

/// A whole window: the page, and what lies over it. Both are written in its style.
pub fn root(page: AnyElement, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let layers = of(window, cx);
    let focus = layers.read(cx).window.clone();
    div()
        .id("window")
        .size_full()
        .relative()
        .track_focus(&focus)
        .capture_key_down(key_down)
        // An element hears only of presses on itself, and a dialog covers this one.
        .child(canvas(
            |_, _, _| (),
            |_, (), window, _| {
                window.on_mouse_event(|event, phase: DispatchPhase, window, cx| {
                    if phase.capture() {
                        pressed(event, window, cx);
                    }
                });
            },
        ))
        .child(
            div()
                .size_full()
                .child(page)
                // A press on nothing leaves the focus where it is.
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_mouse_down(MouseButton::Right, |_, window, _| window.prevent_default()),
        )
        .child(layers)
}

impl Layers {
    fn focus_lost(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = window.focused(cx);
        if let Some((back, otherwise)) = self.given_back.take()
            && now == Some(back)
        {
            // The frame without it has only just been drawn.
            window.defer(cx, move |window, cx| window.focus(&otherwise, cx));
        }
    }
}

impl Render for Layers {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layers = self.open.iter().enumerate().map(|(index, layer)| {
            let top = index + 1 == self.open.len();
            match &layer.what {
                What::Menu => layer.view.clone().into_any_element(),
                What::Popover(place) => popover(layer, place, window, cx),
                What::Dialog(weight) => dialog(layer, *weight, top, window, cx),
            }
        });
        div()
            .absolute()
            .inset_0()
            .children(layers.collect::<Vec<_>>())
    }
}

/// The surface of a menu or a popover.
pub(super) fn surface(cx: &App) -> Div {
    let look = look(cx);
    div()
        .bg(look.surface)
        .text_color(look.fg)
        .border_1()
        .border_color(look.border)
        .rounded(px(12.))
        .shadow(vec![BoxShadow::from(look.menu_shadow)])
        .occlude()
}

/// Puts the layer's view in its panel, which is as high as that or as there is room for.
fn scrolls(panel: Stateful<Div>, layer: &Layer, padding: f32, cx: &App) -> Stateful<Div> {
    let scrolled = layer.scrolled.clone();
    let handle = scrolled.handle.clone();
    panel
        .relative()
        .flex()
        .flex_col()
        .on_key_down({
            let scrolled = scrolled.clone();
            move |event, window, cx| scrolled.key(event, window, cx)
        })
        .child(
            div()
                .id("scrolled")
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&handle)
                .p(px(padding))
                .child(layer.view.clone())
                .child(scrolled.follow()),
        )
        .child(Scrollbar::new(look(cx), "scrollbar", &handle))
}

fn popover(layer: &Layer, place: &Place, window: &Window, cx: &App) -> AnyElement {
    layer.covers.borrow_mut().clear();
    let room = room(window);
    let child = surface(cx)
        .id(layer.key.clone())
        .role(Role::Dialog)
        .aria_label(layer.name.now(cx))
        .track_focus(&layer.focus)
        .debug_selector(|| "popover".into())
        .max_w(room.width)
        .max_h(room.height)
        .map(|panel| scrolls(panel, layer, 0., cx))
        .into_any_element();
    Beside {
        place: place.clone(),
        sides: layer.sides,
        gap: 8.,
        went: Rc::new(Cell::default()),
        covers: layer.covers.clone(),
        child,
    }
    .into_any_element()
}

fn dialog(layer: &Layer, weight: Weight, top: bool, window: &Window, cx: &App) -> AnyElement {
    let look = look(cx);
    let (behind, border, radius, shadow, width, height) = match weight {
        Weight::Question => (
            look.confirm_backdrop,
            look.border,
            10.,
            look.shadow,
            420.,
            f32::MAX,
        ),
        Weight::Titled => (
            look.dialog_backdrop,
            look.border_soft,
            12.,
            look.dialog_shadow,
            460.,
            650.,
        ),
        Weight::Wide => (
            look.profile_backdrop,
            look.border,
            12.,
            look.profile_shadow,
            960.,
            720.,
        ),
        Weight::Blocking => (
            look.reconnect_backdrop,
            look.border,
            12.,
            look.shadow,
            360.,
            f32::MAX,
        ),
    };
    let padding = if weight == Weight::Blocking { 26. } else { 20. };
    let view = window.viewport_size();
    div()
        .absolute()
        .inset_0()
        .occlude()
        .bg(behind)
        .p(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            let layers = of(window, cx);
            // The press was for a menu over the dialog, which it closed.
            if layers.read(cx).pressed_away.is_none() {
                leave(window, cx);
            }
        })
        .child(
            div()
                .id(layer.key.clone())
                .role(Role::Dialog)
                .aria_label(layer.name.now(cx))
                // Everything below it is out of reach until it is answered.
                .a11y_synthetic_children(move |builder| {
                    if top {
                        builder.parent_node().set_modal();
                    }
                })
                .track_focus(&layer.focus)
                .debug_selector(|| "dialog".into())
                .on_any_mouse_down(|_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .w(px(width))
                .max_w_full()
                .max_h((view.height - px(32.)).min(px(height)))
                .map(|panel| match weight {
                    Weight::Wide => panel
                        .h(px(height))
                        .flex()
                        .flex_col()
                        .child(layer.view.clone()),
                    _ => scrolls(panel, layer, padding, cx),
                })
                .map(|panel| match weight {
                    Weight::Blocking => panel.bg(linear_gradient(
                        155.,
                        linear_color_stop(look.surface_warm, 0.),
                        linear_color_stop(look.surface, 1.),
                    )),
                    _ => panel.bg(look.surface),
                })
                .text_color(look.fg)
                .border_1()
                .border_color(border)
                .rounded(px(radius))
                .shadow(vec![BoxShadow::from(shadow)]),
        )
        .into_any_element()
}

// GPUI records what these look at only in builds with debug assertions.
#[cfg(all(test, debug_assertions))]
mod tests;
