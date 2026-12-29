// Exported from the web client. Do not edit.
// Run `npm run export:native -w @voxly/web` after changing the web client.

pub const VOICE_JOIN: &[u8] = include_bytes!("sounds/voice-join.wav");
pub const VOICE_LEAVE: &[u8] = include_bytes!("sounds/voice-leave.wav");
pub const VOICE_PEER_JOIN: &[u8] = include_bytes!("sounds/voice-peer-join.wav");
pub const VOICE_PEER_LEAVE: &[u8] = include_bytes!("sounds/voice-peer-leave.wav");
pub const MUTE: &[u8] = include_bytes!("sounds/mute.wav");
pub const UNMUTE: &[u8] = include_bytes!("sounds/unmute.wav");
pub const DEAFEN: &[u8] = include_bytes!("sounds/deafen.wav");
pub const UNDEAFEN: &[u8] = include_bytes!("sounds/undeafen.wav");
pub const SCREEN_SHARE_START: &[u8] = include_bytes!("sounds/screen-share-start.wav");
pub const SCREEN_SHARE_STOP: &[u8] = include_bytes!("sounds/screen-share-stop.wav");
pub const MESSAGE: &[u8] = include_bytes!("sounds/message.wav");
pub const CONNECTION_LOST: &[u8] = include_bytes!("sounds/connection-lost.wav");
pub const CONNECTION_RESTORED: &[u8] = include_bytes!("sounds/connection-restored.wav");

#[cfg(test)]
pub const ALL: &[&[u8]] = &[VOICE_JOIN, VOICE_LEAVE, VOICE_PEER_JOIN, VOICE_PEER_LEAVE, MUTE, UNMUTE, DEAFEN, UNDEAFEN, SCREEN_SHARE_START, SCREEN_SHARE_STOP, MESSAGE, CONNECTION_LOST, CONNECTION_RESTORED];
