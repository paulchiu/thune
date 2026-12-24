use thune_synth::Rng;

use crate::{Bank, bank::Frame};

/// Largest change in playback speed from press to press.
const PITCH_JITTER: f64 = 0.015;
const GAIN_JITTER_DB: f64 = 2.0;

/// One sound being played.
#[derive(Clone, Copy)]
pub(crate) struct Voice {
    /// Which of the mixer's banks the sound is in.
    pub bank: usize,
    /// Counts up with every strike, so the lowest is the oldest.
    pub born: u64,
    sound: usize,
    position: f64,
    speed: f64,
    gain: f32,
}

impl Voice {
    pub fn new(bank: usize, sound: usize, born: u64, variation: f64, rand: &mut Rng) -> Self {
        let speed = 1.0 + rand.signed() * PITCH_JITTER * variation;
        let gain = 10f64.powf(rand.signed() * GAIN_JITTER_DB * variation / 20.0) as f32;
        Self {
            bank,
            born,
            sound,
            position: 0.0,
            speed,
            gain,
        }
    }

    /// The next frame, read between two cached ones, or nothing once the sound is over.
    pub fn next(&mut self, bank: &Bank) -> Option<Frame> {
        let at = self.position as usize;
        let between = (self.position - at as f64) as f32;
        let sound = bank.sound(self.sound);
        let (now, after) = (sound.get(at)?, sound.get(at + 1)?);
        self.position += self.speed;
        Some([0, 1].map(|side| (now[side] + (after[side] - now[side]) * between) * self.gain))
    }
}
