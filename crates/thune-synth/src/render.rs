use std::{
    f64::consts::{FRAC_PI_4, PI, TAU},
    sync::LazyLock,
};

use crate::{
    Key, Profile,
    profile::Tuning,
    rng::{Rng, hash},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    Down,
    Up,
}

/// One key event to render.
#[derive(Debug, Clone, Copy)]
pub struct Press {
    pub key: Key,
    pub phase: Phase,
    pub seed: u32,
    /// How hard the key is hit, 0 to 1. A typical press is 0.6.
    pub force: f64,
    /// Scales how much keys and presses differ in pitch, tone and decay.
    pub variation: f64,
    /// Adds the short echoes of a small room.
    pub reverb: bool,
    pub sample_rate: u32,
}

/// A rendered stereo sound, both channels the same length.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

/// Resonances per key.
const MODES: usize = 34;
/// Force of a typical press, where level and tilt are neutral.
const TYPICAL_FORCE: f64 = 0.6;
/// Keys at least this wide land at both ends.
const WIDE_KEY: f64 = 2.0;

/// Mono samples, in the precision they are stored at.
type Signal = Vec<f32>;

struct Mode {
    hz: f64,
    db: f64,
    sign: f64,
}

/// The fixed character of one key: the same every time for that key.
struct Voice {
    x: f64,
    pitch: f64,
    damp: f64,
    modes: [Mode; MODES],
}

impl Voice {
    fn new(key: Key, amount: f64) -> Self {
        let place = key.place();
        let mut rand = Rng::new(hash(&["key:", key.name()]));
        let (x, y) = (place.x / 15.0, (place.row + 0.5) / 5.0);
        let pitch = 1.0 + (rand.signed() * 0.07 + (1.7 - place.row) * 0.025) * amount;
        let damp = 1.0 + rand.signed() * 0.15 * amount;
        let modes = std::array::from_fn(|i| {
            let at = (i as f64 + 0.5 + (rand.unit() - 0.5) * 0.8) / MODES as f64;
            // Position decides which plate resonances are struck well and which barely move.
            let across = (PI * (1 + i % 4) as f64 * (0.06 + 0.88 * x)).sin();
            let along = (PI * (1 + i % 3) as f64 * (0.12 + 0.76 * y)).sin();
            let struck = (across * along).abs();
            Mode {
                hz: 230.0 * (at * 5.6).exp2(),
                db: (rand.signed() * 3.0 + (struck - 0.45) * 7.0) * amount,
                sign: if rand.unit() < 0.5 { -1.0 } else { 1.0 },
            }
        });
        Self {
            x,
            pitch,
            damp,
            modes,
        }
    }
}

struct Echo {
    ms: f64,
    left: f64,
    right: f64,
    /// How many smoothing passes this echo has been through.
    dullness: usize,
}

/// One fixed echo pattern, so every key sits in the same small room.
static ECHOES: LazyLock<Vec<Echo>> = LazyLock::new(|| {
    let mut rand = Rng::new(4242);
    (0..150)
        .map(|i| {
            let ms = 1.8 + 150.0 * ((f64::from(i) + rand.unit()) / 150.0).powf(1.5);
            Echo {
                ms,
                left: rand.signed(),
                right: rand.signed(),
                dullness: ((ms / 28.0) as usize).min(3),
            }
        })
        .collect()
});

/// The part of a contact's texture that never changes, so a key sounds alike from press to press.
static GRIT: LazyLock<[f32; 512]> = LazyLock::new(|| {
    let mut rand = Rng::new(77);
    std::array::from_fn(|_| rand.signed() as f32)
});

