//! Prints memory and loading time per profile, and how long a full block takes to mix:
//!   cargo run --release -p thune-engine --example measure

use std::time::{Duration, Instant};
use thune_engine::{Bank, MAX_VOICES, Strike, Tone, connect};
use thune_synth::{Key, Phase, Profile};

const RATE: u32 = 48_000;
const BLOCK: usize = 128;

fn load(profile: Profile) -> Bank {
    let tone = Tone {
        profile,
        variation: 1.0,
        reverb: true,
    };
    Bank::load(tone, RATE)
}

fn main() {
    for profile in Profile::ALL {
        let start = Instant::now();
        let bank = load(profile);
        let (took, megabytes) = (start.elapsed(), bank.bytes() as f64 / 1e6);
        println!(
            "{:<13} {megabytes:.1} MB, loaded in {took:.0?}",
            profile.name()
        );
    }

    let (mut striker, _remote, mut mixer) = connect(load(Profile::Click));
    let mut times: Vec<Duration> = (0..20_000)
        .map(|i| {
            if i % 40 == 0 {
                for key in Key::all().take(MAX_VOICES) {
                    striker.strike(Strike {
                        key,
                        phase: Phase::Down,
                        at: Instant::now(),
                    });
                }
            }
            let mut block = [0.0; BLOCK * 2];
            let start = Instant::now();
            mixer.mix(&mut block, 2);
            std::hint::black_box(&block);
            start.elapsed()
        })
        .collect();
    times.sort();
    let budget = Duration::from_secs_f64(BLOCK as f64 / f64::from(RATE));
    println!(
        "{BLOCK} frames with {MAX_VOICES} sounds: median {:.1?}, 99.9% within {:.1?}, budget {budget:.1?}",
        times[times.len() / 2],
        times[times.len() * 999 / 1000],
    );
}
