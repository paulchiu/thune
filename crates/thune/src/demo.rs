//! A made-up typing passage, for hearing the profiles without any permission.

use std::time::Duration;
use thune_synth::{Key, Phase, Rng};

const TEXT: &str = "the quick brown fox jumps over the lazy dog";

pub struct Stroke {
    pub at: Duration,
    pub key: Key,
    pub phase: Phase,
}

/// The same strokes every time, in order. Gaps cluster in bursts with a long tail, as in real typing.
pub fn passage() -> Vec<Stroke> {
    let mut rand = Rng::new(2026);
    let mut at = Duration::ZERO;
    let letters = TEXT.split("").filter(|letter| !letter.is_empty());
    let keys = letters
        .map(|c| if c == " " { "space" } else { c })
        .chain(["enter"]);

    let mut strokes: Vec<Stroke> = keys
        .filter_map(Key::named)
        .flat_map(|key| {
            at += Duration::from_secs_f64((0.105 * (0.38 * bell(&mut rand)).exp()).max(0.045));
            let held = Duration::from_secs_f64(0.09 * (0.25 * bell(&mut rand)).exp());
            [
                Stroke {
                    at,
                    key,
                    phase: Phase::Down,
                },
                Stroke {
                    at: at + held,
                    key,
                    phase: Phase::Up,
                },
            ]
        })
        .collect();
    strokes.sort_by_key(|stroke| stroke.at);
    strokes
}

/// Roughly normal, between -3.4 and 3.4.
fn bell(rand: &mut Rng) -> f64 {
    (0..4).map(|_| rand.signed()).sum::<f64>() * 0.85
}
