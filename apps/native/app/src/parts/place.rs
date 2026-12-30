//! Where something that opens beside a control, or at the pointer, has room.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Point, Position, Size, Style, Window,
    canvas, point, prelude::*, px, size,
};

/// What is left free along every edge of the window.
pub const MARGIN: f32 = 8.;

/// Something on the screen that other things open beside. It is asked again at every
/// frame, so what it opened follows it.
#[derive(Clone, Default)]
pub struct Place(Rc<Cell<Bounds<Pixels>>>);

impl Place {
    pub fn at(point: Point<Pixels>) -> Self {
        Self::of(Bounds::new(point, Size::default()))
    }

    pub fn of(bounds: Bounds<Pixels>) -> Self {
        Self(Rc::new(Cell::new(bounds)))
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        self.0.get()
    }

    /// Goes into the control, which must be `relative`, and remembers where it is.
    pub fn mark(&self) -> impl IntoElement + use<> {
        let place = self.0.clone();
        canvas(move |bounds, _, _| place.set(bounds), |_, (), _, _| ())
            .absolute()
            .inset_0()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Below,
    Above,
    Right,
    Left,
}

/// For what goes to the right or the left of its place, as long as there is room.
pub const ASIDE: &[Side] = &[Side::Right, Side::Left, Side::Below, Side::Above];

/// The first of the sides with room for it, or else the one with the most. Then it slides
/// until it is inside the window. It has to be small enough for that: see `room`.
fn beside(
    anchor: Bounds<Pixels>,
    sides: &[Side],
    gap: Pixels,
    size: Size<Pixels>,
    view: Size<Pixels>,
) -> (Side, Point<Pixels>) {
    let margin = px(MARGIN);
    let spare = |side: Side| match side {
        Side::Below => view.height - margin - anchor.bottom() - gap - size.height,
        Side::Above => anchor.top() - gap - margin - size.height,
        Side::Right => view.width - margin - anchor.right() - gap - size.width,
        Side::Left => anchor.left() - gap - margin - size.width,
    };
    let mut side = sides[0];
    for other in sides {
        if spare(side) >= px(0.) {
            break;
        }
        if spare(*other) >= px(0.) || spare(*other) > spare(side) {
            side = *other;
        }
    }
    let wanted = match side {
        Side::Below => point(anchor.left(), anchor.bottom() + gap),
        Side::Above => point(anchor.left(), anchor.top() - gap - size.height),
        Side::Right => point(anchor.right() + gap, anchor.top()),
        Side::Left => point(anchor.left() - gap - size.width, anchor.top()),
    };
    let inside = |at: Pixels, size: Pixels, view: Pixels| at.min(view - margin - size).max(margin);
    let origin = point(
        inside(wanted.x, size.width, view.width),
        inside(wanted.y, size.height, view.height),
    );
    (side, origin)
}

/// The largest that something in this window can be.
pub fn room(window: &Window) -> Size<Pixels> {
    let view = window.viewport_size();
    size(
        (view.width - px(2. * MARGIN)).max(px(0.)),
        (view.height - px(2. * MARGIN)).max(px(0.)),
    )
}

/// Draws its child beside a place.
pub struct Beside {
    pub place: Place,
    pub sides: &'static [Side],
    pub gap: f32,
    /// Where it went.
    pub went: Rc<Cell<Side>>,
    /// Every part of the same layer adds where it is.
    pub covers: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    pub child: AnyElement,
}

impl Element for Beside {
    type RequestLayoutState = ();
    type PrepaintState = ();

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
    ) -> (LayoutId, ()) {
        let style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let free = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let size = self.child.layout_as_root(free, window, cx);
        let (gap, view) = (px(self.gap), window.viewport_size());
        let (side, origin) = beside(self.place.bounds(), self.sides, gap, size, view);
        self.went.set(side);
        self.covers.borrow_mut().push(Bounds::new(origin, size));
        self.child.prepaint_at(origin, window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of a box of 200 by 100, in a window of its smallest size.
    fn origin(anchor: [f32; 4], sides: &[Side], gap: f32) -> (Side, f32, f32) {
        let [x, y, wide, high] = anchor;
        let anchor = Bounds::new(point(px(x), px(y)), size(px(wide), px(high)));
        let (side, at) = beside(
            anchor,
            sides,
            px(gap),
            size(px(200.), px(100.)),
            crate::app::SMALLEST,
        );
        (side, at.x.into(), at.y.into())
    }

    #[test]
    fn it_takes_the_first_side_with_room_and_slides_inside() {
        use Side::{Above, Below, Left, Right};
        let menu = |x, y| origin([x, y, 0., 0.], &[Below, Above], 0.);
        assert_eq!(menu(300., 200.), (Below, 300., 200.));
        // Every corner, and beyond.
        assert_eq!(menu(0., 0.), (Below, 8., 8.));
        assert_eq!(menu(919., 1.), (Below, 712., 8.));
        assert_eq!(menu(1., 559.), (Above, 8., 452.));
        assert_eq!(menu(919., 559.), (Above, 712., 452.));
        assert_eq!(menu(960., 600.), (Above, 712., 452.));

        let sub = |x, y| origin([x, y, 200., 34.], &[Right, Left, Below, Above], 8.);
        assert_eq!(sub(8., 8.), (Right, 216., 8.));
        assert_eq!(sub(712., 8.), (Left, 504., 8.));
        assert_eq!(sub(8., 518.), (Right, 216., 452.));
        assert_eq!(sub(712., 518.), (Left, 504., 452.));
        // As wide as the window: neither right nor left has room.
        let wide = origin([8., 8., 904., 34.], &[Right, Left, Below, Above], 8.);
        assert_eq!(wide, (Below, 8., 50.));
        // No room anywhere: the side with the most, and over what it belongs to.
        let tall = origin([8., 60., 904., 440.], &[Below, Above], 8.);
        assert_eq!(tall, (Below, 8., 452.));
    }
}
