//! A signed-in Device: its session, its socket, and what it knows about the server.
//!
//! It decides who is connected to whom; the media crate does the connecting.

mod client;
mod realtime;
pub mod session;

pub use client::{Client, ClientCommand, ClientEvent};
