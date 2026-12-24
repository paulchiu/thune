//! Synthesises mechanical keyboard sounds.
//!
//! One key press is a few contacts, each a sub-millisecond burst that excites a dense bank of
//! quickly damped resonances, heard in a small room.

mod key;
mod profile;
mod render;
mod rng;

pub use key::Key;
pub use profile::Profile;
pub use render::{Phase, Press, Sound, render};
pub use rng::Rng;
