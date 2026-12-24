use std::time::Instant;
use thune_engine::{Bank, MAX_VOICES, Mixer, Remote, Strike, Striker, connect};
use thune_synth::{Key, Phase, Press, Profile, render};

const RATE: u32 = 48_000;
const BLOCK: usize = 128;
/// Longer than any sound, even one played at its slowest.
const WHOLE_SOUND: usize = 12_000;

struct Rig {
    striker: Striker,
    remote: Remote,
    mixer: Mixer,
}

impl Rig {
    fn new(profile: Profile, variation: f64) -> Self {
        let (striker, remote, mixer) = connect(Bank::load(profile, variation, RATE));
        remote.set_volume(1.0);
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
        let mut out = vec![f32::NAN; frames.next_multiple_of(BLOCK) * 2];
        for block in out.chunks_mut(BLOCK * 2) {
            self.mixer.mix(block, 2);
        }
        out.iter().step_by(2).copied().collect()
    }
}

fn loudest(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, x| peak.max(x.abs()))
}

#[test]
fn a_strike_is_heard_from_the_first_frame_of_the_next_block() {
    for phase in [Phase::Down, Phase::Up] {
        let mut rig = Rig::new(Profile::ThockyDeep, 0.0);
        assert_eq!(loudest(&rig.play(BLOCK)), 0.0);

        rig.hit("f", phase);
        let heard = rig.play(WHOLE_SOUND);

        let press = Press {
            key: Key::named("f").unwrap(),
            phase,
            seed: 1,
            force: 0.6,
            variation: 0.0,
            sample_rate: RATE,
        };
        let expected = render(Profile::ThockyDeep, &press).left;
        assert_eq!(heard[..100], expected[..100]);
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
fn a_strike_beyond_the_limit_replaces_the_oldest_sound() {
    let mut rig = Rig::new(Profile::Click, 0.0);
    rig.remote.set_volume(0.1);
    rig.play(BLOCK);
    rig.hit("space", Phase::Down);
    rig.play(BLOCK);
    for _ in 1..MAX_VOICES {
        rig.hit("k", Phase::Down);
    }
    rig.play(4 * BLOCK);
    rig.hit("a", Phase::Down);
    let crowded = rig.play(WHOLE_SOUND);

    let mut without_oldest = Rig::new(Profile::Click, 0.0);
    without_oldest.remote.set_volume(0.1);
    without_oldest.play(BLOCK);
    for _ in 1..MAX_VOICES {
        without_oldest.hit("k", Phase::Down);
    }
    without_oldest.play(4 * BLOCK);
    without_oldest.hit("a", Phase::Down);
    let expected = without_oldest.play(WHOLE_SOUND);
    assert_close(&crowded, &expected);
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
    for _ in 0..MAX_VOICES {
        rig.hit("space", Phase::Down);
    }
    let peak = loudest(&rig.play(WHOLE_SOUND));
    assert!((0.7..1.0).contains(&peak), "peak {peak}");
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
    rig.remote.load(Bank::load(Profile::Marbly, 0.0, RATE));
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
    for profile in [Profile::Click, Profile::Creamy, Profile::Marbly] {
        rig.remote.load(Bank::load(profile, 0.0, RATE));
    }
    rig.hit("f", Phase::Down);

    let mut marbly = Rig::new(Profile::Marbly, 0.0);
    marbly.hit("f", Phase::Down);
    assert_eq!(rig.play(WHOLE_SOUND), marbly.play(WHOLE_SOUND));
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
