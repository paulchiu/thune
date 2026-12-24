use std::time::{Duration, Instant};
use thune_engine::{Bank, MAX_VOICES, Mixer, Remote, Strike, Striker, Tone, connect};
use thune_synth::{Key, Phase, Press, Profile, render};

const RATE: u32 = 48_000;
const BLOCK: usize = 128;
/// Longer than any sound, even one played at its slowest.
const WHOLE_SOUND: usize = 12_000;

fn load_bank(profile: Profile, variation: f64, sample_rate: u32) -> Bank {
    let tone = Tone {
        profile,
        variation,
        reverb: true,
    };
    Bank::load(tone, sample_rate)
}

struct Rig {
    striker: Striker,
    remote: Remote,
    mixer: Box<Mixer>,
}

impl Rig {
    fn new(profile: Profile, variation: f64) -> Self {
        let (striker, remote, mixer) = connect(load_bank(profile, variation, RATE));
        let mut rig = Self {
            striker,
            remote,
            mixer,
        };
        rig.play(BLOCK);
        rig
    }

    fn hit(&mut self, key: &str, phase: Phase) {
        let key = Key::named(key).unwrap();
        self.striker.strike(Strike {
            key,
            phase,
            at: Instant::now(),
        });
    }

    /// Mixes at least this many frames, block by block, and returns the left channel.
    fn play(&mut self, frames: usize) -> Vec<f32> {
        self.play_stereo(frames)
            .iter()
            .step_by(2)
            .copied()
            .collect()
    }

    fn play_stereo(&mut self, frames: usize) -> Vec<f32> {
        let mut out = vec![f32::NAN; frames.next_multiple_of(BLOCK) * 2];
        for block in out.chunks_mut(BLOCK * 2) {
            self.mixer.mix(block, 2);
        }
        out
    }
}

fn loudest(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, x| peak.max(x.abs()))
}

#[test]
fn every_strike_plays_its_own_whole_sound_from_the_next_block() {
    let mut rig = Rig::new(Profile::ThockyDeep, 0.0);
    // Quiet enough to keep every sound clear of the limiter.
    rig.remote.set_volume(0.25);
    assert_eq!(loudest(&rig.play(BLOCK)), 0.0);

    for key in Key::all() {
        for phase in [Phase::Down, Phase::Up] {
            rig.striker.strike(Strike {
                key,
                phase,
                at: Instant::now(),
            });
            let heard = rig.play_stereo(WHOLE_SOUND);

            let press = Press {
                key,
                phase,
                seed: 1,
                force: 0.6,
                variation: 0.0,
                reverb: true,
                sample_rate: RATE,
            };
            let sound = render(Profile::ThockyDeep, &press);
            let mut expected: Vec<f32> = sound
                .left
                .iter()
                .zip(&sound.right)
                .flat_map(|(l, r)| [l * 0.15625, r * 0.15625])
                .collect();
            expected.resize(heard.len(), 0.0);
            assert!(
                heard == expected,
                "key {} {phase:?} played something else",
                key.index()
            );
        }
    }
}

#[test]
fn repeated_presses_differ_a_little_in_pitch_and_gain() {
    let mut rig = Rig::new(Profile::Creamy, 1.0);
    let takes: Vec<Vec<f32>> = (0..20)
        .map(|_| {
            rig.hit("g", Phase::Down);
            rig.play(WHOLE_SOUND)
        })
        .collect();

    let peaks: Vec<f32> = takes.iter().map(|take| loudest(take)).collect();
    let spread = loudest(&peaks) / peaks.iter().copied().fold(f32::MAX, f32::min);
    // 4 dB apart at most, plus a little for how pitch moves the peak between samples.
    assert!((1.1..1.7).contains(&spread), "gain spread {spread}");

    let ends: Vec<usize> = takes
        .iter()
        .map(|take| take.iter().rposition(|&x| x != 0.0).unwrap())
        .collect();
    let (shortest, longest) = (*ends.iter().min().unwrap(), *ends.iter().max().unwrap());
    assert!(
        longest - shortest > 100,
        "every press lasted about {longest} frames"
    );
    assert!(
        longest - shortest < 400,
        "lengths from {shortest} to {longest} frames"
    );
}