fn amplitude(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

fn frames(ms: f64, sample_rate: f64) -> usize {
    (ms / 1000.0 * sample_rate).round() as usize
}

/// Adds in f64 and stores as f32, which is how the reference samples were made.
fn accumulate(sample: &mut f32, value: f64) {
    *sample = (f64::from(*sample) + value) as f32;
}

fn voicing_db(voicing: &[f64; 16], hz: f64) -> f64 {
    let at = ((hz / 315.0).log2() * 3.0).clamp(0.0, 14.999);
    let i = at as usize;
    voicing[i] + (voicing[i + 1] - voicing[i]) * (at - i as f64)
}

/// A burst of grit that swells and stops. Subtracting a delayed copy keeps it balanced about zero.
fn chatter(ms: f64, sample_rate: f64, rand: &mut Rng) -> Signal {
    let n = frames(ms, sample_rate).max(6);
    let mut burst = vec![0.0; n + 2];
    for i in 0..n {
        let swell = (PI * (i as f64 + 0.5) / n as f64).sin().powf(1.2);
        let grit = 0.8 * f64::from(GRIT[i % GRIT.len()]) + 0.5 * rand.signed();
        let y = 1.6 * swell * grit;
        accumulate(&mut burst[i], y);
        accumulate(&mut burst[i + 2], -y);
    }
    burst
}

struct Resonance {
    hz: f64,
    decay_ms: f64,
    gain: f64,
}

/// A two-pole resonator driven by `burst` and added to `out`.
fn ring(out: &mut [f32], burst: &[f32], sample_rate: f64, resonance: &Resonance) {
    let &Resonance { hz, decay_ms, gain } = resonance;
    let theta = TAU * hz / sample_rate;
    let radius = (-1000.0 / (decay_ms * sample_rate)).exp();
    let (a1, a2) = (2.0 * radius * theta.cos(), -radius * radius);
    let drive = gain * theta.sin();
    let length = burst.len() + frames(decay_ms * 9.0, sample_rate);

    let (mut y1, mut y2) = (0.0, 0.0);
    let input = burst.iter().copied().chain(std::iter::repeat(0.0));
    for (sample, x) in out.iter_mut().take(length).zip(input) {
        let y = drive * f64::from(x) + a1 * y1 + a2 * y2;
        (y2, y1) = (y1, y);
        accumulate(sample, y);
    }
}

/// One key event being struck into a dry signal.
struct Strike<'a> {
    tuning: &'a Tuning,
    voice: Voice,
    pitch: f64,
    level_db: f64,
    tilt: f64,
    variation: f64,
    sample_rate: f64,
    rand: Rng,
    dry: Signal,
}

impl Strike<'_> {
    /// One contact between two hard parts. `extra_tilt` brightens or darkens it, in dB per octave.
    fn contact(&mut self, at_ms: f64, db: f64, extra_tilt: f64) {
        let Self {
            tuning,
            voice,
            rand,
            sample_rate,
            variation,
            ..
        } = self;
        let (sample_rate, variation) = (*sample_rate, *variation);
        let out = &mut self.dry[frames(at_ms, sample_rate)..];
        let burst = chatter(tuning.spread_ms, sample_rate, rand);

        for (i, mode) in voice.modes.iter().enumerate() {
            let hz = mode.hz * self.pitch * (1.0 + rand.signed() * 0.006 * variation);
            if hz > sample_rate * 0.45 {
                continue;
            }
            let level = voicing_db(&tuning.voicing, hz)
                + mode.db
                + (self.tilt + extra_tilt) * (hz / 1800.0).log2()
                + rand.signed() * 1.5 * variation
                + self.level_db
                + db;
            let decay_ms = 1.05
                * ((1000.0 / hz).powf(0.1)
                    + (330.0 / hz).powf(2.5)
                    + (hz / 4200.0).powi(3).min(1.1))
                * tuning.damp
                * voice.damp;
            let gain = amplitude(level) * mode.sign;
            ring(out, &burst, sample_rate, &Resonance { hz, decay_ms, gain });

            if i % 2 == 0 && hz < 6000.0 {
                let after = &tuning.after_ring;
                let decay_ms = after.decay_ms * (1000.0 / hz).powf(0.3);
                let gain = amplitude(level + after.db) * mode.sign;
                let hz = hz * 1.013;
                ring(out, &burst, sample_rate, &Resonance { hz, decay_ms, gain });
            }
        }
    }

    fn press(&mut self, wide: bool) {
        self.contact(0.0, 0.0, 0.0);
        if wide {
            let (at, db) = (self.rand.range(1.2, 3.8), self.rand.range(-11.0, -6.0));
            self.contact(at, db, -0.5);
        }
        let second = &self.tuning.second;
        if self.rand.unit() < second.chance {
            let at = self.rand.range(second.from_ms, second.to_ms);
            let db = second.db + self.rand.range(-4.0, 3.0);
            self.contact(at, db, -1.0);
        }
        if self.rand.unit() < 0.35 {
            let (at, db) = (self.rand.range(11.0, 24.0), self.rand.range(-30.0, -23.0));
            self.contact(at, db, 0.5);
        }
    }

    /// The slider lets go, then the stem meets the top housing.
    fn release(&mut self) {
        let base = self.tuning.up.db;
        let db = base - self.rand.range(5.0, 12.0);
        self.contact(0.0, db, 1.0);
        let (at, db) = (self.rand.range(3.5, 9.0), base + self.rand.range(-3.0, 2.0));
        self.contact(at, db, 0.0);
    }
}

