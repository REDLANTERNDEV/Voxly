//! The place and size of the window, from one start of the program to the next.
//!
//! Kept on this computer alone, by monitor and from its corner. So the window comes back to
//! the same monitor wherever that is by then, or else to the first.

use std::{path::PathBuf, time::Duration};

use gpui::{App, Bounds, Context, DisplayId, Pixels, Task, Window, WindowBounds, point, px, size};
use serde_json::{Value, json};
use voxly_platform::{files, placement::Area};

/// While the window is dragged, its place changes with every step.
const REST: Duration = Duration::from_millis(500);
/// Before the member has chosen a size.
const FIRST: (f32, f32) = (1180., 760.);

#[derive(Clone, Debug, PartialEq)]
struct Place {
    monitor: Option<String>,
    /// From the corner of its monitor. A maximized window goes back there afterwards.
    area: Area,
    maximized: bool,
}

impl Place {
    fn read(saved: &Value) -> Option<Self> {
        let number = |name: &str| Some(saved.get(name)?.as_f64()? as f32);
        let area = Area {
            x: number("x")?,
            y: number("y")?,
            width: number("width")?,
            height: number("height")?,
        };
        let text = |name: &str| saved.get(name)?.as_str().map(str::to_owned);
        area.is_sound().then(|| Self {
            monitor: text("monitor"),
            area,
            maximized: saved.get("maximized") == Some(&Value::Bool(true)),
        })
    }

    fn write(&self) -> Value {
        let Area {
            x,
            y,
            width,
            height,
        } = self.area;
        json!({
            "monitor": self.monitor,
            "x": x,
            "y": y,
            "width": width,
            "height": height,
            "maximized": self.maximized,
        })
    }
}

struct Monitor {
    id: DisplayId,
    name: Option<String>,
    whole: Area,
    /// Without the taskbar.
    free: Area,
}

fn area(bounds: Bounds<Pixels>) -> Area {
    Area {
        x: bounds.origin.x.into(),
        y: bounds.origin.y.into(),
        width: bounds.size.width.into(),
        height: bounds.size.height.into(),
    }
}

/// The first is the main one.
fn monitors(cx: &App) -> Vec<Monitor> {
    let first = cx.primary_display().map(|it| it.id());
    let mut monitors: Vec<_> = cx.displays().iter().map(|it| monitor(&**it)).collect();
    monitors.sort_by_key(|it| Some(it.id) != first);
    monitors
}

fn monitor(display: &dyn gpui::PlatformDisplay) -> Monitor {
    Monitor {
        id: display.id(),
        name: display.uuid().ok().map(|name| name.to_string()),
        whole: area(display.bounds()),
        free: area(display.visible_bounds()),
    }
}

/// Where the window opens.
fn find(place: Option<&Place>, monitors: &[Monitor]) -> Option<(DisplayId, Area, bool)> {
    let known = place.and_then(|place| {
        let it = monitors.iter().find(|it| it.name == place.monitor)?;
        it.name.is_some().then_some(it)
    });
    let monitor = known.or(monitors.first())?;
    let Area {
        x,
        y,
        width,
        height,
    } = monitor.free;
    let wanted = match place {
        Some(place) => Area {
            x: monitor.whole.x + place.area.x,
            y: monitor.whole.y + place.area.y,
            ..place.area
        },
        None => Area {
            x: x + (width - FIRST.0) / 2.,
            y: y + (height - FIRST.1) / 2.,
            width: FIRST.0,
            height: FIRST.1,
        },
    };
    let maximized = place.is_some_and(|place| place.maximized);
    Some((monitor.id, wanted.within(&monitor.free), maximized))
}

/// For a new window. Whatever is wrong with the file, there is a place.
pub fn to_open(file: Option<&PathBuf>, cx: &App) -> (Option<DisplayId>, WindowBounds) {
    let saved = file.and_then(|file| std::fs::read(file).ok());
    let saved = saved.and_then(|text| serde_json::from_slice::<Value>(&text).ok());
    let place = saved.as_ref().and_then(Place::read);
    let Some((monitor, area, maximized)) = find(place.as_ref(), &monitors(cx)) else {
        let first = Bounds::centered(None, size(px(FIRST.0), px(FIRST.1)), cx);
        return (None, WindowBounds::Windowed(first));
    };
    let bounds = Bounds::new(
        point(px(area.x), px(area.y)),
        size(px(area.width), px(area.height)),
    );
    let bounds = if maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    };
    (Some(monitor), bounds)
}

/// Keeps the place of a window as the member changes it.
pub struct Remembering {
    file: Option<PathBuf>,
    /// The last one that was written.
    kept: Option<Place>,
    resting: Option<Task<()>>,
}

impl Remembering {
    pub fn new(file: Option<PathBuf>) -> Self {
        Self {
            file,
            kept: None,
            resting: None,
        }
    }

