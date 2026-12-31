//! Commands on standard input, for a script that drives a real window.

use gpui::{
    App, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, OperatingSystem, PlatformInput, Window, point, px,
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    runtime::Handle,
    sync::mpsc,
};

pub fn lines(runtime: &Handle) -> mpsc::UnboundedReceiver<String> {
    let (sender, lines) = mpsc::unbounded_channel();
    runtime.spawn(async move {
        let mut input = BufReader::new(tokio::io::stdin()).lines();
        while let Ok(Some(line)) = input.next_line().await {
            let _ = sender.send(line);
        }
    });
    lines
}

/// `key tab`, `point 40 80`, `click 40 80`, `menu 40 80` for the other button, and
/// `picture <file>`, as the window gets them from
/// a person. It must not be busy with anything meanwhile. Whether it was one of these.
pub fn act(line: &str, window: &mut Window, cx: &mut App) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    let at = |x: &str, y: &str| {
        let number = |text: &str| px(text.parse().unwrap_or_default());
        point(number(x), number(y))
    };
    let modifiers = Modifiers::default();
    match words.as_slice() {
        ["key", key] => {
            if let Ok(key) = Keystroke::parse_with_os(key, OperatingSystem::Windows) {
                window.dispatch_keystroke(key.clone(), cx);
                // A button acts when it comes up again.
                let up = KeyUpEvent { keystroke: key };
                window.dispatch_event(PlatformInput::KeyUp(up), cx);
            }
        }
        [act @ ("point" | "click" | "menu"), x, y] => {
            // What the line before it opened is not there until it is drawn.
            #[cfg(feature = "lab")]
            window.draw(cx).clear(cx);
            let mut send = |input| _ = window.dispatch_event(input, cx);
            let position = at(x, y);
            send(PlatformInput::MouseMove(MouseMoveEvent {
                position,
                pressed_button: None,
                modifiers,
            }));
            if *act != "point" {
                let button = if *act == "menu" {
                    MouseButton::Right
                } else {
                    MouseButton::Left
                };
                send(PlatformInput::MouseDown(MouseDownEvent {
                    button,
                    position,
                    modifiers,
                    click_count: 1,
                    first_mouse: false,
                }));
                send(PlatformInput::MouseUp(MouseUpEvent {
                    button,
                    position,
                    modifiers,
                    click_count: 1,
                }));
            }
        }
        ["picture", ..] => {
            picture(line.trim_start_matches("picture "), window, cx);
        }
        _ => return false,
    }
    true
}

/// Saves what the window shows. A covered window is not drawn, so its last frame may be old.
#[cfg(feature = "lab")]
pub fn picture(path: &str, window: &mut Window, cx: &mut App) {
    window.refresh();
    window.draw(cx).clear(cx);
    let saved = window
        .render_to_image()
        .and_then(|image| Ok(image.save(path)?));
    if let Err(error) = saved {
        log::error!("no picture: {error:#}");
    }
}

#[cfg(not(feature = "lab"))]
pub fn picture(_: &str, _: &mut Window, _: &mut App) {
    log::warn!("only a build with the `lab` feature takes pictures");
}
