//! A made-up typing passage, for hearing the profiles without any permission.

use std::{
    thread,
    time::{Duration, Instant},
};

use thune_synth::{Key, Phase, Rng};

use crate::player::Keys;

const TEXT: &str = "the quick brown fox jumps over the lazy dog";

pub struct TimedKey {
    pub at: Duration,
    pub key: Key,
    pub phase: Phase,
}

/// The same presses every time, in order. Gaps cluster in bursts with a long tail, as in real typing.
pub fn passage() -> Vec<TimedKey> {
    let mut rand = Rng::new(2026);
    let mut at = Duration::ZERO;
    let letters = TEXT.split("").filter(|letter| !letter.is_empty());
    let names = letters
        .map(|c| if c == " " { "space" } else { c })
        .chain(["enter"]);

    let mut keys: Vec<TimedKey> = names
        .filter_map(Key::named)
        .flat_map(|key| {
            at += Duration::from_secs_f64((0.105 * (0.38 * bell(&mut rand)).exp()).max(0.045));
            let held = Duration::from_secs_f64(0.09 * (0.25 * bell(&mut rand)).exp());
            [
                TimedKey {
                    at,
                    key,
                    phase: Phase::Down,
                },
                TimedKey {
                    at: at + held,
                    key,
                    phase: Phase::Up,
                },
            ]
        })
        .collect();
    keys.sort_by_key(|timed| timed.at);
    keys
}

/// Plays the passage once, taking as long as typing it would.
pub fn play(keys: &mut Keys) {
    let start = Instant::now();
    for timed in passage() {
        thread::sleep(timed.at.saturating_sub(start.elapsed()));
        keys.strike(timed.key, timed.phase);
    }
}

/// Roughly normal, between -3.4 and 3.4.
fn bell(rand: &mut Rng) -> f64 {
    (0..4).map(|_| rand.signed()).sum::<f64>() * 0.85
}