fn fade_out(signal: &mut [f32], length: usize) {
    for (i, sample) in signal.iter_mut().rev().take(length).enumerate() {
        *sample = (f64::from(*sample) * (i as f64 / length as f64)) as f32;
    }
}

/// One pass of gentle smoothing.
fn dull(signal: &[f32]) -> Signal {
    let mut state = 0.0;
    signal
        .iter()
        .map(|&y| {
            state += 0.55 * (f64::from(y) - state);
            state as f32
        })
        .collect()
}

/// Pans the dry signal and adds the room's echoes, if wanted. The length is the same either way.
fn place_in_room(dry: Signal, x: f64, tuning: &Tuning, sample_rate: f64, reverb: bool) -> Sound {
    let length = dry.len() + frames(155.0, sample_rate);
    let angle = FRAC_PI_4 * (1.0 + (x - 0.5) * 0.4);
    let panned = |gain: f64| {
        let mut channel: Signal = dry.iter().map(|&y| (f64::from(y) * gain) as f32).collect();
        channel.resize(length, 0.0);
        channel
    };
    let mut sound = Sound {
        left: panned(tuning.gain * angle.cos()),
        right: panned(tuning.gain * angle.sin()),
    };

    if !reverb {
        return sound;
    }

    let once = dull(&dry);
    let twice = dull(&once);
    let thrice = dull(&twice);
    let copies = [dry, once, twice, thrice];
    let core = frames(30.0, sample_rate);
    let room_gain = tuning.gain * amplitude(tuning.room.db);
    for echo in ECHOES.iter() {
        let start = frames(echo.ms, sample_rate);
        let gain = room_gain * (-echo.ms / tuning.room.decay_ms).exp();
        let source = &copies[echo.dullness][..core];
        for (channel, side) in [(&mut sound.left, echo.left), (&mut sound.right, echo.right)] {
            for (sample, &y) in channel[start..].iter_mut().zip(source) {
                accumulate(sample, f64::from(y) * (gain * side));
            }
        }
    }
    sound
}

/// Renders one key event. The same press always gives the same samples.
pub fn render(profile: Profile, press: &Press) -> Sound {
    let tuning = profile.tuning();
    let sample_rate = f64::from(press.sample_rate);
    let width = press.key.place().width;
    let wide = width >= WIDE_KEY;
    let voice = Voice::new(press.key, press.variation);
    let (suffix, phase_pitch, wide_db) = match press.phase {
        Phase::Down => ("d", 1.0, if wide { 1.5 } else { 0.0 }),
        Phase::Up => ("u", tuning.up.pitch, 0.0),
    };

    let mut strike = Strike {
        tuning,
        pitch: voice.pitch * width.powf(-tuning.wide) * phase_pitch,
        level_db: 16.0 * (press.force.clamp(0.05, 1.0) - TYPICAL_FORCE) + wide_db,
        tilt: (press.force - TYPICAL_FORCE) * 4.0,
        variation: press.variation,
        sample_rate,
        rand: Rng::new(press.seed ^ hash(&[press.key.name(), suffix])),
        dry: vec![0.0; frames(75.0, sample_rate)],
        voice,
    };
    match press.phase {
        Phase::Down => strike.press(wide),
        Phase::Up => strike.release(),
    }

    let Strike { mut dry, voice, .. } = strike;
    fade_out(&mut dry, frames(10.0, sample_rate));
    place_in_room(dry, voice.x, tuning, sample_rate, press.reverb)
}
