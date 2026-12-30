//! What is around the window: the icon beside the clock, hiding, and the end of the program.

use std::cell::RefCell;

use gpui::{App, Window};
use voxly_platform::{
    instance::Message,
    tray::{Choice, Labels, Tray},
    window::Handle,
};

/// What reaches the program from outside its window.
pub enum Arrival {
    Show,
    Home,
    Update,
    Quit,
    /// Not read yet.
    Link(String),
}

impl From<Choice> for Arrival {
    fn from(choice: Choice) -> Self {
        match choice {
            Choice::Show => Self::Show,
            Choice::Home => Self::Home,
            Choice::Update => Self::Update,
            Choice::Quit => Self::Quit,
        }
    }
}

impl From<Message> for Arrival {
    fn from(message: Message) -> Self {
        match message {
            Message::Show => Self::Show,
            Message::Link(link) => Self::Link(link),
        }
    }
}

pub trait Desk {
    /// Whether the member finds a hidden window again.
    fn keeps_hidden(&self) -> bool;
    fn label(&self, labels: Labels);
    fn hide(&self, window: &mut Window, cx: &mut App);
    /// In front of the others, wherever it was.
    fn show(&self, window: &mut Window, cx: &mut App);
    /// The monitors have changed.
    fn bring_into_reach(&self, window: &mut Window, cx: &mut App);
    fn quit(&self, cx: &mut App);
    /// The program ends, one way or another.
    fn end(&self);
}

pub struct Computer {
    tray: RefCell<Option<Tray>>,
}

impl Computer {
    pub fn new(tray: Option<Tray>) -> Self {
        Self {
            tray: RefCell::new(tray),
        }
    }
}

impl Desk for Computer {
    fn keeps_hidden(&self) -> bool {
        self.tray.borrow().as_ref().is_some_and(Tray::is_shown)
    }

    fn label(&self, labels: Labels) {
        if let Some(tray) = &*self.tray.borrow() {
            tray.relabel(labels);
        }
    }

    // Windows calls back into the window during these, so they wait until it is not busy.
    fn hide(&self, window: &mut Window, cx: &mut App) {
        match Handle::of(window) {
            Some(handle) => cx.spawn(async move |_| handle.hide()).detach(),
            None => cx.hide(),
        }
    }

    fn show(&self, window: &mut Window, cx: &mut App) {
        cx.activate(true);
        let (handle, this) = (Handle::of(window), window.window_handle());
        cx.spawn(async move |cx| {
            if let Some(handle) = handle {
                handle.show();
            }
            let _ = this.update(cx, |_, window, _| window.activate_window());
        })
        .detach();
    }

    fn bring_into_reach(&self, window: &mut Window, cx: &mut App) {
        if let Some(handle) = Handle::of(window) {
            cx.spawn(async move |_| handle.bring_into_reach()).detach();
        }
    }

    fn quit(&self, cx: &mut App) {
        cx.quit();
    }

    fn end(&self) {
        self.tray.take();
    }
}