#[test]
fn repeated_presses_are_identical_without_variation() {
    let mut rig = Rig::new(Profile::Creamy, 0.0);
    rig.hit("g", Phase::Down);
    let first = rig.play(WHOLE_SOUND);
    rig.hit("g", Phase::Down);
    assert_eq!(first, rig.play(WHOLE_SOUND));
}

#[test]
fn a_33rd_strike_replaces_the_oldest_sound() {
    assert_eq!(MAX_VOICES, 32);
    let crowd = |oldest: Option<&str>| {
        let mut rig = Rig::new(Profile::Click, 0.0);
        rig.remote.set_volume(0.1);
        rig.play(BLOCK);
        if let Some(key) = oldest {
            rig.hit(key, Phase::Down);
        }
        rig.play(BLOCK);
        for _ in 1..MAX_VOICES {
            rig.hit("k", Phase::Down);
        }
        let before = rig.play(4 * BLOCK);
        rig.hit("a", Phase::Down);
        (before, rig.play(WHOLE_SOUND))
    };
    let (with, without) = (crowd(Some("space")), crowd(None));
    assert_ne!(with.0, without.0, "the oldest sound must still be playing");
    assert_close(&with.1, &without.1);
}

fn assert_close(got: &[f32], want: &[f32]) {
    assert_eq!(got.len(), want.len());
    for (i, (got, want)) in got.iter().zip(want).enumerate() {
        assert!(
            (got - want).abs() < 1e-5,
            "frame {i}: got {got}, want {want}"
        );
    }
}

#[test]
fn a_pile_of_loud_strikes_stays_below_full_scale() {
    let mut rig = Rig::new(Profile::Click, 1.0);
    rig.remote.set_volume(1.0);
    rig.play(BLOCK);
    for _ in 0..MAX_VOICES {
        rig.hit("space", Phase::Down);
    }
    let peak = loudest(&rig.play(WHOLE_SOUND));
    // Bent well below 1, not clipped there.
    assert!((0.7..0.8).contains(&peak), "peak {peak}");
}

#[test]
fn full_volume_is_two_and_a_half_times_the_synthesised_level() {
    let key = Key::named("j").unwrap();
    let press = Press {
        key,
        phase: Phase::Down,
        seed: 1,
        force: 0.6,
        variation: 0.0,
        reverb: true,
        sample_rate: RATE,
    };
    let sound = render(Profile::ThockyDeep, &press);
    let mut rig = Rig::new(Profile::ThockyDeep, 0.0);
    rig.remote.set_volume(1.0);
    rig.play(BLOCK);
    rig.hit("j", Phase::Down);
    let heard = rig.play(WHOLE_SOUND);

    // Only samples too quiet for the limiter to bend.
    let quiet = || {
        sound
            .left
            .iter()
            .zip(&heard)
            .filter(|(x, _)| x.abs() < 0.19)
    };
    assert!(quiet().any(|(x, _)| x.abs() > 0.05), "nothing to compare");
    for (synthesised, heard) in quiet() {
        assert!(
            (heard - synthesised * 2.5).abs() < 1e-6,
            "{synthesised} became {heard}"
        );
    }
}

#[test]
fn volume_scales_the_output_and_zero_is_silent() {
    let mut rig = Rig::new(Profile::Marbly, 0.0);
    let mut peak_at = |volume| {
        rig.remote.set_volume(volume);
        rig.play(BLOCK);
        rig.hit("j", Phase::Up);
        loudest(&rig.play(WHOLE_SOUND))
    };
    let (full, half, none) = (peak_at(1.0), peak_at(0.5), peak_at(0.0));
    // The slider follows hearing: half way is a quarter of the amplitude.
    assert!(
        (half / full - 0.25).abs() < 1e-3,
        "full {full}, half {half}"
    );
    assert_eq!(none, 0.0);
}

#[test]
fn a_volume_chosen_during_silence_applies_to_the_whole_next_sound() {
    let mut rig = Rig::new(Profile::Click, 0.0);
    rig.remote.set_volume(0.0);
    rig.hit("f", Phase::Down);
    assert_eq!(loudest(&rig.play(WHOLE_SOUND)), 0.0);
}

