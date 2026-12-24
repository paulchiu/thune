use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use rtrb::{Consumer, Producer, RingBuffer};
use thune_synth::{Key, Phase, Rng};

use crate::{
    Bank,
    bank::{Frame, sound_index},
    mailbox::Mailbox,
    voice::Voice,
};

/// How many sounds can overlap.
pub const MAX_VOICES: usize = 32;
/// Gain at full volume, about 8 dB above the level sounds are synthesised at.
const MAX_GAIN: f32 = 2.5;
const QUEUED_STRIKES: usize = 64;
/// A strike older than this is dropped, so a stalled output can't replay typing in a burst.
const STALE: Duration = Duration::from_millis(500);

/// A key going down or up.
#[derive(Debug, Clone, Copy)]
pub struct Strike {
    pub key: Key,
    pub phase: Phase,
    pub at: Instant,
}

/// Sends strikes to the mixer. Never blocks.
pub struct Striker {
    strikes: Producer<Strike>,
    shared: Arc<Shared>,
}

impl Striker {
    /// Drops the strike if the queue is full, which takes more keys than anyone has fingers.
    pub fn strike(&mut self, strike: Strike) {
        // Counted first, so the mixer can never finish a strike before it was counted.
        self.shared.unfinished.fetch_add(1, Ordering::SeqCst);
        if self.strikes.push(strike).is_err() {
            self.shared.finish_one();
        }
    }

    /// How long the latest strike waited for the mixer to pick it up.
    pub fn last_wait(&self) -> Duration {
        Duration::from_nanos(self.shared.last_wait_ns.load(Ordering::Relaxed))
    }
}

/// What all three ends see.
struct Shared {
    /// Bits of an `f32` gain.
    gain: AtomicU32,
    next_bank: Mailbox<Bank>,
    /// Strikes that are queued or sounding.
    unfinished: AtomicUsize,
    last_wait_ns: AtomicU64,
}

