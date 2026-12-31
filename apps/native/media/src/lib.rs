//! The call itself: connections to the other members, sound, and pictures both ways.
//!
//! It knows no server. The client crate tells it who is there and carries its signals.

pub mod audio;
pub mod connection;
mod cue;
pub mod devices;
mod microphone;
mod mixer;
pub mod recovery;
pub mod speaking;
pub mod stalls;
pub mod stats;
pub mod suppressor;
pub mod video;

/// The one place that pins it.
pub use libwebrtc;

#[cfg(test)]
mod tests {
    /// A release takes libwebrtc from there, and not from where the crate would get it
    /// without looking at what comes.
    #[test]
    fn the_pinned_libwebrtc_is_the_one_this_was_written_for() {
        let pins = include_str!("../../release/pins.json");
        let tag = webrtc_sys_build::WEBRTC_TAG;
        let address = format!(
            "https://github.com/livekit/rust-sdks/releases/download/{tag}/webrtc-win-x64-release.zip"
        );
        assert!(pins.contains(&format!("\"{address}\"")), "{tag}");
    }
}