#[test]
fn a_volume_change_glides_when_only_a_later_sound_is_left() {
    let [mut rig, mut steady] = [(); 2].map(|()| {
        let mut rig = Rig::new(Profile::ThockyDeep, 0.0);
        rig.hit("f", Phase::Down);
        rig.play(WHOLE_SOUND / 2);
        rig.hit("space", Phase::Down);
        // Long enough for the first to end, but not the second.
        rig.play(WHOLE_SOUND / 2);
        rig
    });
    rig.remote.set_volume(0.0);
    let (faded, full) = (loudest(&rig.play(BLOCK)), loudest(&steady.play(BLOCK)));
    assert!(faded > full * 0.2, "jumped from {full} to {faded}");
}

#[test]
fn a_volume_change_glides() {
    let mut rig = Rig::new(Profile::ThockyFull, 0.0);
    let mut steady = Rig::new(Profile::ThockyFull, 0.0);
    for rig in [&mut rig, &mut steady] {
        rig.hit("h", Phase::Down);
        rig.play(2 * BLOCK);
    }
    rig.remote.set_volume(0.0);
    let ratios: Vec<f32> = rig
        .play(BLOCK)
        .iter()
        .zip(steady.play(BLOCK))
        .filter(|(_, steady)| steady.abs() > 1e-4)
        .map(|(faded, steady)| faded / steady)
        .collect();
    assert!(
        ratios[0] > 0.9 && ratios[ratios.len() - 1] < 0.1,
        "{ratios:?}"
    );
    assert!(
        ratios
            .windows(2)
            .all(|pair| (0.0..0.2).contains(&(pair[0] - pair[1])))
    );
}

#[test]
fn a_new_profile_plays_next_without_cutting_off_the_old_one() {
    let mut rig = Rig::new(Profile::ThockyDeep, 0.0);
    let mut old = Rig::new(Profile::ThockyDeep, 0.0);
    for rig in [&mut rig, &mut old] {
        rig.hit("f", Phase::Down);
        rig.play(BLOCK);
    }
    rig.remote.load(load_bank(Profile::Marbly, 0.0, RATE));
    assert_eq!(rig.play(WHOLE_SOUND), old.play(WHOLE_SOUND));

    let mut new = Rig::new(Profile::Marbly, 0.0);
    for rig in [&mut rig, &mut new] {
        rig.hit("f", Phase::Down);
    }
    assert_eq!(rig.play(WHOLE_SOUND), new.play(WHOLE_SOUND));
}

#[test]
fn the_last_profile_chosen_during_silence_wins() {
    let mut rig = Rig::new(Profile::ThockyDeep, 0.0);
    let mut marbly = Rig::new(Profile::Marbly, 0.0);
    for profile in [Profile::Click, Profile::Creamy, Profile::Marbly] {
        rig.remote.load(load_bank(profile, 0.0, RATE));
    }
    let [heard, expected] = [&mut rig, &mut marbly].map(|rig| {
        rig.hit("f", Phase::Down);
        rig.play(WHOLE_SOUND)
    });
    assert_eq!(heard, expected);
}

#[test]
fn channels_beyond_two_stay_silent_and_mono_hears_both_sides() {
    let play = |channels: usize| {
        let mut rig = Rig::new(Profile::Click, 0.0);
        rig.hit("q", Phase::Down);
        let mut block = vec![f32::NAN; BLOCK * channels];
        rig.mixer.mix(&mut block, channels);
        block
    };
    let (mono, stereo, quad) = (play(1), play(2), play(4));
    for frame in 0..BLOCK {
        let [left, right] = [stereo[frame * 2], stereo[frame * 2 + 1]];
        assert_eq!(quad[frame * 4..][..4], [left, right, 0.0, 0.0]);
        assert!((mono[frame] - (left + right) / 2.0).abs() < 1e-6);
    }
}