    /// `this` finds it again when the window has come to rest.
    pub fn moved<T: 'static>(
        &mut self,
        this: fn(&mut T) -> &mut Self,
        window: &mut Window,
        cx: &mut Context<T>,
    ) {
        if self.file.is_none() {
            return;
        }
        self.resting = Some(cx.spawn_in(window, async move |owner, cx| {
            cx.background_executor().timer(REST).await;
            let _ = owner.update_in(cx, |owner, window, cx| this(owner).keep(window, cx));
        }));
    }

    /// At once, before the window is hidden or gone. One that cannot be seen has no place of
    /// its own, and one that fills its monitor keeps the last.
    pub fn keep(&mut self, window: &Window, cx: &App) {
        self.resting = None;
        let (bounds, maximized) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (bounds, false),
            WindowBounds::Maximized(bounds) => (bounds, true),
            WindowBounds::Fullscreen(_) => return,
        };
        let display = window.display(cx).filter(|_| window.is_visible());
        let (Some(file), Some(display)) = (&self.file, display) else {
            return;
        };
        let monitor = monitor(&*display);
        let area = area(bounds);
        let place = Place {
            monitor: monitor.name,
            area: Area {
                x: area.x - monitor.whole.x,
                y: area.y - monitor.whole.y,
                ..area
            },
            maximized,
        };
        if !place.area.is_sound() || self.kept.as_ref() == Some(&place) {
            return;
        }
        match files::replace(file, place.write().to_string().as_bytes()) {
            Ok(()) => self.kept = Some(place),
            Err(error) => log::warn!("the place of the window could not be saved: {error}"),
        }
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

    /// The taskbar is at the bottom.
    fn screen(id: u64, name: &str, x: f32, width: f32, height: f32) -> Monitor {
        Monitor {
            id: DisplayId::new(id),
            name: Some(name.into()),
            whole: area(x, 0., width, height),
            free: area(x, 0., width, height - 48.),
        }
    }

    fn place(monitor: &str, area: Area) -> Place {
        Place {
            monitor: Some(monitor.into()),
            area,
            maximized: false,
        }
    }

    #[test]
    fn a_window_comes_back_to_its_monitor_wherever_that_is_now() {
        let there = place("left", area(200., 100., 1000., 700.));
        let both = [
            screen(1, "main", 0., 1920., 1080.),
            screen(2, "left", -1920., 1920., 1080.),
        ];
        let id = DisplayId::new(2);
        let found = find(Some(&there), &both);
        assert_eq!(found, Some((id, area(-1720., 100., 1000., 700.), false)));
        // Now it is on the other side.
        let both = [
            screen(1, "main", 0., 1920., 1080.),
            screen(2, "left", 1920., 1920., 1080.),
        ];
        let found = find(Some(&there), &both);
        assert_eq!(found, Some((id, area(2120., 100., 1000., 700.), false)));
    }

    #[test]
    fn without_its_monitor_a_window_opens_where_it_can_be_seen() {
        let main = [screen(1, "main", 0., 1366., 768.)];
        for there in [
            area(200., 100., 1000., 700.),
            area(2400., 1300., 1000., 700.),
            area(-3000., -900., 2500., 1400.),
        ] {
            let (monitor, area, _) = find(Some(&place("gone", there)), &main).unwrap();
            assert_eq!(monitor, main[0].id);
            assert!(area.is_in_reach(&[main[0].free]), "{there:?}: {area:?}");
            assert!(area.width <= 1366. && area.height <= 720.);
        }
        // The same monitor, whose scale leaves less room than there was.
        let (_, area, _) =
            find(Some(&place("main", area(600., 300., 1180., 760.))), &main).unwrap();
        assert!(area.is_in_reach(&[main[0].free]));
        assert!(area.right() <= 1374. && area.bottom() <= 728.);
    }

    #[test]
    fn a_window_without_a_place_is_in_the_middle_of_the_main_monitor() {
        let both = [
            screen(1, "main", 0., 1920., 1080.),
            screen(2, "left", -1920., 1920., 1080.),
        ];
        let middle = area(370., 136., 1180., 760.);
        assert_eq!(find(None, &both), Some((DisplayId::new(1), middle, false)));
        assert_eq!(find(None, &[]), None);
    }

    #[test]
    fn a_place_is_read_as_it_was_written_or_not_at_all() {
        let maximized = Place {
            maximized: true,
            ..place("main", area(10., 20.5, 1000., 700.))
        };
        assert_eq!(Place::read(&maximized.write()), Some(maximized));
        for damaged in [
            json!(null),
            json!([]),
            json!({ "x": 1, "y": 1, "width": 900 }),
            json!({ "x": "1", "y": 1, "width": 900, "height": 600 }),
            json!({ "x": 1, "y": 1, "width": 0, "height": 600 }),
            json!({ "x": 1e300, "y": 1, "width": 900, "height": 600 }),
        ] {
            assert_eq!(Place::read(&damaged), None, "{damaged}");
        }
    }
}