impl Shared {
    fn finish_one(&self) {
        self.unfinished.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Changes how the mixer sounds, from any thread but the audio one.
pub struct Remote {
    shared: Arc<Shared>,
    retired: Consumer<Box<Bank>>,
}

impl Remote {
    /// Plays new strikes from this bank, as soon as sounds from the bank before last have ended.
    /// Sounds already playing finish as they were.
    pub fn load(&mut self, bank: Bank) {
        drop(self.shared.next_bank.put(Box::new(bank)));
        self.collect();
    }

    /// Frees banks the mixer has finished with, which the audio thread must not do itself.
    pub fn collect(&mut self) {
        while self.retired.pop().is_ok() {}
    }

    /// Whether any strike is still waiting to be heard or sounding.
    pub fn is_busy(&self) -> bool {
        self.shared.unfinished.load(Ordering::SeqCst) > 0
    }

    /// Sets the volume from 0 to 1, squared so that equal steps sound roughly equal.
    /// The limiter keeps the loudest sounds from clipping.
    pub fn set_volume(&self, volume: f32) {
        let gain = MAX_GAIN * volume.clamp(0.0, 1.0).powi(2);
        self.shared.gain.store(gain.to_bits(), Ordering::Relaxed);
    }
}

/// Turns strikes into sound. `mix` is safe to call from an audio callback: it never allocates,
/// frees, locks or waits.
pub struct Mixer {
    strikes: Consumer<Strike>,
    shared: Arc<Shared>,
    retired: Producer<Box<Bank>>,
    /// The bank in use, and the previous one until its last sound ends.
    banks: [Option<Box<Bank>>; 2],
    current: usize,
    voices: [Option<Voice>; MAX_VOICES],
    struck: u64,
    gain: f32,
    rand: Rng,
}

/// Creates a mixer with its strike queue and its remote. Plays sounds as synthesised until a
/// volume is set.
pub fn connect(bank: Bank) -> (Striker, Remote, Box<Mixer>) {
    let (striker, strikes) = RingBuffer::new(QUEUED_STRIKES);
    let (retired, collected) = RingBuffer::new(2);
    let shared = Arc::new(Shared {
        gain: AtomicU32::new(1f32.to_bits()),
        next_bank: Mailbox::new(),
        unfinished: AtomicUsize::new(0),
        last_wait_ns: AtomicU64::new(0),
    });
    let mixer = Box::new(Mixer {
        strikes,
        shared: Arc::clone(&shared),
        retired,
        banks: [Some(Box::new(bank)), None],
        current: 0,
        voices: [None; MAX_VOICES],
        struck: 0,
        gain: 1.0,
        rand: Rng::new(1),
    });
    (
        Striker {
            strikes: striker,
            shared: Arc::clone(&shared),
        },
        Remote {
            shared,
            retired: collected,
        },
        mixer,
    )
}

impl Mixer {
    /// Cuts off every sound. Strikes still waiting are kept.
    pub fn silence_all(&mut self) {
        (0..MAX_VOICES).for_each(|slot| self.silence(slot));
    }

    /// Drops every strike still waiting.
    pub fn forget_strikes(&mut self) {
        while self.strikes.pop().is_ok() {
            self.shared.finish_one();
        }
    }

    /// Cuts off every sound and moves straight to this bank, for a change of sample rate.
    /// Not for the audio thread: it frees memory.
    pub fn reset(&mut self, bank: Bank) {
        self.silence_all();
        drop(self.shared.next_bank.take());
        self.banks = [Some(Box::new(bank)), None];
        self.current = 0;
    }

    /// Fills one block of interleaved samples.
    pub fn mix(&mut self, out: &mut [f32], channels: usize) {
        let gain = f32::from_bits(self.shared.gain.load(Ordering::Relaxed));
        // Gliding avoids a click, which can't happen while nothing is sounding.
        if self.voices.iter().all(Option::is_none) {
            self.gain = gain;
        }
        self.change_bank();
        while let Ok(strike) = self.strikes.pop() {
            let waited = strike.at.elapsed();
            self.shared
                .last_wait_ns
                .store(waited.as_nanos() as u64, Ordering::Relaxed);
            if waited < STALE {
                self.start(strike);
            } else {
                self.shared.finish_one();
            }
        }

        let step = (gain - self.gain) / (out.len() / channels) as f32;
        for out in out.chunks_exact_mut(channels) {
            self.gain += step;
            let [left, right] = self.next_frame().map(|x| limit(x * self.gain));
            match out {
                [mono] => *mono = (left + right) / 2.0,
                [out_left, out_right, rest @ ..] => {
                    (*out_left, *out_right) = (left, right);
                    rest.fill(0.0);
                }
                [] => {}
            }
        }
        self.gain = gain;
    }

    /// Moves to a newly loaded bank once the one before last has finished sounding.
    fn change_bank(&mut self) {
        let spare = 1 - self.current;
        if self
            .voices
            .iter()
            .flatten()
            .any(|voice| voice.bank == spare)
        {
            return;
        }
        if let Some(old) = self.banks[spare].take()
            && let Err(rtrb::PushError::Full(old)) = self.retired.push(old)
        {
            self.banks[spare] = Some(old);
            return;
        }
        if let Some(new) = self.shared.next_bank.take() {
            self.banks[spare] = Some(new);
            self.current = spare;
        }
    }

    /// Starts a voice in a free slot, or in place of the oldest one.
    fn start(&mut self, strike: Strike) {
        let slot = (0..MAX_VOICES)
            .min_by_key(|&i| self.voices[i].as_ref().map(|voice| voice.born))
            .unwrap_or(0);
        self.silence(slot);

        let variation = self.banks[self.current]
            .as_ref()
            .map_or(0.0, |bank| bank.variation());
        let sound = sound_index(strike.key, strike.phase);
        self.voices[slot] = Some(Voice::new(
            self.current,
            sound,
            self.struck,
            variation,
            &mut self.rand,
        ));
        self.struck += 1;
    }

    fn silence(&mut self, slot: usize) {
        if self.voices[slot].take().is_some() {
            self.shared.finish_one();
        }
    }

    fn next_frame(&mut self) -> Frame {
        let mut sum = [0.0; 2];
        for slot in 0..MAX_VOICES {
            let Some(voice) = &mut self.voices[slot] else {
                continue;
            };
            let bank = self.banks[voice.bank].as_ref();
            match bank.and_then(|bank| voice.next(bank)) {
                Some([left, right]) => sum = [sum[0] + left, sum[1] + right],
                None => self.silence(slot),
            }
        }
        sum
    }
}

/// Leaves quiet samples alone and bends loud ones so they never reach full scale.
fn limit(x: f32) -> f32 {
    const KNEE: f32 = 0.5;
    const ROOM: f32 = 0.28;
    let size = x.abs();
    if size <= KNEE {
        x
    } else {
        x.signum() * (KNEE + ROOM * ((size - KNEE) / ROOM).tanh())
    }
}
