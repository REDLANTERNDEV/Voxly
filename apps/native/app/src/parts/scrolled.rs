//! What is higher than there is room for: it scrolls by the wheel, by the keys that scroll a
//! page, and so far that what gets the focus is seen.

use std::{cell::RefCell, rc::Rc};

use gpui::{
    App, FocusHandle, IntoElement, KeyDownEvent, Pixels, ScrollHandle, Window, canvas, point,
    prelude::*, px,
};

/// Left free beside what has the focus, for its mark.
const AROUND: Pixels = px(8.);

/// One press of an arrow key.
const LINE: Pixels = px(40.);

#[derive(Clone, Default)]
pub struct Scrolled {
    pub handle: ScrollHandle,
    /// Only a change of focus scrolls. After that the member is free to look elsewhere.
    shown: Rc<RefCell<Option<FocusHandle>>>,
}

impl Scrolled {
    /// The last child of what scrolls. `focus_mark` tells it where the focus is.
    pub fn follow(&self) -> impl IntoElement + use<> {
        let Self { handle, shown } = self.clone();
        canvas(
            move |_, window, cx| {
                let Some(mark) = window.take_autoscroll() else {
                    return;
                };
                let now = window.focused(cx);
                if std::mem::replace(&mut *shown.borrow_mut(), now.clone()) == now {
                    return;
                }
                let (view, offset) = (handle.bounds(), handle.offset());
                let above = view.top() + AROUND - mark.top();
                let below = mark.bottom() + AROUND - view.bottom();
                let by = if above > px(0.) {
                    above
                } else if below > px(0.) {
                    -below
                } else {
                    return;
                };
                let y = (offset.y + by).clamp(-handle.max_offset().y, px(0.));
                handle.set_offset(point(offset.x, y));
                // This frame is already placed.
                window.defer(cx, |window, _| window.refresh());
            },
            |_, (), _, _| (),
        )
        .absolute()
        .size_0()
    }

    /// For the keys that nothing inside has taken.
    pub fn key(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let page = self.handle.bounds().size.height - LINE;
        let (offset, most) = (self.handle.offset(), self.handle.max_offset().y);
        let y = match event.keystroke.key.as_str() {
            _ if event.keystroke.modifiers.modified() => return,
            "up" => offset.y + LINE,
            "down" => offset.y - LINE,
            "pageup" => offset.y + page,
            "pagedown" => offset.y - page,
            "home" => px(0.),
            "end" => -most,
            _ => return,
        };
        self.handle
            .set_offset(point(offset.x, y.clamp(-most, px(0.))));
        window.refresh();
        cx.stop_propagation();
    }
}