#[test]
fn a_second_change_waits_for_overlapping_sounds_to_finish() {
    // Loaded up front, because a strike goes stale if a slow load comes between it and mixing.
    let [second, third] = [Profile::Marbly, Profile::Click].map(|p| load_bank(p, 0.0, RATE));
    let mut rig = Rig::new(Profile::ThockyDeep, 0.0);
    let mut deep = Rig::new(Profile::ThockyDeep, 0.0);
    let mut marbly = Rig::new(Profile::Marbly, 0.0);
    for rig in [&mut rig, &mut deep, &mut marbly] {
        rig.remote.set_volume(0.3);
        rig.play(BLOCK);
    }

    rig.hit("f", Phase::Down);
    rig.play(BLOCK);
    rig.remote.load(second);
    rig.play(BLOCK);
    rig.hit("f", Phase::Down);
    rig.play(BLOCK);
    rig.remote.load(third);
    let both_ringing = rig.play(WHOLE_SOUND);

    let [deep, marbly] = [&mut deep, &mut marbly].map(|rig| {
        rig.hit("f", Phase::Down);
        rig.play(2 * WHOLE_SOUND)
    });
    let expected: Vec<f32> = deep[3 * BLOCK..]
        .iter()
        .zip(&marbly[BLOCK..])
        .map(|(a, b)| a + b)
        .collect();
    assert_close(&both_ringing, &expected[..both_ringing.len()]);
}

#[test]
fn variation_can_change_while_sounds_play() {
    let presses_match = |from: f64, to: f64| {
        let mut rig = Rig::new(Profile::Creamy, from);
        rig.hit("f", Phase::Down);
        rig.play(BLOCK);
        rig.remote.load(load_bank(Profile::Creamy, to, RATE));
        rig.play(WHOLE_SOUND);
        let [first, second] = [(); 2].map(|()| {
            rig.hit("f", Phase::Down);
            rig.play(WHOLE_SOUND)
        });
        first == second
    };
    assert!(presses_match(1.0, 0.0));
    assert!(!presses_match(0.0, 1.0));
}

#[test]
fn a_strike_that_waited_too_long_is_dropped() {
    let mut rig = Rig::new(Profile::Click, 0.0);
    let key = Key::named("f").unwrap();
    let ago = |ms| Instant::now() - Duration::from_millis(ms);
    rig.striker.strike(Strike {
        key,
        phase: Phase::Down,
        at: ago(2_000),
    });
    assert_eq!(loudest(&rig.play(WHOLE_SOUND)), 0.0);

    // Waking the speakers can take this long, and that key should still be heard.
    rig.striker.strike(Strike {
        key,
        phase: Phase::Down,
        at: ago(200),
    });
    assert!(loudest(&rig.play(WHOLE_SOUND)) > 0.1);
}

#[test]
fn the_mixer_is_busy_from_a_strike_until_its_sound_ends() {
    let mut rig = Rig::new(Profile::Click, 1.0);
    assert!(!rig.remote.is_busy());

    // More than can sound at once, so some are cut short, plus more than the queue can hold.
    for _ in 0..200 {
        rig.hit("f", Phase::Down);
    }
    assert!(rig.remote.is_busy(), "strikes are waiting");
    rig.play(10_000);
    assert!(rig.remote.is_busy(), "sounds are still ringing");
    rig.play(WHOLE_SOUND);
    assert!(!rig.remote.is_busy());

    let key = Key::named("f").unwrap();
    let at = Instant::now() - Duration::from_secs(5);
    rig.striker.strike(Strike {
        key,
        phase: Phase::Up,
        at,
    });
    rig.play(BLOCK);
    assert!(!rig.remote.is_busy(), "a dropped strike must not count");
}

#[test]
fn a_reset_silences_everything_and_uses_the_new_bank() {
    let mut rig = Rig::new(Profile::Click, 0.0);
    rig.hit("f", Phase::Down);
    rig.play(BLOCK);
    rig.remote.load(load_bank(Profile::Creamy, 0.0, RATE));
    rig.mixer.reset(load_bank(Profile::Marbly, 0.0, RATE));
    assert!(!rig.remote.is_busy());
    assert_eq!(loudest(&rig.play(BLOCK)), 0.0);

    let mut marbly = Rig::new(Profile::Marbly, 0.0);
    for rig in [&mut rig, &mut marbly] {
        rig.hit("f", Phase::Down);
    }
    assert_eq!(rig.play(WHOLE_SOUND), marbly.play(WHOLE_SOUND));
}

#[test]
fn the_wait_before_mixing_is_reported() {
    let mut rig = Rig::new(Profile::Click, 0.0);
    let at = Instant::now() - Duration::from_millis(40);
    rig.striker.strike(Strike {
        key: Key::named("f").unwrap(),
        phase: Phase::Down,
        at,
    });
    rig.play(BLOCK);
    let waited = rig.striker.last_wait().as_millis();
    assert!((40..140).contains(&waited), "{waited} ms");
}
