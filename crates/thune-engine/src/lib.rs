//! Keeps a profile's key sounds in memory and mixes them without allocating.

mod bank;
mod mailbox;
mod mixer;
mod voice;

pub use bank::{Bank, Tone};
pub use mixer::{MAX_VOICES, Mixer, Remote, Strike, Striker, connect};
