//! The call itself: connections to the other members, sound, and pictures both ways.
//!
//! It knows no server. The client crate tells it who is there and carries its signals.

pub mod audio;
pub mod connection;
pub mod stats;
pub mod video;

/// The one place that pins it.
pub use libwebrtc;
