//! Renders the README's audio samples as WAV files, without playing them.
//!   cargo run --release -p thune --example samples <folder>

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::Instant,
};

use thune::{demo, settings::Settings};
use thune_engine::{Bank, Strike, connect};
use thune_synth::Profile;

const RATE: u32 = 48_000;
const BLOCK: usize = 128;
const PROFILES: [Profile; 4] = [
    Profile::Click,
    Profile::ThockyFull,
    Profile::Creamy,
    Profile::Marbly,
];

fn main() -> io::Result<()> {
    let folder = PathBuf::from(env::args().nth(1).expect("a folder to write to"));
    fs::create_dir_all(&folder)?;
    for profile in PROFILES {
        let name = profile.name().replace(' ', "-");
        write_wav(&folder.join(name).with_extension("wav"), &render(profile))?;
    }
    Ok(())
}

/// The demo passage as the app would play it with its default settings, in stereo.
fn render(profile: Profile) -> Vec<f32> {
    let settings = Settings {
        profile,
        ..Settings::default()
    };
    let (mut striker, remote, mut mixer) = connect(Bank::load(settings.tone(), RATE));
    remote.set_volume(settings.volume as f32);

    let mut keys = demo::passage().into_iter().peekable();
    let mut samples = Vec::new();
    while keys.peek().is_some() || remote.is_busy() {
        let frames = samples.len() / 2;
        while let Some(timed) =
            keys.next_if(|k| k.at.as_secs_f64() * f64::from(RATE) <= frames as f64)
        {
            striker.strike(Strike {
                key: timed.key,
                phase: timed.phase,
                at: Instant::now(),
            });
        }
        samples.resize(samples.len() + BLOCK * 2, 0.0);
        mixer.mix(&mut samples[frames * 2..], 2);
    }
    samples
}

/// Writes 16-bit stereo.
fn write_wav(path: &Path, samples: &[f32]) -> io::Result<()> {
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|x| ((x * f32::from(i16::MAX)) as i16).to_le_bytes())
        .collect();
    let mut file = Vec::with_capacity(44 + data.len());
    file.extend(b"RIFF");
    file.extend((36 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    for (value, bytes) in [(1, 2), (2, 2), (RATE, 4), (RATE * 4, 4), (4, 2), (16, 2)] {
        file.extend(&value.to_le_bytes()[..bytes]);
    }
    file.extend(b"data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    fs::write(path, file)
}
