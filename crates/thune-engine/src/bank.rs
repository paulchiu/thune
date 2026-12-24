use thune_synth::{Key, Phase, Press, Profile, render};

/// One stereo frame, left then right.
pub(crate) type Frame = [f32; 2];

/// How hard every cached press is hit.
const FORCE: f64 = 0.6;
const SEED: u32 = 1;

const SOUNDS: usize = Key::COUNT * 2;

/// Where a key's down or up sound sits in every bank.
pub(crate) fn sound_index(key: Key, phase: Phase) -> usize {
    key.index() * 2 + usize::from(phase == Phase::Up)
}

/// Every sound of one profile, rendered and ready to play.
pub struct Bank {
    frames: Vec<Frame>,
    sound_length: usize,
    sample_rate: u32,
    variation: f64,
}

impl Bank {
    /// Renders a down and an up sound for every key. Takes tens of milliseconds.
    pub fn load(profile: Profile, variation: f64, sample_rate: u32) -> Self {
        let sounds = Key::all().flat_map(|key| {
            [Phase::Down, Phase::Up].map(|phase| {
                let press = Press {
                    key,
                    phase,
                    seed: SEED,
                    force: FORCE,
                    variation,
                    sample_rate,
                };
                render(profile, &press)
            })
        });
        let mut frames = Vec::new();
        for sound in sounds {
            if frames.is_empty() {
                frames.reserve_exact(sound.left.len() * SOUNDS);
            }
            frames.extend(sound.left.iter().zip(&sound.right).map(|(&l, &r)| [l, r]));
        }
        let sound_length = frames.len() / SOUNDS;
        Self {
            frames,
            sound_length,
            sample_rate,
            variation,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn bytes(&self) -> usize {
        size_of_val(self.frames.as_slice())
    }

    pub(crate) fn variation(&self) -> f64 {
        self.variation
    }

    pub(crate) fn sound(&self, index: usize) -> &[Frame] {
        &self.frames[index * self.sound_length..][..self.sound_length]
    }
}
