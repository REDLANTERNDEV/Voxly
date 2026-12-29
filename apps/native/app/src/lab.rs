//! Commands on standard input, for a script that drives a real window.

use gpui::{App, Window};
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
