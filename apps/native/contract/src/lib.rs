//! What crosses the wire, and the rules every peer must apply alike.
//!
//! `packages/shared/src/index.ts` is the source of both, and a type here has the name
//! it has there. `packages/shared/examples` holds an example of everything; TypeScript
//! checks it against that file, and `examples.rs` checks it against this crate, so a
//! change on one side only fails a test that names it. This crate depends on no other
//! crate of this workspace.

#[macro_use]
mod words;

mod answer;
pub mod chat;
pub mod events;
#[cfg(test)]
mod examples;
pub mod mention;
pub mod music;
pub mod people;
pub mod requests;
pub mod rooms;
pub mod signal;
pub mod version;
pub mod voice;

pub use answer::{Answer, Refusal, Unreadable, Unsaid};
