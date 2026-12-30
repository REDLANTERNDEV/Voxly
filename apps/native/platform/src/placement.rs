//! Where a window can be: whether the member can still take hold of it, and where it goes
//! when they cannot.

/// In one kind of pixels, whichever both the window and the screens are in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// What has to be seen of the title bar, to drag the window by it.
const GRIP: (f32, f32) = (64., 32.);
/// Windows counts an edge that cannot be seen to a window, so one at the side of the screen
/// is a little outside.
const UNSEEN_EDGE: f32 = 8.;

impl Area {
    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    /// Whether the member can drag a window there with what these screens show.
    pub fn is_in_reach(&self, screens: &[Self]) -> bool {
        screens.iter().any(|screen| {
            let seen = self.right().min(screen.right()) - self.x.max(screen.x);
            // Scales round, by less than a pixel.
            seen >= GRIP.0
                && self.y >= screen.y - UNSEEN_EDGE - 1.
                && self.y + GRIP.1 <= screen.bottom()
        })
    }

    /// As much like it as fits this screen.
    pub fn within(&self, screen: &Self) -> Self {
        let fit = |at: f32, length: f32, start: f32, room: f32| {
            if length > room + 2. * UNSEEN_EDGE {
                return (start, room);
            }
            let last = (start + room + UNSEEN_EDGE - length).max(start - UNSEEN_EDGE);
            (at.clamp(start - UNSEEN_EDGE, last), length)
        };
        let (x, width) = fit(self.x, self.width, screen.x, screen.width);
        let (y, height) = fit(self.y, self.height, screen.y, screen.height);
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn is_sound(&self) -> bool {
        let Self {
            x,
            y,
            width,
            height,
        } = *self;
        [x, y, width, height].iter().all(|it| it.abs() < 100_000.) && width > 0. && height > 0.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f32, y: f32, width: f32, height: f32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    const SCREEN: Area = Area {
        x: 0.,
        y: 0.,
        width: 1920.,
        height: 1040.,
    };

    #[test]
    fn a_window_is_in_reach_while_its_title_bar_can_be_dragged() {
        let left = area(-1920., 0., 1920., 1040.);
        for (window, reached) in [
            (area(100., 100., 1180., 760.), true),
            // Windows' own invisible edge, on a window at the side of the screen.
            (area(-7., 0., 967., 1047.), true),
            (area(1856., 100., 1180., 760.), true),
            (area(1860., 100., 1180., 760.), false),
            (area(-1120., 100., 1180., 760.), false),
            // Its lower half is there, but nothing to drag it by.
            (area(100., -400., 1180., 760.), false),
            (area(100., 1008., 1180., 760.), true),
            (area(100., 1020., 1180., 760.), false),
            (area(-1500., 100., 1180., 760.), false),
        ] {
            assert_eq!(window.is_in_reach(&[SCREEN]), reached, "{window:?}");
        }
        // The same window, before and after the monitor on the left is unplugged.
        let window = area(-1500., 100., 1180., 760.);
        assert!(window.is_in_reach(&[SCREEN, left]));
        assert!(!window.is_in_reach(&[SCREEN]));
        assert!(!window.is_in_reach(&[]));
    }

    #[test]
    fn a_window_moves_no_further_than_it_has_to() {
        for (window, there) in [
            (area(100., 100., 1180., 760.), area(100., 100., 1180., 760.)),
            (area(-7., 0., 967., 1047.), area(-7., 0., 967., 1047.)),
            (
                area(-1500., 100., 1180., 760.),
                area(-8., 100., 1180., 760.),
            ),
            (
                area(5000., 5000., 1180., 760.),
                area(748., 288., 1180., 760.),
            ),
            // Larger than what is left of the screens.
            (area(-300., 50., 3000., 900.), area(0., 50., 1920., 900.)),
        ] {
            assert_eq!(window.within(&SCREEN), there, "{window:?}");
            assert!(there.is_in_reach(&[SCREEN]), "{there:?}");
        }
        let low = area(-2560., -200., 1280., 680.);
        assert_eq!(
            area(100., 100., 1180., 760.).within(&low),
            area(-2452., -200., 1180., 680.),
        );
    }

    #[test]
    fn nonsense_is_no_place() {
        assert!(area(-1920., -300., 920., 560.).is_sound());
        for nonsense in [
            area(f32::NAN, 0., 920., 560.),
            area(0., f32::INFINITY, 920., 560.),
            area(0., 0., 0., 560.),
            area(0., 0., 920., -1.),
            area(1e30, 0., 920., 560.),
        ] {
            assert!(!nonsense.is_sound(), "{nonsense:?}");
        }
    }
}
